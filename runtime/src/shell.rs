use tauri::Url;

const FALLBACK_SAFARI: &str = "18.6";

#[derive(Debug, PartialEq)]
pub enum LinkAction {
    Web,
    Blank,
    External(Url),
    Refuse,
}

#[derive(Debug, PartialEq)]
pub enum NewWindow {
    Tab,
    Popup,
    External(Url),
    Refuse,
}

pub fn safari_user_agent(version: Option<&str>) -> String {
    let version = version
        .filter(|v| v.starts_with(|c: char| c.is_ascii_digit()))
        .filter(|v| v.chars().all(|c| c.is_ascii_digit() || c == '.'))
        .unwrap_or(FALLBACK_SAFARI);
    format!(
        "Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/605.1.15 \
         (KHTML, like Gecko) Version/{version} Safari/605.1.15"
    )
}

pub fn classify(url: &Url) -> LinkAction {
    match url.scheme() {
        "http" | "https" => LinkAction::Web,
        "blob" => LinkAction::Blank,
        "about" if matches!(url.path(), "blank" | "srcdoc") => LinkAction::Blank,
        "about" | "file" | "javascript" | "data" | "tauri" | "ipc" | "asset" => LinkAction::Refuse,
        _ => LinkAction::External(url.clone()),
    }
}

/// A sized window, or an empty one the page still has to fill, is a pop-up. The rest are tabs.
pub fn new_window(url: &Url, sized: bool) -> NewWindow {
    match classify(url) {
        LinkAction::External(url) => NewWindow::External(url),
        LinkAction::Refuse => NewWindow::Refuse,
        LinkAction::Blank if url.path() == "srcdoc" => NewWindow::Refuse,
        LinkAction::Blank if url.scheme() == "about" => NewWindow::Popup,
        _ if sized => NewWindow::Popup,
        _ => NewWindow::Tab,
    }
}

pub fn can_download(url: &Url) -> bool {
    matches!(url.scheme(), "http" | "https" | "blob" | "data")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn classified(url: &str) -> LinkAction {
        classify(&Url::parse(url).unwrap())
    }

    #[test]
    fn the_user_agent_carries_the_safari_version() {
        let agent = safari_user_agent(Some("27.3.1"));
        assert!(agent.starts_with("Mozilla/5.0 (Macintosh; "));
        assert!(agent.ends_with("Version/27.3.1 Safari/605.1.15"));
    }

    #[test]
    fn the_user_agent_survives_a_missing_or_odd_version() {
        let fallback = safari_user_agent(None);
        assert!(fallback.ends_with("Version/18.6 Safari/605.1.15"));
        for odd in ["", ".", "27\r\nX: y", "27 beta"] {
            assert_eq!(safari_user_agent(Some(odd)), fallback);
        }
    }

    #[test]
    fn web_links_stay() {
        for url in [
            "https://example.com/a",
            "http://example.com",
            "HTTPS://example.com",
        ] {
            assert_eq!(classified(url), LinkAction::Web, "{url}");
        }
    }

    #[test]
    fn blank_pages_are_allowed() {
        for url in [
            "about:blank",
            "about:blank#x",
            "about:srcdoc",
            "blob:https://example.com/1-2",
        ] {
            assert_eq!(classified(url), LinkAction::Blank, "{url}");
        }
    }

    #[test]
    fn other_apps_get_their_links() {
        for url in ["mailto:a@example.com", "zoommtg://zoom.us/join?confno=1"] {
            let parsed = Url::parse(url).unwrap();
            assert_eq!(classify(&parsed), LinkAction::External(parsed.clone()));
        }
    }

    #[test]
    fn local_and_internal_addresses_are_refused() {
        for url in [
            "file:///etc/passwd",
            "javascript:alert(1)",
            "data:text/html,x",
            "about:config",
            "tauri://localhost/index.html",
            "ipc://localhost/back",
            "asset://localhost/x",
        ] {
            assert_eq!(classified(url), LinkAction::Refuse, "{url}");
        }
    }

    fn window(url: &str, sized: bool) -> NewWindow {
        new_window(&Url::parse(url).unwrap(), sized)
    }

    #[test]
    fn new_windows_are_sorted_by_size_and_address() {
        assert_eq!(window("https://example.com", false), NewWindow::Tab);
        assert_eq!(window("https://example.com", true), NewWindow::Popup);
        assert_eq!(window("about:blank", false), NewWindow::Popup);
        assert_eq!(window("blob:https://example.com/1", false), NewWindow::Tab);
        for url in [
            "file:///etc/hosts",
            "tauri://localhost",
            "javascript:1",
            "about:srcdoc",
        ] {
            assert_eq!(window(url, true), NewWindow::Refuse, "{url}");
        }
        assert!(matches!(
            window("mailto:a@example.com", false),
            NewWindow::External(_)
        ));
    }

    #[test]
    fn only_page_data_can_be_downloaded() {
        for url in ["https://a.com/x", "blob:https://a.com/1", "data:text/csv,a"] {
            assert!(can_download(&Url::parse(url).unwrap()), "{url}");
        }
        for url in [
            "file:///etc/passwd",
            "tauri://localhost/index.html",
            "ftp://a.com/x",
        ] {
            assert!(!can_download(&Url::parse(url).unwrap()), "{url}");
        }
    }
}
