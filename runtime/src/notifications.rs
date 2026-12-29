//! What pages may notify about, and how much of it. Nothing here talks to macOS.

use std::{
    collections::VecDeque,
    time::{Duration, Instant},
};

use objc2_foundation::NSString;
use serde::Deserialize;
use tauri::Url;

use crate::address::{shortened, shown};

const MESSAGE_LIMIT: usize = 16_384;
const TITLE_LIMIT: usize = 200;
const BODY_LIMIT: usize = 1_000;
const TAG_LIMIT: usize = 200;
const HOST_LIMIT: usize = 40;
const PER_MINUTE: usize = 10;
const MINUTE: Duration = Duration::from_secs(60);
const CLICKABLE: usize = 100;

/// What a page may say to us. Everything in it may be made up.
#[derive(Debug, PartialEq, Deserialize)]
#[serde(tag = "kind", rename_all = "lowercase", deny_unknown_fields)]
pub enum Message {
    // Without the braces, serde would let extra fields through.
    Seen {},
    Ask {},
    Show {
        page: u32,
        id: u32,
        title: String,
        body: String,
        tag: String,
    },
    Close {
        page: u32,
        id: u32,
    },
}

/// What macOS says about this app's notifications.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Mac {
    NotAsked,
    Refused,
    Allowed,
}

/// Where a message really came from, as the web engine tells it.
#[derive(Debug, Clone, PartialEq)]
pub struct Origin {
    pub protocol: String,
    pub host: String,
    pub port: isize,
}

/// A notification whose click can still reach its page. `F` stands for the frame, which is
/// missing for the page itself.
#[derive(Clone)]
pub struct Shown<F> {
    pub key: String,
    pub site: u32,
    pub origin: Origin,
    pub frame: Option<F>,
    pub page: u32,
    pub id: u32,
    /// Its tab has gone to another page since.
    pub is_left: bool,
}

pub struct Recent<F> {
    all: VecDeque<Shown<F>>,
    next: u64,
}

/// When a page last showed something.
#[derive(Default)]
pub struct Pace(VecDeque<Instant>);

impl Message {
    /// Nothing if it isn't exactly what our script sends.
    pub fn read(text: &NSString) -> Option<Self> {
        if text.length() > MESSAGE_LIMIT {
            return None;
        }
        let mut message = serde_json::from_str(&text.to_string()).ok()?;
        if let Self::Show {
            title, body, tag, ..
        } = &mut message
        {
            *title = cleaned(title, TITLE_LIMIT, |_| false);
            *body = cleaned(body, BODY_LIMIT, |c| c == '\n');
            *tag = tag.chars().take(TAG_LIMIT).collect();
        }
        Some(message)
    }
}

fn cleaned(text: &str, limit: usize, keep: impl Fn(char) -> bool) -> String {
    let wanted = text.chars().filter(|&c| !c.is_control() || keep(c));
    wanted.take(limit).collect()
}

/// What pages are told, in the words of the web.
pub fn permission(on: bool, mac: Mac) -> &'static str {
    match mac {
        _ if !on => "denied",
        Mac::NotAsked => "default",
        Mac::Refused => "denied",
        Mac::Allowed => "granted",
    }
}

impl Origin {
    /// A sandboxed frame has no host.
    pub fn may_notify(&self) -> bool {
        let host = self.host.as_str();
        let local = matches!(host, "localhost" | "127.0.0.1") || host.ends_with(".localhost");
        !host.is_empty() && (self.protocol == "https" || self.protocol == "http" && local)
    }

    /// The host, wherever the top row would name it. Its end tells whose it is.
    pub fn subtitle(&self, home: &Url) -> Option<String> {
        let host = match Url::parse(&format!("{}://{}", self.protocol, self.host)) {
            Ok(url) => shown(Some(&url), home)?.host,
            Err(_) => self.host.clone(),
        };
        Some(shortened(&host, |host| host.chars().count() <= HOST_LIMIT))
    }
}

impl Pace {
    pub fn allows(&mut self, now: Instant) -> bool {
        self.0.retain(|at| now.duration_since(*at) < MINUTE);
        let allowed = self.0.len() < PER_MINUTE;
        if allowed {
            self.0.push_back(now);
        }
        allowed
    }
}

impl<F> Default for Recent<F> {
    fn default() -> Self {
        Self {
            all: VecDeque::new(),
            next: 0,
        }
    }
}

impl<F> Recent<F> {
    /// What macOS knows a notification by. The same tag from the same origin gives the same one.
    pub fn key(&mut self, origin: &Origin, tag: &str) -> String {
        if tag.is_empty() {
            self.next += 1;
            return format!("#{}", self.next);
        }
        let Origin {
            protocol,
            host,
            port,
        } = origin;
        format!("{protocol}://{host}:{port} {tag}")
    }

    pub fn add(&mut self, shown: Shown<F>) {
        self.all.retain(|known| known.key != shown.key);
        if self.all.len() >= CLICKABLE {
            self.all.pop_front();
        }
        self.all.push_back(shown);
    }

    pub fn find(&self, key: &str) -> Option<&Shown<F>> {
        self.all.iter().find(|shown| shown.key == key)
    }

    /// Takes one back for the page that showed it. Gives its key.
    pub fn close(&mut self, site: u32, origin: &Origin, page: u32, id: u32) -> Option<String> {
        let index = self.all.iter().position(|shown| {
            (shown.site, shown.page, shown.id) == (site, page, id) && shown.origin == *origin
        })?;
        self.all.remove(index).map(|shown| shown.key)
    }

    pub fn leave(&mut self, site: u32) {
        for shown in self.all.iter_mut().filter(|shown| shown.site == site) {
            shown.is_left = true;
        }
    }

    pub fn forget(&mut self, site: u32) {
        self.all.retain(|shown| shown.site != site);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn origin(address: &str) -> Origin {
        let (protocol, rest) = address.split_once("://").unwrap();
        let (host, port) = rest.split_once(':').unwrap_or((rest, "0"));
        Origin {
            protocol: protocol.into(),
            host: host.into(),
            port: port.parse().unwrap(),
        }
    }

    fn read(text: &str) -> Option<Message> {
        Message::read(&NSString::from_str(text))
    }

    fn show(title: &str, body: &str, tag: &str) -> Option<Message> {
        let message = serde_json::json!({
            "kind": "show", "page": u32::MAX, "id": 1, "title": title, "body": body, "tag": tag
        });
        read(&message.to_string())
    }

    fn shown(key: String, site: u32, from: &str, id: u32) -> Shown<()> {
        Shown {
            key,
            site,
            origin: origin(from),
            frame: None,
            page: 7,
            id,
            is_left: false,
        }
    }

    #[test]
    fn the_setting_comes_before_what_macos_says() {
        for mac in [Mac::NotAsked, Mac::Refused, Mac::Allowed] {
            assert_eq!(permission(false, mac), "denied");
        }
        assert_eq!(permission(true, Mac::NotAsked), "default");
        assert_eq!(permission(true, Mac::Refused), "denied");
        assert_eq!(permission(true, Mac::Allowed), "granted");
    }

    #[test]
    fn a_message_is_read_only_in_the_agreed_form() {
        assert_eq!(read(r#"{"kind":"seen"}"#), Some(Message::Seen {}));
        assert_eq!(read(r#"{"kind":"ask"}"#), Some(Message::Ask {}));
        assert_eq!(
            read(r#"{"kind":"close","page":4294967295,"id":2}"#),
            Some(Message::Close {
                page: u32::MAX,
                id: 2
            })
        );
        for refused in [
            "",
            "seen",
            "null",
            "[]",
            r#"{"kind":"run"}"#,
            r#"{"kind":"Seen"}"#,
            r#"{"kind":"seen","more":1}"#,
            r#"{"kind":"ask","permission":"granted"}"#,
            r#"{"kind":"close","page":1}"#,
            r#"{"kind":"close","page":1,"id":2,"host":"a.com"}"#,
            r#"{"kind":"close","page":1,"id":-2}"#,
            r#"{"kind":"close","page":1,"id":4294967296}"#,
            r#"{"kind":"show","page":1,"id":2,"title":"a","body":"b","tag":3}"#,
        ] {
            assert_eq!(read(refused), None, "{refused}");
        }
    }

    #[test]
    fn a_message_may_have_16384_characters() {
        let filled = |length| format!("{:<length$}", r#"{"kind":"seen"}"#);
        assert!(read(&filled(MESSAGE_LIMIT)).is_some());
        assert!(read(&filled(MESSAGE_LIMIT + 1)).is_none());
    }

    #[test]
    fn texts_are_cleaned_and_cut_by_character() {
        let Some(Message::Show {
            title, body, tag, ..
        }) = show(
            "Lunch\n\u{7}?\u{1b}[31m",
            &format!("a\r\nb\u{0}{}", "é".repeat(5_000)),
            &"é".repeat(300),
        )
        else {
            panic!("a notification is read")
        };
        assert_eq!(title, "Lunch?[31m");
        assert!(body.starts_with("a\nbé"));
        assert_eq!(body.chars().count(), 1_000);
        assert_eq!(tag.chars().count(), 200);
        let long = show(&"é".repeat(5_000), "", "");
        assert!(matches!(long, Some(Message::Show { title, .. }) if title.chars().count() == 200));
    }

    #[test]
    fn the_eleventh_in_a_minute_waits() {
        let (mut pace, start) = (Pace::default(), Instant::now());
        let at = |seconds| start + Duration::from_secs(seconds);
        assert!((0..10).all(|_| pace.allows(start)));
        assert!(!pace.allows(at(1)) && !pace.allows(at(59)));
        assert!(pace.allows(at(61)));
        assert!((0..9).all(|_| pace.allows(at(62))));
        assert!(!pace.allows(at(62)));
    }

    #[test]
    fn the_last_hundred_can_be_clicked() {
        let mut recent = Recent::default();
        for id in 0..=100 {
            let key = recent.key(&origin("https://a.com"), "");
            recent.add(shown(key, 1, "https://a.com", id));
        }
        assert_eq!(recent.all.len(), 100);
        assert_eq!(recent.all.front().map(|shown| shown.id), Some(1));
    }

    #[test]
    fn a_tag_replaces_only_on_its_own_site() {
        let mut recent = Recent::<()>::default();
        let mut key = |from: &str, tag: &str| {
            let key = recent.key(&origin(from), tag);
            recent.add(shown(key.clone(), 1, from, 1));
            key
        };
        let first = key("https://a.com", "t");
        assert_eq!(first, key("https://a.com", "t"));
        for (from, tag) in [
            ("https://b.com", "t"),
            ("http://a.com", "t"),
            ("https://a.com:8443", "t"),
            ("https://a.com", "u"),
        ] {
            assert_ne!(first, key(from, tag), "{from} {tag}");
        }
        assert_ne!(key("https://a.com", ""), key("https://a.com", ""));
        assert_ne!(key("https://a.com", ""), key("https://a.com", "#7"));
        assert_eq!(
            recent.all.iter().filter(|shown| shown.key == first).count(),
            1
        );
    }

    #[test]
    fn only_the_page_that_showed_it_can_take_it_back() {
        let mut recent = Recent::default();
        let own = origin("https://a.com");
        recent.add(shown("k".into(), 1, "https://a.com", 3));
        assert_eq!(recent.close(2, &own, 7, 3), None);
        assert_eq!(recent.close(1, &origin("https://b.com"), 7, 3), None);
        assert_eq!(recent.close(1, &own, 8, 3), None);
        assert_eq!(recent.close(1, &own, 7, 4), None);
        assert_eq!(recent.close(1, &own, 7, 3).as_deref(), Some("k"));
        assert_eq!(recent.close(1, &own, 7, 3), None);
    }

    #[test]
    fn a_tab_that_left_or_closed_gets_no_clicks() {
        let mut recent = Recent::default();
        for site in [1, 2, 3] {
            recent.add(shown(site.to_string(), site, "https://a.com", 1));
        }
        recent.leave(1);
        recent.forget(2);
        assert!(recent.find("1").is_some_and(|shown| shown.is_left));
        assert!(recent.find("2").is_none());
        assert!(recent.find("3").is_some_and(|shown| !shown.is_left));
    }

    #[test]
    fn only_a_safe_origin_may_notify() {
        for safe in [
            "https://a.com",
            "http://localhost:80",
            "http://mail.localhost",
            "http://127.0.0.1:8000",
        ] {
            assert!(origin(safe).may_notify(), "{safe}");
        }
        for unsafe_one in [
            "http://a.com",
            "http://localhost.a.com",
            "http://127.0.0.1.a.com",
            "file://",
            "://",
            "https://",
            "data://a.com",
        ] {
            assert!(!origin(unsafe_one).may_notify(), "{unsafe_one}");
        }
    }

    #[test]
    fn any_other_site_is_named() {
        let home = Url::parse("https://www.a.com/start").unwrap();
        let named = |from: &str| origin(from).subtitle(&home);
        assert_eq!(named("https://a.com"), None);
        assert_eq!(named("https://ads.a.com").as_deref(), Some("ads.a.com"));
        assert_eq!(named("https://b.com:8443").as_deref(), Some("b.com"));
        assert_eq!(
            named("https://xn--mnchen-3ya.de").as_deref(),
            Some("münchen.de")
        );
        let long = format!("https://accounts.a.com.{}.evil.net", "x".repeat(60));
        let long = named(&long).unwrap();
        assert!(
            long.starts_with('…') && long.ends_with(".evil.net"),
            "{long}"
        );
        assert_eq!(long.chars().count(), 40);
    }
}
