use serde::Serialize;
use tauri::Url;

pub const TOOLBAR_HEIGHT: f64 = 44.0;
const STRIP_HEIGHT: f64 = 28.0;
const TITLE_LIMIT: usize = 200;
const FALLBACK_SAFARI: &str = "18.6";

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Rect {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

fn rect(y: f64, width: f64, height: f64) -> Rect {
    Rect {
        x: 0.0,
        y,
        width,
        height,
    }
}

pub struct Layout {
    pub toolbar: Rect,
    pub site: Rect,
}

#[derive(Debug, PartialEq)]
pub enum LinkAction {
    Web,
    Blank,
    External(Url),
    Refuse,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Row {
    pub tabs: Vec<Tab>,
    pub can_go_back: bool,
    pub can_go_forward: bool,
    pub loading: bool,
}

#[derive(Serialize)]
pub struct Tab {
    pub id: u32,
    pub title: String,
    pub active: bool,
}

pub fn layout(width: f64, height: f64, toolbar: bool) -> Layout {
    let top = if toolbar {
        TOOLBAR_HEIGHT
    } else {
        STRIP_HEIGHT
    };
    Layout {
        toolbar: rect(0.0, width, top),
        site: rect(top, width, (height - top).max(0.0)),
    }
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

pub fn render_script(row: &Row) -> String {
    let json = serde_json::to_string(row)
        .expect("a row is always valid JSON")
        .replace('<', "\\u003c")
        .replace('\u{2028}', "\\u2028")
        .replace('\u{2029}', "\\u2029");
    format!("render({json})")
}

pub fn tab_title(page: &str, host: Option<&str>, app: &str) -> String {
    let page = page.trim();
    let title = if page.is_empty() {
        host.unwrap_or(app)
    } else {
        page
    };
    title.chars().take(TITLE_LIMIT).collect()
}

pub fn unreachable_page(host: &str) -> String {
    let host = host
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;");
    include_str!("unreachable.html")
        .replace("{tokens}", include_str!("../../packages/ui/tokens.css"))
        .replace("{host}", &host)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn classified(url: &str) -> LinkAction {
        classify(&Url::parse(url).unwrap())
    }

    #[test]
    fn the_toolbar_sits_above_the_site() {
        let layout = layout(1000.0, 680.0, true);
        assert_eq!(layout.toolbar, rect(0.0, 1000.0, 44.0));
        assert_eq!(layout.site, rect(44.0, 1000.0, 636.0));
    }

    #[test]
    fn a_hidden_toolbar_leaves_a_strip() {
        let layout = layout(1000.0, 680.0, false);
        assert_eq!(layout.toolbar, rect(0.0, 1000.0, 28.0));
        assert_eq!(layout.site, rect(28.0, 1000.0, 652.0));
    }

    #[test]
    fn a_tiny_window_never_gets_a_negative_height() {
        assert_eq!(layout(200.0, 20.0, true).site.height, 0.0);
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

    #[test]
    fn a_title_cannot_leave_its_string() {
        let row = Row {
            tabs: vec![Tab {
                id: 1,
                title: "</script>\"); evil(\"\u{2028}\\".into(),
                active: true,
            }],
            can_go_back: true,
            can_go_forward: false,
            loading: false,
        };
        let script = render_script(&row);
        assert!(!script.contains(['<', '\u{2028}']));
        let json = script
            .strip_prefix("render(")
            .and_then(|rest| rest.strip_suffix(')'))
            .unwrap();
        let value: serde_json::Value = serde_json::from_str(json).unwrap();
        assert_eq!(value["tabs"][0]["title"], row.tabs[0].title.as_str());
        assert_eq!(value["canGoBack"], true);
        assert_eq!(value["canGoForward"], false);
        assert_eq!(value["loading"], false);
    }

    #[test]
    fn a_tab_always_has_a_short_visible_name() {
        assert_eq!(tab_title("  Inbox (3)\n", None, "Mail"), "Inbox (3)");
        assert_eq!(tab_title(" ", Some("example.com"), "Mail"), "example.com");
        assert_eq!(tab_title("", None, "Mail"), "Mail");
        let long = tab_title(&"é".repeat(5000), None, "Mail");
        assert_eq!(long.chars().count(), 200);
    }

    #[test]
    fn the_failure_page_names_the_host_as_text() {
        let page = unreachable_page("<b>&\"x");
        let text = "Can't reach &lt;b&gt;&amp;&quot;x. Check your connection, then reload.";
        assert!(page.contains(text));
        assert!(!page.contains("<b>"));
        assert!(!page.contains("{host}") && !page.contains("{tokens}"));
        assert!(page.contains("--bg:"));
    }
}
