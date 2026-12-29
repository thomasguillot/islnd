//! What the top row shows.

use objc2_foundation::NSString;
use serde::Serialize;
use tauri::Url;

use crate::{
    address::{self, Shown},
    downloads::{self, Line},
    links,
    site::{Site, Sites, change, read_site},
};

const TITLE_LIMIT: usize = 200;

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

/// Shows what changed in a page: in the title bar of a pop-up, or in the top row.
pub fn changed(id: u32) {
    let popup = read_site(id, |site| {
        Some((site.popup.clone()?, links::page(&site.attached.webview)))
    });
    match popup.flatten() {
        Some((window, url)) => {
            let _ = window.set_title(&address::window_title(url.as_ref()));
        }
        None => push_row(),
    }
}

pub fn push_row() {
    let row = change(|sites| {
        sites.note_pages();
        Some((sites.top_row.clone()?, sites.row()?))
    });
    if let Some((top_row, row)) = row {
        let script = NSString::from_str(&render_script(&row));
        unsafe { top_row.evaluateJavaScript_completionHandler(&script, None) };
    }
}

impl Sites {
    fn note_pages(&mut self) {
        for site in self.open.iter().filter(|site| site.popup.is_none()) {
            let webview = &site.attached.webview;
            let url = links::page(webview);
            let title = unsafe { webview.title() }.map(|title| title.to_string());
            let host = url.as_ref().and_then(Url::host_str);
            let title = tab_title(&title.unwrap_or_default(), host, &self.name);
            self.tabs.set_title(site.id, title);
            if let Some(url) = url {
                self.tabs.set_url(site.id, url);
            }
        }
    }

    fn name_to_show(&self, site: &Site) -> Option<address::Shown> {
        let page = links::page(&site.attached.webview);
        // A tab the person opened has nothing on screen until its page arrives.
        if page.is_none() && !site.attached.is_empty() {
            return None;
        }
        address::shown(page.as_ref(), &self.home)
    }

    fn row(&self) -> Option<Row> {
        let active = self.tabs.active().id;
        let site = self.open.iter().find(|site| site.id == active)?;
        let webview = &site.attached.webview;
        let tabs = self.tabs.all().iter().map(|tab| Tab {
            id: tab.id,
            title: tab.title.clone(),
            active: tab.id == active,
        });
        Some(Row {
            tabs: tabs.collect(),
            can_go_back: unsafe { webview.canGoBack() },
            can_go_forward: unsafe { webview.canGoForward() },
            loading: unsafe { webview.isLoading() },
            progress: unsafe { webview.estimatedProgress() },
            site: self.name_to_show(site),
            download: downloads::line(),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
}
