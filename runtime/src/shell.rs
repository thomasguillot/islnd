use serde::Serialize;
use tauri::Url;

use crate::{address::Shown, downloads::Line};

pub const TOOLBAR_HEIGHT: f64 = 44.0;
const STRIP_HEIGHT: f64 = 28.0;
const TITLE_LIMIT: usize = 200;
const POPUP: (f64, f64) = (520.0, 640.0);
const POPUP_MIN: (f64, f64) = (320.0, 240.0);
const FALLBACK_SAFARI: &str = "18.6";

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Rect {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

pub fn rect(y: f64, width: f64, height: f64) -> Rect {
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

#[derive(Debug, PartialEq)]
pub enum NewWindow {
    Tab,
    Popup,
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
    pub progress: f64,
    pub site: Option<Shown>,
    pub download: Option<Line>,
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

/// Where a pop-up goes, counted from the top left. A page can't make it tiny, larger than the
/// screen, or put it out of sight.
pub fn popup_frame(
    size: (Option<f64>, Option<f64>),
    position: (Option<f64>, Option<f64>),
    parent: Rect,
    screen: Rect,
) -> Rect {
    let fit = |wanted: Option<f64>, usual: f64, least: f64, most: f64| {
        let wanted = wanted.filter(|value| value.is_finite() && *value > 0.0);
        wanted.unwrap_or(usual).max(least).min(most)
    };
    let width = fit(size.0, POPUP.0, POPUP_MIN.0, screen.width);
    let height = fit(size.1, POPUP.1, POPUP_MIN.1, screen.height);
    let place = |wanted: Option<f64>, center: f64, start: f64, room: f64| {
        let wanted = wanted.filter(|value| value.is_finite()).unwrap_or(center);
        wanted.min(start + room).max(start)
    };
    Rect {
        x: place(
            position.0,
            parent.x + (parent.width - width) / 2.0,
            screen.x,
            screen.width - width,
        ),
        y: place(
            position.1,
            parent.y + (parent.height - height) / 2.0,
            screen.y,
            screen.height - height,
        ),
        width,
        height,
    }
}

pub fn can_download(url: &Url) -> bool {
    matches!(url.scheme(), "http" | "https" | "blob" | "data")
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
    let text = format!("Can't reach {host}. Check your connection, then reload.");
    notice(host, &text, false)
}

pub fn not_private_page(host: &str) -> String {
    let text = format!(
        "This connection isn't private. {host} has a problem with its certificate, so the page \
         wasn't opened."
    );
    notice(host, &text, false)
}

pub fn stopped_page(host: &str) -> String {
    notice(host, "This page stopped working.", true)
}

fn notice(title: &str, text: &str, can_reload: bool) -> String {
    let reload = if can_reload {
        "<button type=\"button\" onclick=\"location.reload()\">Reload</button>"
    } else {
        ""
    };
    include_str!("notice.html")
        .replace("{tokens}", include_str!("../../packages/ui/tokens.css"))
        .replace("{reload}", reload)
        .replace("{title}", &escaped(title))
        .replace("{text}", &escaped(text))
}

fn escaped(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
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
            progress: 0.5,
            site: Some(Shown {
                host: "evil.net".into(),
                secure: false,
            }),
            download: None,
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
        assert_eq!(
            value["site"],
            serde_json::json!({"host": "evil.net", "secure": false})
        );
        assert_eq!(value["download"], serde_json::Value::Null);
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
        assert!(!page.contains("{t") && !page.contains("{reload}"));
        assert!(page.contains("--bg:"));
    }

    #[test]
    fn a_certificate_problem_has_its_own_text() {
        let page = not_private_page("evil.net");
        assert!(page.contains(
            "This connection isn't private. evil.net has a problem with its certificate, so the \
             page wasn't opened."
        ));
        assert!(!page.contains("<button"));
    }

    #[test]
    fn a_stopped_page_can_be_reloaded() {
        let page = stopped_page("example.com");
        assert!(page.contains("This page stopped working."));
        assert!(page.contains(">Reload</button>"));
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

    const SCREEN: Rect = Rect {
        x: 0.0,
        y: 30.0,
        width: 1440.0,
        height: 850.0,
    };
    const PARENT: Rect = Rect {
        x: 200.0,
        y: 100.0,
        width: 1000.0,
        height: 700.0,
    };

    #[test]
    fn a_popup_opens_where_it_asked_or_over_its_window() {
        let asked = popup_frame(
            (Some(400.0), Some(300.0)),
            (Some(50.0), Some(60.0)),
            PARENT,
            SCREEN,
        );
        assert_eq!((asked.x, asked.y), (50.0, 60.0));
        assert_eq!((asked.width, asked.height), (400.0, 300.0));
        let centered = popup_frame((Some(400.0), Some(300.0)), (None, None), PARENT, SCREEN);
        assert_eq!((centered.x, centered.y), (500.0, 300.0));
    }

    #[test]
    fn a_popup_is_never_tiny_huge_or_out_of_sight() {
        for wild in [-5000.0, 0.0, 1.0, 99999.0, f64::NAN, f64::INFINITY] {
            let value = Some(wild);
            let frame = popup_frame((value, value), (value, value), PARENT, SCREEN);
            assert!(frame.width >= 320.0 && frame.height >= 240.0, "{wild}");
            assert!(frame.x >= SCREEN.x && frame.y >= SCREEN.y, "{wild}");
            assert!(frame.x + frame.width <= SCREEN.x + SCREEN.width, "{wild}");
            assert!(frame.y + frame.height <= SCREEN.y + SCREEN.height, "{wild}");
        }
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
