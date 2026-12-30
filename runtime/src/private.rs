//! The calls into the web engine that Apple doesn't document. Each has a way to do without.

use std::cell::Cell;

use objc2::{ClassType, msg_send, rc::Retained, runtime::Sel, sel};
use objc2_foundation::NSURL;
use objc2_web_kit::{WKFrameInfo, WKWebView};

thread_local! {
    static ASKS_BEFORE_LEAVING: Cell<bool> = const { Cell::new(false) };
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

/// Ends the program behind a page, as a crash would.
pub fn end_process(webview: &WKWebView) {
    if has(sel!(_webProcessIdentifier)) {
        let process: libc::pid_t = unsafe { msg_send![webview, _webProcessIdentifier] };
        // 0 and below stand for whole groups of programs.
        if process > 0 {
            // SAFETY: this only sends a signal.
            unsafe { libc::kill(process, libc::SIGKILL) };
        }
    }
}

/// Names what this version of macOS lacks. Call it once there is a page.
pub fn missing() -> Vec<&'static str> {
    [
        ("_tryClose", has(sel!(_tryClose))),
        ("_committedURL", has(sel!(_committedURL))),
        ("_webProcessIdentifier", has(sel!(_webProcessIdentifier))),
        (
            "_isSameFrame",
            WKFrameInfo::class()
                .instance_method(sel!(_isSameFrame:))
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
