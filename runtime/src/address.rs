use islnd_core::parse_address;
use serde::Serialize;
use tauri::Url;

pub use islnd_core::readable_host;

/// Stands for a host or an address that the web engine takes and we can't read.
pub const UNKNOWN: &str = "Unknown address";

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Shown {
    pub host: String,
    pub secure: bool,
}

/// The host to show next to the title, or nothing on the app's own site over a safe connection.
pub fn shown(url: Option<&Url>, home: &Url) -> Option<Shown> {
    let Some(page) = url.and_then(page) else {
        return Some(Shown {
            host: without_host(url),
            secure: true,
        });
    };
    let host = page.host_str().unwrap_or_default();
    let secure = is_secure(&page);
    let own = site(host) == site(home.host_str().unwrap_or_default());
    (!own || !secure).then(|| Shown {
        host: readable_host(host),
        secure,
    })
}

/// A host the web engine names, as it can be shown.
pub fn host_name(host: &str) -> String {
    let can_read = |host: &str| Url::parse(&format!("https://{host}/")).is_ok();
    if can_read(host) || can_read(&format!("[{host}]")) {
        readable_host(host)
    } else {
        UNKNOWN.to_owned()
    }
}

/// The address someone typed, by the same rules as an app's own, but plain http may go anywhere.
pub fn typed(text: &str) -> Option<Url> {
    let text = text.trim();
    let plain = text
        .get(..7)
        .filter(|start| start.eq_ignore_ascii_case("http://"));
    if plain.is_none() {
        return parse_address(text).ok();
    }
    parse_address(&format!("https://{}", &text[7..])).ok()?;
    Url::parse(text).ok()
}

/// Names a small window. A page has no say in it.
pub fn window_title(url: Option<&Url>, fits: impl Fn(&str) -> bool) -> String {
    let Some(page) = url.and_then(page) else {
        return without_host(url);
    };
    let host = page.host_str().unwrap_or_default();
    let mark = if is_secure(&page) { "" } else { "Not secure: " };
    let title = |host: &str| format!("{mark}{host}");
    title(&shortened(&readable_host(host), |host| fits(&title(host))))
}

/// What doesn't fit goes from the front, as the end of a host tells whose it is.
pub fn shortened(host: &str, fits: impl Fn(&str) -> bool) -> String {
    if fits(host) {
        return host.to_owned();
    }
    let starts: Vec<_> = host.char_indices().map(|(start, _)| start).collect();
    let cut = |start: usize| format!("\u{2026}{}", &host[start..]);
    let first = starts.partition_point(|start| !fits(&cut(*start)));
    let first = starts.get(first).or(starts.last());
    cut(first.copied().unwrap_or_default())
}

fn page(url: &Url) -> Option<Url> {
    let inner = match url.scheme() {
        "blob" => Url::parse(url.path()).ok()?,
        _ => url.clone(),
    };
    inner.has_host().then_some(inner)
}

fn is_secure(page: &Url) -> bool {
    page.scheme() != "http" || is_local(page.host_str().unwrap_or_default())
}

fn without_host(url: Option<&Url>) -> String {
    match url {
        Some(url) if url.scheme() != "about" => format!("{}:", url.scheme()),
        _ => "about:blank".to_owned(),
    }
}

fn site(host: &str) -> &str {
    let host = host.strip_suffix('.').unwrap_or(host);
    host.strip_prefix("www.").unwrap_or(host)
}

fn is_local(host: &str) -> bool {
    let host = host.strip_suffix('.').unwrap_or(host);
    matches!(host, "localhost" | "127.0.0.1") || host.ends_with(".test")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn seen(url: &str) -> Option<(String, bool)> {
        let home = Url::parse("https://www.example.com/start").unwrap();
        shown(Some(&Url::parse(url).unwrap()), &home).map(|shown| (shown.host, shown.secure))
    }

    fn place(host: &str, secure: bool) -> Option<(String, bool)> {
        Some((host.to_owned(), secure))
    }

    #[test]
    fn the_apps_own_site_stays_quiet() {
        for url in [
            "https://example.com/",
            "https://www.example.com:8443/a?b",
            "https://EXAMPLE.com./",
            "blob:https://example.com/1-2",
        ] {
            assert_eq!(seen(url), None, "{url}");
        }
    }

    #[test]
    fn any_other_host_is_named() {
        for (url, host) in [
            ("https://accounts.example.com/", "accounts.example.com"),
            (
                "https://example.com.evil.net/example.com",
                "example.com.evil.net",
            ),
            ("https://example.com@evil.net/", "evil.net"),
            ("https://www.www.example.com/", "www.www.example.com"),
            ("blob:https://evil.net/1-2", "evil.net"),
            ("https://[::1]/", "[::1]"),
        ] {
            assert_eq!(seen(url), place(host, true), "{url}");
        }
    }

    #[test]
    fn a_page_without_a_host_is_named_too() {
        assert_eq!(seen("about:blank"), place("about:blank", true));
        assert_eq!(seen("data:text/html,example.com"), place("data:", true));
        let home = Url::parse("https://example.com").unwrap();
        assert_eq!(shown(None, &home).unwrap().host, "about:blank");
    }

    #[test]
    fn a_host_we_cant_read_has_a_name_too() {
        for host in ["example.com", "[::1]", "::1", "127.0.0.1"] {
            assert_eq!(host_name(host), host);
        }
        assert_eq!(host_name("xn--mnchen-3ya.de"), "m\u{fc}nchen.de");
        for host in ["xn--a-ba", "a b"] {
            assert_eq!(host_name(host), UNKNOWN);
        }
    }

    #[test]
    fn plain_http_is_marked_even_on_the_apps_own_host() {
        assert_eq!(seen("http://example.com/"), place("example.com", false));
        assert_eq!(seen("http://evil.net/"), place("evil.net", false));
        assert_eq!(seen("blob:http://evil.net/1"), place("evil.net", false));
        assert_eq!(
            seen("http://localhost.evil.net/"),
            place("localhost.evil.net", false)
        );
        assert_eq!(seen("http://eviltest/"), place("eviltest", false));
    }

    #[test]
    fn local_http_is_not_marked() {
        for url in [
            "http://localhost:3000/",
            "http://127.0.0.1/",
            "http://shop.test/",
        ] {
            assert!(seen(url).unwrap().1, "{url}");
        }
    }

    #[test]
    fn a_typed_address_may_leave_out_the_scheme_or_be_plain_http() {
        for (text, url) in [
            ("ramp.com", "https://ramp.com/"),
            (" https://ramp.com/a?b=c d ", "https://ramp.com/a?b=c%20d"),
            ("HTTP://Example.com:443/a", "http://example.com:443/a"),
            ("http://192.168.1.10/", "http://192.168.1.10/"),
            ("localhost:3000", "https://localhost:3000/"),
            ("http://shop.test", "http://shop.test/"),
        ] {
            assert_eq!(
                typed(text).map(String::from).as_deref(),
                Some(url),
                "{text}"
            );
        }
    }

    #[test]
    fn anything_else_typed_is_refused() {
        for text in [
            "",
            "http://",
            "quarterly report",
            "what is islnd?",
            "example",
            "http://example",
            "1234",
            "http://1234",
            "file:///etc/hosts",
            "javascript:alert(1)",
            "tauri://localhost",
            "about:blank",
            "mailto:a@example.com",
            "https://me:secret@example.com",
            "http://me@example.com",
            "\u{e9}\u{e9}\u{e9}\u{e9}",
        ] {
            assert_eq!(typed(text), None, "{text}");
        }
    }

    #[test]
    fn a_small_window_is_titled_with_its_host() {
        let title = |url: &str| window_title(Some(&Url::parse(url).unwrap()), |_| true);
        assert_eq!(
            title("https://accounts.example.com/a"),
            "accounts.example.com"
        );
        assert_eq!(title("http://example.com"), "Not secure: example.com");
        assert_eq!(title("about:blank"), "about:blank");
        assert_eq!(window_title(None, |_| true), "about:blank");
    }

    #[test]
    fn a_long_host_keeps_its_end_in_a_window_title() {
        let title = |url: &str, room: usize| {
            let url = Url::parse(url).unwrap();
            window_title(Some(&url), |title| title.chars().count() <= room)
        };
        let host = "https://accounts.google.com.signin-verify.net";
        assert_eq!(title(host, 37), "accounts.google.com.signin-verify.net");
        assert_eq!(title(host, 23), "\u{2026}.com.signin-verify.net");
        assert_eq!(title(host, 5), "\u{2026}.net");
        assert_eq!(title(host, 0), "\u{2026}t");
        let plain = "http://accounts.google.com.signin-verify.net";
        assert_eq!(title(plain, 31), "Not secure: \u{2026}.signin-verify.net");
    }
}
