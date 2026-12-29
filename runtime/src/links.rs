use objc2::{msg_send, rc::Retained, runtime::NSObjectProtocol, sel};
use objc2_app_kit::NSWorkspace;
use objc2_foundation::NSURL;
use objc2_web_kit::{WKFrameInfo, WKNavigationAction, WKWebView};
use tauri::Url;

use crate::{
    address::readable_host,
    dialogs::asker,
    input::{self, Use},
    questions::{self, Question},
    shell::{LinkAction, classify},
};

pub fn parse(url: &NSURL) -> Option<Url> {
    Url::parse(&url.absoluteString()?.to_string()).ok()
}

/// The address of the page on screen. WKWebView's own `URL` already names the next page while it
/// loads, so a page could borrow the name of a site that never answers.
pub fn page(webview: &WKWebView) -> Option<Url> {
    let url: Option<Retained<NSURL>> = if webview.respondsToSelector(sel!(_committedURL)) {
        unsafe { msg_send![webview, _committedURL] }
    } else {
        let item = unsafe { webview.backForwardList().currentItem() };
        item.map(|item| unsafe { item.URL() })
    };
    parse(&*url?)
}

pub fn is_web(url: &NSURL) -> bool {
    parse(url).is_some_and(|url| classify(&url) == LinkAction::Web)
}

pub fn open(url: &NSURL) {
    #[cfg(debug_assertions)]
    if crate::check::intercepted(url) {
        return;
    }
    NSWorkspace::sharedWorkspace().openURL(url);
}

pub fn ask(site: u32, action: &WKNavigationAction, scheme: &str) {
    let Some(url) = (unsafe { action.request() }).URL() else {
        return;
    };
    if questions::waiting(site) || input::take(site, Use::Question).is_none() {
        return;
    }
    let asker = asker(unsafe { action.sourceFrame() }.as_deref());
    let question = Question {
        title: "Open this link in another app?".to_owned(),
        text: format!("{asker} wants to open a \"{scheme}\" link."),
        buttons: ["Cancel", "Open"],
        careful: true,
        ..Question::default()
    };
    questions::ask(site, question, move |answer| {
        if answer.button == Some(1) {
            open(&url);
        }
    });
}

pub fn frame_host(frame: Option<&WKFrameInfo>) -> Option<String> {
    let host = unsafe { frame?.securityOrigin().host() }.to_string();
    (!host.is_empty()).then(|| readable_host(&host))
}
