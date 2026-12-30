//! What the top row shows.

use objc2_foundation::NSString;
use serde::Serialize;

use crate::{
    address::{self, Shown},
    blocking, comfort,
    delegate::Step,
    downloads::{self, Line},
    fullscreen, links, popup, session,
    site::{self, Site, Sites, change, read},
    text::text,
    unread,
};

// SAFETY, for the calls to the web engine: its views, frames and actions never leave the main
// thread, as their types make sure, and every argument is alive and of the kind the method takes.

const TITLE_LIMIT: usize = 200;

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Row {
    pub tabs: Vec<Tab>,
    pub can_open_tabs: bool,
    pub plain: bool,
    pub still: bool,
    pub can_go_back: bool,
    pub can_go_forward: bool,
    pub loading: bool,
    pub progress: f64,
    pub site: Option<Shown>,
    pub download: Option<Line>,
    pub blocking: bool,
}

#[derive(Serialize)]
pub struct Tab {
    pub id: u32,
    pub title: String,
    pub active: bool,
}

/// Calls a function of the top row.
pub fn run(function: &str, value: &impl Serialize) {
    if let Some(row) = site::top_row() {
        let script = NSString::from_str(&call(function, value));
        unsafe { row.evaluateJavaScript_completionHandler(&script, None) };
    }
}

fn call(function: &str, value: &impl Serialize) -> String {
    let json = serde_json::to_string(value)
        .expect("what the row gets is always valid JSON")
        .replace('<', "\\u003c")
        .replace('\u{2028}', "\\u2028")
        .replace('\u{2029}', "\\u2029");
    format!("{function}({json})")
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
    fullscreen::check(id);
    if site::is_popup(id) {
        popup::name(id);
    } else {
        push_row();
    }
}

pub fn push_row() {
    if change(|sites| Some(sites.note_pages())) == Some(true) {
        session::keep(|state| state.detected.unread_count = true);
    }
    unread::show();
    if let Some(row) = read(Sites::row) {
        run("render", &row);
        session::note();
    }
}

impl Sites {
    /// Says whether a title gave an unread count.
    fn note_pages(&mut self) -> bool {
        let mut counts = false;
        for site in self.open.iter_mut().filter(|site| site.popup.is_none()) {
            let webview = &site.attached.webview;
            // Until its page arrives and says its title, a tab keeps the name it has.
            let Some(url) = links::page(webview) else {
                continue;
            };
            let title = unsafe { webview.title() }.map(|title| text(&title));
            let title = title.unwrap_or_default();
            let host = url.host_str().unwrap_or_default();
            counts |= site.unread.title(host, &title).is_some() && !site.is_from_before;
            if !title.is_empty() || !unsafe { webview.isLoading() } {
                let title = tab_title(&title, url.host_str(), &self.name);
                self.tabs.set_title(site.id, title);
            }
            self.tabs.set_url(site.id, url);
        }
        counts
    }

    fn name_to_show(&self, site: &Site) -> Option<address::Shown> {
        let webview = &site.attached.webview;
        if links::is_unknown(webview) {
            return Some(Shown {
                host: address::UNKNOWN.to_owned(),
                secure: true,
            });
        }
        let page = links::page(webview);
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
            can_open_tabs: self.tabs_on,
            plain: comfort::is_plain(),
            still: comfort::is_still(),
            can_go_back: site.attached.can_step(Step::Back),
            can_go_forward: site.attached.can_step(Step::Forward),
            loading: unsafe { webview.isLoading() },
            progress: unsafe { webview.estimatedProgress() },
            site: self.name_to_show(site),
            download: downloads::line(),
            blocking: blocking::is_active(),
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
            can_open_tabs: true,
            plain: false,
            still: false,
            can_go_back: true,
            can_go_forward: false,
            loading: false,
            progress: 0.5,
            site: Some(Shown {
                host: "evil.net".into(),
                secure: false,
            }),
            download: None,
            blocking: true,
        };
        let script = call("render", &row);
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
        assert_eq!(value["blocking"], true);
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
