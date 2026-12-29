use std::cell::Cell;

use block2::RcBlock;
use objc2::{MainThreadMarker, rc::Retained};
use objc2_app_kit::{
    NSAlert, NSAlertFirstButtonReturn, NSAlertSecondButtonReturn, NSEvent, NSEventType, NSWindow,
    NSWorkspace,
};
use objc2_foundation::{NSString, NSURL};
use objc2_web_kit::{WKNavigationAction, WKWebView};
use tauri::Url;

use crate::{
    input,
    shell::{LinkAction, classify},
};

thread_local! {
    static ASKING: Cell<bool> = const { Cell::new(false) };
}

pub fn parse(url: &NSURL) -> Option<Url> {
    Url::parse(&url.absoluteString()?.to_string()).ok()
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

pub fn ask(webview: &WKWebView, action: &WKNavigationAction, scheme: &str) {
    let (Some(url), Some(window)) = (unsafe { action.request() }.URL(), webview.window()) else {
        return;
    };
    if ASKING.get() || !input::take() {
        return;
    }
    ASKING.set(true);

    let mtm = MainThreadMarker::from(webview);
    let alert = NSAlert::new(mtm);
    alert.setMessageText(&NSString::from_str("Open this link in another app?"));
    alert.setInformativeText(&NSString::from_str(&format!(
        "{} wants to open a \"{scheme}\" link.",
        asker(action)
    )));
    let cancel = alert.addButtonWithTitle(&NSString::from_str("Cancel"));
    cancel.setKeyEquivalent(&NSString::from_str("\r"));
    alert.addButtonWithTitle(&NSString::from_str("Open"));

    let done = RcBlock::new(move |answer| {
        ASKING.set(false);
        if answer == NSAlertSecondButtonReturn {
            open(&url);
        }
    });
    alert.beginSheetModalForWindow_completionHandler(&window, Some(&done));
}

/// Cancels the question when Escape is pressed in it. AppKit gives a button one key, and
/// Cancel has Return.
pub fn cancel_with_escape(event: &NSEvent, window: &NSWindow) {
    const ESCAPE: u16 = 53;
    if ASKING.get()
        && event.r#type() == NSEventType::KeyDown
        && event.keyCode() == ESCAPE
        && let Some(parent) = window.sheetParent()
    {
        parent.endSheet_returnCode(window, NSAlertFirstButtonReturn);
    }
}

// The frame that asked, not the page around it: an ad must not borrow the site's name.
fn asker(action: &WKNavigationAction) -> String {
    let host = unsafe { action.sourceFrame() }
        .map(|frame| unsafe { frame.securityOrigin().host() })
        .map(|host: Retained<NSString>| host.to_string())
        .unwrap_or_default();
    if host.is_empty() {
        "This page".to_owned()
    } else {
        host
    }
}
