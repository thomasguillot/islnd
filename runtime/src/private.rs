//! The calls into the web engine that Apple doesn't document. Each has a way to do without.

use std::cell::Cell;

use objc2::{ClassType, msg_send, rc::Retained, runtime::Sel, sel};
use objc2_foundation::NSURL;
use objc2_web_kit::{WKFrameInfo, WKNavigationResponse, WKWebView};

// SAFETY, for the calls to the web engine: each is only made once `has` or a look at the class
// found the method, on a live object that never leaves the main thread. The arguments and answers
// are those that WebKit's own headers name, which a debug build compares with the real ones.

thread_local! {
    static ASKS_BEFORE_LEAVING: Cell<bool> = const { Cell::new(false) };
    #[cfg(debug_assertions)]
    static NAMES_FRAMES: Cell<bool> = const { Cell::new(true) };
}

/// The delegate method that puts up "Leave this page?".
pub fn before_leaving() -> Sel {
    sel!(_webView:runBeforeUnloadConfirmPanelWithMessage:initiatedByFrame:completionHandler:)
}

/// The web engine looks for each delegate method it knows when it gets the delegate.
pub fn asked_for(selector: Sel) {
    if selector == before_leaving() {
        ASKS_BEFORE_LEAVING.set(true);
    }
}

/// As if this version of macOS couldn't ask pages itself.
#[cfg(debug_assertions)]
pub fn forget_leaving() {
    ASKS_BEFORE_LEAVING.set(false);
}

/// Whether the page can go at once. It answers later if not, and nothing means the web engine
/// can't ask it.
pub fn try_close(webview: &WKWebView) -> Option<bool> {
    let can_ask = has(sel!(_tryClose)) && ASKS_BEFORE_LEAVING.get();
    can_ask.then(|| unsafe { msg_send![webview, _tryClose] })
}

pub fn committed_url(webview: &WKWebView) -> Option<Option<Retained<NSURL>>> {
    has(sel!(_committedURL)).then(|| unsafe { msg_send![webview, _committedURL] })
}

/// Whether these stand for one frame, as the web engine makes a new one each time. Without this,
/// any frame of a tab may use what was lent to one of them.
pub fn is_same_frame(one: &WKFrameInfo, other: &WKFrameInfo) -> Option<bool> {
    let selector = sel!(_isSameFrame:);
    let can = WKFrameInfo::class().instance_method(selector).is_some();
    can.then(|| unsafe { msg_send![one, _isSameFrame: other] })
}

/// As if this version of macOS didn't say which frame asked for an answer.
#[cfg(debug_assertions)]
pub fn name_frames(on: bool) {
    NAMES_FRAMES.set(on);
}

/// The frame that asked for this answer, which may be to show in another one or in a new window.
/// Nothing if the app asked for it, or if this version of macOS doesn't say.
pub fn asked_by(response: &WKNavigationResponse) -> Option<Retained<WKFrameInfo>> {
    #[cfg(debug_assertions)]
    if !NAMES_FRAMES.get() {
        return None;
    }
    let selector = sel!(_navigationInitiatingFrame);
    let can = WKNavigationResponse::class().instance_method(selector);
    can.and_then(|_| unsafe { msg_send![response, _navigationInitiatingFrame] })
}

/// Ends the program behind a page, as a crash would.
pub fn end_process(webview: &WKWebView) {
    if has(sel!(_webProcessIdentifier)) {
        end(unsafe { msg_send![webview, _webProcessIdentifier] });
    }
}

/// Ends the program of a page that is still on its way. Says whether it has one of its own.
pub fn end_arriving(webview: &WKWebView) -> bool {
    let can = has(sel!(_provisionalWebProcessIdentifier));
    can && end(unsafe { msg_send![webview, _provisionalWebProcessIdentifier] })
}

fn end(process: libc::pid_t) -> bool {
    // 0 and below stand for whole groups of programs.
    // SAFETY: this only sends a signal.
    process > 0 && unsafe { libc::kill(process, libc::SIGKILL) } == 0
}

/// Names what this version of macOS lacks. Call it once there is a page.
pub fn missing() -> Vec<&'static str> {
    [
        ("_tryClose", has(sel!(_tryClose))),
        ("_committedURL", has(sel!(_committedURL))),
        ("_webProcessIdentifier", has(sel!(_webProcessIdentifier))),
        (
            "_provisionalWebProcessIdentifier",
            has(sel!(_provisionalWebProcessIdentifier)),
        ),
        (
            "_isSameFrame",
            WKFrameInfo::class()
                .instance_method(sel!(_isSameFrame:))
                .is_some(),
        ),
        (
            "_navigationInitiatingFrame",
            WKNavigationResponse::class()
                .instance_method(sel!(_navigationInitiatingFrame))
                .is_some(),
        ),
        ("the question before leaving", ASKS_BEFORE_LEAVING.get()),
    ]
    .into_iter()
    .filter_map(|(name, there)| (!there).then_some(name))
    .collect()
}

fn has(selector: Sel) -> bool {
    WKWebView::class().instance_method(selector).is_some()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn this_macos_still_has_the_private_calls() {
        let gone: Vec<_> = missing()
            .into_iter()
            .filter(|name| name.starts_with('_'))
            .collect();
        assert!(gone.is_empty(), "WebKit no longer has {gone:?}");
    }
}
