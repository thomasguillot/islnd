use objc2::{MainThreadMarker, rc::Retained};
use objc2_app_kit::NSWorkspace;
use objc2_foundation::{NSString, NSURL, NSURLRequest};
use objc2_web_kit::{WKContentWorld, WKFrameInfo, WKNavigationAction, WKWebView};
use tauri::Url;

use crate::{
    address::host_name,
    dialogs::asker,
    input::{self, Use},
    notifier, private,
    questions::{self, Question},
    shell::{LinkAction, classify},
    text::text,
};

// SAFETY, for the calls to the web engine without a note of their own: its views, frames and
// actions never leave the main thread, as their types make sure, and every argument is alive and of
// the kind the method takes.

pub fn parse(url: &NSURL) -> Option<Url> {
    Url::parse(&text(&*url.absoluteString()?)).ok()
}

/// The address of the page on screen. WKWebView's own `URL` already names the next page while it
/// loads, so a page could borrow the name of a site that never answers.
pub fn page(webview: &WKWebView) -> Option<Url> {
    parse(&*committed(webview)?)
}

/// Whether there is a page on screen with an address we can't read.
pub fn is_unknown(webview: &WKWebView) -> bool {
    committed(webview).is_some_and(|url| parse(&url).is_none())
}

fn committed(webview: &WKWebView) -> Option<Retained<NSURL>> {
    private::committed_url(webview).unwrap_or_else(|| {
        let item = unsafe { webview.backForwardList().currentItem() };
        item.map(|item| unsafe { item.URL() })
    })
}

/// Loads an address as if the person had typed it.
pub fn load(webview: &WKWebView, url: &Url) {
    if let Some(url) = native(url) {
        unsafe { webview.loadRequest(&NSURLRequest::requestWithURL(&url)) };
    }
}

pub fn native(url: &Url) -> Option<Retained<NSURL>> {
    NSURL::URLWithString(&NSString::from_str(url.as_str()))
}

pub fn is_on_web(webview: &WKWebView) -> bool {
    page(webview).is_some_and(|url| classify(&url) == LinkAction::Web)
}

pub fn open_in_browser(webview: &WKWebView) {
    let page = page(webview).filter(|url| classify(url) == LinkAction::Web);
    if let Some(url) = page.as_ref().and_then(native) {
        open(&url);
    }
}

/// Runs a script of ours that the page can't see or change. Without a frame, in the page itself.
pub fn run_in_frame(webview: &WKWebView, frame: Option<&WKFrameInfo>, script: &str) {
    let script = NSString::from_str(script);
    let mtm = MainThreadMarker::from(webview);
    unsafe {
        let world = WKContentWorld::worldWithName(&NSString::from_str("islnd"), mtm);
        webview.evaluateJavaScript_inFrame_inContentWorld_completionHandler(
            &script, frame, &world, None,
        );
    }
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

/// Whether this is the page itself or a frame of its own origin. Only for those does a click on
/// the page count.
pub fn is_own(webview: &WKWebView, frame: &WKFrameInfo) -> bool {
    let is_page = unsafe { frame.isMainFrame() && frame.webView().as_deref() == Some(webview) };
    is_page || page(webview).is_some_and(|page| notifier::origin(frame).is_of(&page))
}

pub fn ask(site: u32, webview: &WKWebView, action: &WKNavigationAction, scheme: &str) {
    let Some(url) = (unsafe { action.request() }).URL() else {
        return;
    };
    let frame = unsafe { action.sourceFrame() };
    let is_own = frame.as_deref().is_some_and(|frame| is_own(webview, frame));
    let what = if is_own {
        Use::Question
    } else {
        Use::OtherSite
    };
    if questions::waiting(site) || input::take(site, what).is_none() {
        return;
    }
    let asker = asker(frame.as_deref());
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
    let host = unsafe { frame?.securityOrigin().host() };
    let host = text(&host);
    (!host.is_empty()).then(|| host_name(&host))
}
