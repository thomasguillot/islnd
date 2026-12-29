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
    page::{Candidate, Page},
};

const TIME_LIMIT: Duration = Duration::from_secs(5);
const STOP_CHECK: Duration = Duration::from_millis(50);
// Leaves the rest of the time for the icon.
const PARSE_LIMIT: Duration = Duration::from_secs(1);
const REDIRECT_LIMIT: usize = 5;
const HTML_LIMIT: usize = 1 << 20;
const ICON_LIMIT: usize = 3 << 20;
// Of those the page lists, how many are tried before the favicon.
const ICON_TRIES: usize = 7;

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SiteInfo {
    pub name: Option<String>,
    pub icon: Option<SiteIcon>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SiteIcon {
    /// As the site sent them. Nothing here has checked that they decode.
    pub bytes: Vec<u8>,
    pub kind: ImageKind,
    /// The shorter side, where the bytes say.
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
pub fn look_up(url: &Url, user_agent: &str, stop: &AtomicBool) -> SiteInfo {
    look_up_with(url, user_agent, stop, SystemNet)
}

fn look_up_with(url: &Url, user_agent: &str, stop: &AtomicBool, net: impl Net) -> SiteInfo {
    let found = Arc::new(Mutex::new(SiteInfo {
        name: page::host_name(url),
        icon: None,
    }));
    if stop.load(Ordering::Relaxed) {
        return locked(&found).clone();
    }

    let pinned = Pinned::default();
    let agent = agent(user_agent, pinned.clone());
    let cancelled = Arc::new(AtomicBool::new(false));
    let deadline = Instant::now() + TIME_LIMIT;
    let search = Search {
        net,
        agent: agent.clone(),
        pinned,
        asked_local: is_local(url),
        deadline,
        cancelled: cancelled.clone(),
        found: found.clone(),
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
    agent.shutdown();
    locked(&found).clone()
}

fn locked<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

// Hands out the addresses that were checked, so a name is never looked up a second time.
#[derive(Debug, Clone, Default)]
struct Pinned(Arc<Mutex<Vec<SocketAddr>>>);

impl Resolver for Pinned {
    fn resolve(
        &self,
        _: &ureq::http::Uri,
        _: &Config,
        _: NextTimeout,
    ) -> Result<ResolvedSocketAddrs, ureq::Error> {
        let mut addresses = self.empty();
        for &address in locked(&self.0).iter().take(16) {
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

struct Search<N> {
    net: N,
    agent: Agent,
    pinned: Pinned,
    asked_local: bool,
    deadline: Instant,
    cancelled: Arc<AtomicBool>,
    found: Arc<Mutex<SiteInfo>>,
}

impl<N: Net> Search<N> {
    fn run(&self, url: &Url) {
        let mut private_ok = self.asked_local;
        let fetched = self.fetch(url, &mut private_ok, HTML_LIMIT, TooLong::Cut);
        let (address, page) = match fetched {
            Some((address, html)) => {
                let until = Instant::now() + PARSE_LIMIT;
                let give_up = || self.cancelled.load(Ordering::Relaxed) || Instant::now() > until;
                let page = page::parse(&String::from_utf8_lossy(&html), &address, &give_up);
                (address, page)
            }
            None => {
                private_ok = self.asked_local;
                (url.clone(), Page::default())
            }
        };
        let Page {
            name,
            manifest,
            mut icons,
        } = page;
        if let Some(name) = name {
            locked(&self.found).name = Some(name);
        }

        if let Some(manifest) = manifest
            && let Some((address, json)) = self.fetch(
                &manifest,
                &mut private_ok.clone(),
                HTML_LIMIT,
                TooLong::Refuse,
            )
        {
            icons.extend(page::manifest_icons(&json, &address));
        }
        self.find_icon(icons, &address, private_ok);
    }

    fn find_icon(&self, mut icons: Vec<Candidate>, address: &Url, private_ok: bool) {
        icons.sort_by_key(Candidate::rank);
        let mut urls: Vec<Url> = Vec::new();
        for icon in icons {
            if urls.len() < ICON_TRIES && !urls.contains(&icon.url) {
                urls.push(icon.url);
            }
        }
        if let Ok(favicon) = address.join("/favicon.ico")
            && !urls.contains(&favicon)
        {
            urls.push(favicon);
        }

        let mut best = (0, 0);
        for url in urls {
            if self.cancelled.load(Ordering::Relaxed) {
                return;
            }
            let bytes = if url.scheme() == "data" {
                image::from_data_url(&url, ICON_LIMIT)
            } else {
                self.fetch(&url, &mut private_ok.clone(), ICON_LIMIT, TooLong::Refuse)
                    .map(|(_, bytes)| bytes)
            };
            let Some(icon) = bytes.and_then(image::read) else {
                continue;
            };
            let score = match (icon.kind, icon.pixels) {
                (_, Some(pixels)) if pixels >= 180 => (3, pixels),
                (ImageKind::Svg, _) => (2, 0),
                (_, pixels) => (1, pixels.unwrap_or(0)),
            };
            if score > best {
                best = score;
                locked(&self.found).icon = Some(icon);
            }
            if best.0 >= 2 {
                return;
            }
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
    ) -> Option<(Url, Vec<u8>)> {
        let mut url = url.clone();
        for _ in 0..=REDIRECT_LIMIT {
            url.set_fragment(None);
            if self.cancelled.load(Ordering::Relaxed) || !self.may_ask(&url) {
                return None;
            }
            let mut addresses = self.net.resolve(&url);
            addresses.retain(|address| *private_ok || is_public(address.ip()));
            if addresses.iter().any(|address| is_public(address.ip())) {
                *private_ok = false;
            }
            *locked(&self.pinned.0) = addresses
                .into_iter()
                .map(|address| self.net.route(address))
                .collect();

            let left = self.deadline.checked_duration_since(Instant::now())?;
            let response = self
                .agent
                .get(url.as_str())
                .config()
                .timeout_global(Some(left))
                .build()
                .call()
                .ok()?;
            let status = response.status().as_u16();
            if matches!(status, 301 | 302 | 303 | 307 | 308) {
                let location = response.headers().get("location")?.to_str().ok()?;
                url = url.join(location).ok()?;
                continue;
            }
            if !response.status().is_success() {
                return None;
            }

            let mut bytes = Vec::new();
            let read = response
                .into_body()
                .into_reader()
                .take(limit as u64 + 1)
                .read_to_end(&mut bytes);
            if too_long == TooLong::Cut {
                bytes.truncate(limit);
            } else if read.is_err() || bytes.len() > limit {
                return None;
            }
            return Some((url, bytes));
        }
        None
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
