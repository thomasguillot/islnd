use adblock::content_blocking::CbTrigger;
use regex::Regex;

const HOST_LENGTH: usize = 253;

/// Ordinary addresses. A rule for all sites that matches one of them is a mistake or worse.
const ORDINARY: [&str; 13] = [
    "https://www.example.com/",
    "https://example.org/index.html",
    "http://docs.example.net/css/style.css",
    "https://example.io/app.js?v=1",
    "https://static.example.co.uk/images/logo.png",
    "https://api.example.de/v1/items",
    "https://www.example.com.au/news/2026/",
    "https://example.co.jp/video.mp4",
    "wss://live.example.com/socket",
    "ws://example.net/",
    "ftp://example.org/file.zip",
    "blob:https://www.example.com/1b9d6bcd-bbfd-4b2d-9b5d-ab8dfbbd4bed",
    "data:image/png;base64,iVBORw0KGgo=",
];

/// Whether the pattern names a host that is more than a suffix such as "co.uk".
pub(crate) fn is_narrow(pattern: &str) -> bool {
    let Some(rest) = pattern.strip_prefix("||") else {
        return false;
    };
    let host = rest
        .split(['/', '^', '?', '*', ':', '|'])
        .next()
        .unwrap_or_default();
    host.trim_matches('.').contains('.') && host.len() > 6
}

/// Quicker than building a regular expression, which 100,000 lines would take seconds for.
pub(crate) fn may_be_ordinary(pattern: &str) -> bool {
    let pattern = pattern.to_ascii_lowercase();
    ORDINARY.iter().any(|address| {
        let address = address.to_ascii_lowercase();
        let mut pieces = pattern.split(['*', '^', '|']);
        pieces.all(|piece| address.contains(piece))
    })
}

pub(crate) fn is_ordinary(url_filters: &[String]) -> bool {
    url_filters.iter().any(|url_filter| {
        let pattern = Regex::new(&format!("(?i){url_filter}"));
        pattern.map_or(true, |pattern| {
            ORDINARY.iter().any(|address| pattern.is_match(address))
        })
    })
}

/// One host that WebKit doesn't take would void the whole list.
pub(crate) fn is_valid(site: &str) -> bool {
    let host = site.strip_prefix('*').unwrap_or(site);
    let allowed = |byte: u8| {
        byte.is_ascii_lowercase() || byte.is_ascii_digit() || matches!(byte, b'.' | b'-' | b'_')
    };
    (1..=HOST_LENGTH).contains(&host.len()) && host.bytes().all(allowed)
}

/// More than "com", which would stand for every site under it.
pub(crate) fn is_whole_site(site: &str) -> bool {
    is_valid(site) && site.trim_matches(['*', '.']).contains('.')
}

/// None if no site is left to hold for, or one that is to be spared can't be named.
pub(crate) fn only_valid_sites(trigger: &mut CbTrigger) -> Option<()> {
    if let Some(sites) = &mut trigger.if_domain {
        sites.retain(|site| is_whole_site(site));
        if sites.is_empty() {
            return None;
        }
    }
    let mut spared = trigger.unless_domain.iter().flatten();
    spared.all(|site| is_valid(site)).then_some(())
}
