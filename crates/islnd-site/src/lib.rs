mod image;
mod net;
mod page;
#[cfg(test)]
mod tests;

use std::{
    io::Read,
    net::SocketAddr,
    sync::{
        Arc, Mutex, MutexGuard, PoisonError,
        atomic::{AtomicBool, Ordering},
        mpsc::{self, RecvTimeoutError},
    },
    thread,
    time::{Duration, Instant},
};

pub use image::bitmap;
use ureq::{
    Agent,
    config::Config,
    unversioned::{
        resolver::{ResolvedSocketAddrs, Resolver},
        transport::{DefaultConnector, NextTimeout},
    },
};
use url::Url;

use crate::{
    net::{Net, SystemNet, is_local, is_public},
    page::{Candidate, LARGE, PIXEL_LIMIT, Page},
};

const TIME_LIMIT: Duration = Duration::from_secs(5);
const STOP_CHECK: Duration = Duration::from_millis(50);
// Each thing asked for has its own limit, so that one which hangs doesn't cost the rest.
const PAGE_TIME: Duration = Duration::from_millis(2500);
const RESOURCE_TIME: Duration = Duration::from_secs(1);
// Leaves the rest of the time for the icon.
const PARSE_LIMIT: Duration = Duration::from_secs(1);
const REDIRECT_LIMIT: usize = 5;
const HTML_LIMIT: usize = 1 << 20;
const MANIFEST_LIMIT: usize = 1 << 20;
const ICON_LIMIT: usize = 3 << 20;
// Of those the page lists, how many are tried before the favicon.
const ICON_TRIES: usize = 7;
// After the large ones and before the small ones.
const SVG_SCORE: (u8, u32) = (2, 0);

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SiteInfo {
    pub name: Option<String>,
    pub icon: Option<SiteIcon>,
    /// True when the site was tried and no HTTP answer came. False too when it was not allowed
    /// to be asked, which says nothing about it.
    pub unreached: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SiteIcon {
    /// As the site sent them, or as `prepare` made them. Nothing here has checked that they
    /// decode.
    pub bytes: Vec<u8>,
    pub kind: ImageKind,
    /// The shorter side that the file's header gives. Like the sizes a page lists, it is a
    /// claim: nothing here has decoded the image.
    pub pixels: Option<u32>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ImageKind {
    Png,
    Jpeg,
    Svg,
    Ico,
    Webp,
}

/// Returns what it found within 5 seconds, or sooner once `stop` is set.
/// `prepare` gives an icon as it should be kept, or None to go on to the next one. What it is
/// handed along turns true once nobody waits for the icon any more.
pub fn look_up(
    url: &Url,
    user_agent: &str,
    stop: &AtomicBool,
    prepare: impl Fn(SiteIcon, &AtomicBool) -> Option<Vec<u8>> + Send + Sync + 'static,
) -> SiteInfo {
    look_up_with(url, user_agent, stop, SystemNet, prepare)
}

fn look_up_with(
    url: &Url,
    user_agent: &str,
    stop: &AtomicBool,
    net: impl Net + Sync,
    prepare: impl Fn(SiteIcon, &AtomicBool) -> Option<Vec<u8>> + Send + Sync + 'static,
) -> SiteInfo {
    let found = Arc::new(Mutex::new(SiteInfo {
        name: page::host_name(url),
        icon: None,
        unreached: false,
    }));
    if stop.load(Ordering::Relaxed) {
        return locked(&found).clone();
    }
    // Until something answers, so that it holds also when the time runs out.
    locked(&found).unreached = true;

    let agents: Arc<Mutex<Vec<Agent>>> = Arc::default();
    let cancelled = Arc::new(AtomicBool::new(false));
    let deadline = Instant::now() + TIME_LIMIT;
    let search = Search {
        net: Arc::new(net),
        user_agent: user_agent.to_owned(),
        agents: agents.clone(),
        asked_local: is_local(url),
        deadline,
        cancelled: cancelled.clone(),
        found: found.clone(),
        prepare,
    };
    let url = url.clone();
    // Looking up a name can't be interrupted, so the work has its own thread.
    let (done, finished) = mpsc::channel::<()>();
    let _ = thread::Builder::new().spawn(move || {
        let _done = done;
        search.run(&url);
    });
    while !stop.load(Ordering::Relaxed) {
        let left = deadline.saturating_duration_since(Instant::now());
        let waited = finished.recv_timeout(left.min(STOP_CHECK));
        if left.is_zero() || waited != Err(RecvTimeoutError::Timeout) {
            break;
        }
    }
    cancelled.store(true, Ordering::Relaxed);
    for agent in locked(&agents).drain(..) {
        agent.shutdown();
    }
    locked(&found).clone()
}

fn locked<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

// Hands out the addresses that were checked, so a name is never looked up a second time.
#[derive(Debug)]
struct Pinned(Vec<SocketAddr>);

impl Resolver for Pinned {
    fn resolve(
        &self,
        _: &ureq::http::Uri,
        _: &Config,
        _: NextTimeout,
    ) -> Result<ResolvedSocketAddrs, ureq::Error> {
        let mut addresses = self.empty();
        for &address in self.0.iter().take(16) {
            addresses.push(address);
        }
        if addresses.is_empty() {
            Err(ureq::Error::HostNotFound)
        } else {
            Ok(addresses)
        }
    }
}

fn agent(user_agent: &str, pinned: Pinned) -> Agent {
    let config = Agent::config_builder()
        // A proxy from the environment would look names up for itself.
        .proxy(None)
        .max_redirects(0)
        .max_redirects_will_error(false)
        .http_status_as_error(false)
        // A connection kept open would skip the check on its address.
        .max_idle_connections(0)
        .max_idle_connections_per_host(0)
        .user_agent(user_agent)
        .build();
    Agent::with_parts(config, DefaultConnector::new(), pinned)
}

#[derive(Clone, Copy, PartialEq)]
enum TooLong {
    Cut,
    Refuse,
}

struct Search<N, P> {
    net: Arc<N>,
    user_agent: String,
    // Every agent in use, so that they can all be shut down.
    agents: Arc<Mutex<Vec<Agent>>>,
    asked_local: bool,
    deadline: Instant,
    cancelled: Arc<AtomicBool>,
    found: Arc<Mutex<SiteInfo>>,
    prepare: P,
}

struct Fetched {
    url: Url,
    bytes: Vec<u8>,
    content_type: Option<String>,
}

// An icon, and whether asking for it may still reach into this network.
type Listed = (Candidate, bool);

#[derive(Default)]
struct Picked {
    score: (u8, u32),
    tried: Vec<Url>,
}

impl<N: Net + Sync, P: Fn(SiteIcon, &AtomicBool) -> Option<Vec<u8>> + Sync> Search<N, P> {
    fn run(&self, url: &Url) {
        let mut private_ok = self.asked_local;
        let fetched = self.fetch(url, &mut private_ok, HTML_LIMIT, TooLong::Cut, PAGE_TIME);
        let (address, page) = match fetched {
            Some(fetched) => {
                let until = Instant::now() + PARSE_LIMIT;
                let give_up = || self.cancelled.load(Ordering::Relaxed) || Instant::now() > until;
                let html = page::decode(&fetched.bytes, fetched.content_type.as_deref());
                let page = page::parse(&html, &fetched.url, &give_up);
                (fetched.url, page)
            }
            None => {
                private_ok = self.asked_local;
                (url.clone(), Page::default())
            }
        };
        if let Some(name) = page.name {
            locked(&self.found).name = Some(name);
        }
        let mut icons: Vec<Listed> = page
            .icons
            .into_iter()
            .map(|icon| (icon, private_ok))
            .collect();
        icons.sort_by_key(|(icon, _)| icon.rank());

        let mut picked = Picked::default();
        if let Some(manifest) = page.manifest {
            thread::scope(|scope| {
                let listed = thread::Builder::new()
                    .spawn_scoped(scope, || self.manifest_icons(&manifest, private_ok));
                if let Some(first) = icons.first() {
                    self.try_icon(first, &mut picked);
                }
                if let Ok(Ok(listed)) = listed.map(|thread| thread.join()) {
                    icons.extend(listed);
                }
            });
            icons.sort_by_key(|(icon, _)| icon.rank());
        }

        for icon in &icons {
            // Once one is good enough, only a larger claim is worth asking for.
            let claim = icon.0.claim();
            if picked.score.0 < 2 || (claim >= LARGE && claim > picked.score.1) {
                self.try_icon(icon, &mut picked);
            }
        }
        if picked.score.0 < 2
            && let Ok(favicon) = address.join("/favicon.ico")
            && !picked.tried.contains(&favicon)
        {
            self.consider(&favicon, private_ok, &mut picked);
        }
    }

    fn manifest_icons(&self, address: &Url, mut private_ok: bool) -> Vec<Listed> {
        let fetched = self.fetch(
            address,
            &mut private_ok,
            MANIFEST_LIMIT,
            TooLong::Refuse,
            RESOURCE_TIME,
        );
        let Some(fetched) = fetched else {
            return Vec::new();
        };
        // A manifest that led outside lists nothing inside.
        page::manifest_icons(&fetched.bytes, &fetched.url)
            .into_iter()
            .map(|icon| (icon, private_ok))
            .collect()
    }

    fn try_icon(&self, (icon, private_ok): &Listed, picked: &mut Picked) {
        if picked.tried.len() >= ICON_TRIES {
            return;
        }
        if let Some(url) = icon.url()
            && !picked.tried.contains(&url)
        {
            self.consider(&url, *private_ok, picked);
        }
    }

    fn consider(&self, url: &Url, mut private_ok: bool, picked: &mut Picked) {
        if self.cancelled.load(Ordering::Relaxed) {
            return;
        }
        picked.tried.push(url.clone());
        let bytes = if url.scheme() == "data" {
            image::from_data_url(url, ICON_LIMIT)
        } else {
            self.fetch(
                url,
                &mut private_ok,
                ICON_LIMIT,
                TooLong::Refuse,
                RESOURCE_TIME,
            )
            .map(|fetched| fetched.bytes)
        };
        let Some(icon) = bytes.and_then(image::read) else {
            return;
        };
        let score = |icon: &SiteIcon| match icon.pixels.filter(|&pixels| pixels <= PIXEL_LIMIT) {
            _ if icon.kind == ImageKind::Svg => SVG_SCORE,
            Some(pixels) if pixels >= LARGE => (3, pixels),
            pixels => (1, pixels.unwrap_or(0)),
        };
        // Its place is known without preparing it, which takes time. Only an ICO often names
        // sizes it doesn't have, so what it turns out to be decides.
        let known = (icon.kind != ImageKind::Ico).then(|| score(&icon));
        if known.is_some_and(|known| known <= picked.score) {
            return;
        }
        let Some(icon) = (self.prepare)(icon, &self.cancelled).and_then(image::read) else {
            return;
        };
        let score = known.unwrap_or_else(|| score(&icon));
        if score > picked.score {
            picked.score = score;
            locked(&self.found).icon = Some(icon);
        }
    }

    // `private_ok` turns false for good once a public address has been asked, so that nothing
    // out there can point back into this network.
    fn fetch(
        &self,
        url: &Url,
        private_ok: &mut bool,
        limit: usize,
        too_long: TooLong,
        time: Duration,
    ) -> Option<Fetched> {
        let until = self.deadline.min(Instant::now() + time);
        let mut url = url.clone();
        for _ in 0..=REDIRECT_LIMIT {
            url.set_fragment(None);
            if self.cancelled.load(Ordering::Relaxed) {
                return None;
            }
            if !self.may_ask(&url) {
                locked(&self.found).unreached = false;
                return None;
            }
            let mut addresses = self.resolve(&url, until);
            let is_known = !addresses.is_empty();
            addresses.retain(|address| *private_ok || is_public(address.ip()));
            if addresses.iter().any(|address| is_public(address.ip())) {
                *private_ok = false;
            }
            if is_known && addresses.is_empty() {
                locked(&self.found).unreached = false;
                return None;
            }
            let pinned = addresses
                .into_iter()
                .map(|address| self.net.route(address))
                .collect();

            let left = until.checked_duration_since(Instant::now())?;
            let response = self
                .agent(Pinned(pinned))?
                .get(url.as_str())
                .config()
                .timeout_global(Some(left))
                .build()
                .call()
                .ok()?;
            locked(&self.found).unreached = false;
            let status = response.status().as_u16();
            if matches!(status, 301 | 302 | 303 | 307 | 308) {
                let location = response.headers().get("location")?.to_str().ok()?;
                url = url.join(location).ok()?;
                continue;
            }
            if !response.status().is_success() {
                return None;
            }

            let content_type = response
                .headers()
                .get("content-type")
                .and_then(|value| value.to_str().ok())
                .map(str::to_owned);
            let mut bytes = Vec::new();
            let read = response
                .into_body()
                .into_reader()
                .take(limit as u64 + 1)
                .read_to_end(&mut bytes);
            // A page that is cut is kept as far as it came, whether by size or by time.
            if too_long == TooLong::Cut {
                bytes.truncate(limit);
            } else if read.is_err() || bytes.len() > limit {
                return None;
            }
            return Some(Fetched {
                url,
                bytes,
                content_type,
            });
        }
        None
    }

    // The system's lookup takes as long as it likes, so it is left behind when time is up.
    fn resolve(&self, url: &Url, until: Instant) -> Vec<SocketAddr> {
        let (send, receive) = mpsc::channel();
        let (net, url) = (self.net.clone(), url.clone());
        let _ = thread::Builder::new().spawn(move || send.send(net.resolve(&url)));
        receive
            .recv_timeout(until.saturating_duration_since(Instant::now()))
            .unwrap_or_default()
    }

    // None once the search is over.
    fn agent(&self, pinned: Pinned) -> Option<Agent> {
        let mut agents = locked(&self.agents);
        if self.cancelled.load(Ordering::Relaxed) {
            return None;
        }
        let agent = agent(&self.user_agent, pinned);
        agents.push(agent.clone());
        Some(agent)
    }

    fn may_ask(&self, url: &Url) -> bool {
        let scheme = match url.scheme() {
            "https" => true,
            "http" => self.net.may_be_plain(url, self.asked_local),
            _ => false,
        };
        scheme && url.username().is_empty() && url.password().is_none()
    }
}
