use objc2::{MainThreadMarker, Message, rc::Retained};
use objc2_foundation::{NSNumber, NSString};
use objc2_web_kit::{
    WKContentWorld, WKNavigationAction, WKNavigationType, WKWebView, WKWebViewConfiguration,
    WKWindowFeatures,
};
use tauri::Url;

use crate::{
    input::{self, Use},
    links,
    opening::{self, Source},
    popup,
    shell::{NewWindow, new_window},
};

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
    let kind = new_window(&url, size.0.is_some() || size.1.is_some());
    if let NewWindow::External(url) = &kind {
        links::ask(id, action, url.scheme());
    }
    if !matches!(kind, NewWindow::Tab | NewWindow::Popup) {
        return None;
    }
    let background = input::take(id, Use::Window)?;
    let configuration = configuration.retain();
    let (new, view) = if kind == NewWindow::Popup {
        popup::open(webview, &url, configuration, size, position)?
    } else {
        opening::open_tab(Source::Page(&url, configuration), background)?
    };
    input::lend_download(new);
    Some(view)
}

/// Turns a middle or Command click on a link into a tab. The frame opens it itself, so the
/// address gets the request a link would send.
pub fn open_as_tab(id: u32, webview: &WKWebView, action: &WKNavigationAction, url: &Url) -> bool {
    let followed = unsafe { action.navigationType() } == WKNavigationType::LinkActivated;
    let stays = unsafe { action.targetFrame() }.is_some();
    if !followed || !stays || !input::wants_tab(id) {
        return false;
    }
    let request = unsafe { action.request() };
    let referrer = request.valueForHTTPHeaderField(&NSString::from_str("Referer"));
    let features = if referrer.is_some() {
        "noopener"
    } else {
        "noreferrer"
    };
    let address = serde_json::to_string(url.as_str()).expect("text is always valid JSON");
    let script = NSString::from_str(&format!(
        "window.open({address}, \"_blank\", \"{features}\")"
    ));
    let mtm = MainThreadMarker::from(webview);
    unsafe {
        let world = WKContentWorld::worldWithName(&NSString::from_str("islnd"), mtm);
        webview.evaluateJavaScript_inFrame_inContentWorld_completionHandler(
            &script,
            action.sourceFrame().as_deref(),
            &world,
            None,
        );
    }
    true
}

// window.open() without an address asks for an empty page.
fn wanted_page(action: &WKNavigationAction) -> Option<Url> {
    let request = unsafe { action.request() };
    let text = request.URL().and_then(|url| url.absoluteString());
    match text.map(|text| text.to_string()).as_deref() {
        None | Some("") => Url::parse("about:blank").ok(),
        Some(text) => Url::parse(text).ok(),
    }
}
