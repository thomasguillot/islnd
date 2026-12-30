use objc2::{Message, rc::Retained};
use objc2_foundation::{NSNumber, NSString};
use objc2_web_kit::{
    WKNavigationAction, WKNavigationType, WKWebView, WKWebViewConfiguration, WKWindowFeatures,
};
use tauri::Url;

use crate::{
    input::{self, Use},
    links,
    opening::{self, Source},
    popup,
    shell::{NewWindow, new_window},
    site,
    text::text,
};

// SAFETY, for the calls to the web engine: its views, frames and actions never leave the main
// thread, as their types make sure, and every argument is alive and of the kind the method takes.

/// Gives a page the window it asked for, if a click or key press allows one.
pub fn open(
    id: u32,
    webview: &WKWebView,
    configuration: &WKWebViewConfiguration,
    action: &WKNavigationAction,
    features: &WKWindowFeatures,
) -> Option<Retained<WKWebView>> {
    let url = wanted_page(action)?;
    let number = |number: Option<Retained<NSNumber>>| number.map(|number| number.doubleValue());
    let size = unsafe { (number(features.width()), number(features.height())) };
    let position = unsafe { (number(features.x()), number(features.y())) };
    let mut kind = new_window(&url, size.0.is_some() || size.1.is_some());
    if let NewWindow::External(url) = &kind {
        links::ask(id, webview, action, url.scheme());
    }
    if !matches!(kind, NewWindow::Tab | NewWindow::Popup) {
        return None;
    }
    let lent = input::take_lent(id, unsafe { action.sourceFrame() }.as_deref());
    let background = !lent && input::take(id, Use::Window)?;
    if kind == NewWindow::Tab && !site::tab_count().0 {
        if is_link(action) {
            follow_here(webview, action, &url);
            return None;
        }
        // A script may talk to its window, and a form's data can't be sent again from here.
        kind = NewWindow::Popup;
    }
    let configuration = configuration.retain();
    let (new, view) = if kind == NewWindow::Popup {
        popup::open(webview, &url, configuration, size, position)?
    } else {
        opening::open_tab(Source::Page(&url, configuration), background)?
    };
    let frame = unsafe { action.sourceFrame() };
    if frame.is_some_and(|frame| links::is_own(webview, &frame)) {
        input::lend_download(new);
    }
    Some(view)
}

/// Turns a middle or Command click on a link into a tab. The frame opens it itself, so the
/// address gets the request a link would send.
pub fn open_as_tab(id: u32, webview: &WKWebView, action: &WKNavigationAction, url: &Url) -> bool {
    let followed = unsafe { action.navigationType() } == WKNavigationType::LinkActivated;
    let stays = unsafe { action.targetFrame() }.is_some();
    if !followed || !stays || !site::tab_count().0 || !input::wants_tab(id) {
        return false;
    }
    let features = if has_referrer(action) {
        "noopener"
    } else {
        "noreferrer"
    };
    let address = quoted(url);
    let script = format!("window.open({address}, \"_blank\", \"{features}\")");
    let frame = unsafe { action.sourceFrame() };
    links::run_in_frame(webview, frame.as_deref(), &script);
    true
}

/// Loads a link meant for a new tab in the same web view, for an app without tabs. The frame it
/// came from follows it, so the request looks as it would have, and Back returns.
fn follow_here(webview: &WKWebView, action: &WKNavigationAction, url: &Url) {
    let rel = if has_referrer(action) {
        ""
    } else {
        "noreferrer"
    };
    let address = quoted(url);
    let script = format!(
        "Object.assign(document.createElement(\"a\"),\
         {{href:{address},target:\"_top\",rel:\"{rel}\"}}).click()"
    );
    let frame = unsafe { action.sourceFrame() };
    links::run_in_frame(webview, frame.as_deref(), &script);
}

fn has_referrer(action: &WKNavigationAction) -> bool {
    let request = unsafe { action.request() };
    let referrer = request.valueForHTTPHeaderField(&NSString::from_str("Referer"));
    referrer.is_some()
}

fn is_link(action: &WKNavigationAction) -> bool {
    let method = unsafe { action.request() }.HTTPMethod();
    let gets = method.is_none_or(|method| text(&method) == "GET");
    gets && unsafe { action.navigationType() } == WKNavigationType::LinkActivated
}

fn quoted(url: &Url) -> String {
    serde_json::to_string(url.as_str()).expect("text is always valid JSON")
}

// window.open() without an address asks for an empty page.
fn wanted_page(action: &WKNavigationAction) -> Option<Url> {
    let request = unsafe { action.request() };
    let address = request.URL().and_then(|url| url.absoluteString());
    match address.map(|address| text(&address)).as_deref() {
        None | Some("") => Url::parse("about:blank").ok(),
        Some(text) => Url::parse(text).ok(),
    }
}
