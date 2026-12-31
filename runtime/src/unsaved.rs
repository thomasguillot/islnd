//! Asks a page about unsaved changes when the web engine can't do it for us.

use block2::RcBlock;
use islnd_core::log;
use objc2::runtime::AnyObject;
use objc2_foundation::{NSError, NSNumber, NSString};
use objc2_web_kit::WKWebView;

use crate::dialogs;

/// Runs the page's own check, as the web engine would.
const SCRIPT: &str = "(()=>{\
    const e=document.createEvent('BeforeUnloadEvent');\
    e.initEvent('beforeunload',false,true);\
    dispatchEvent(e);\
    return e.defaultPrevented||e.returnValue===false||typeof e.returnValue==='string'&&e.returnValue!==''\
})()";

pub fn ask(id: u32, webview: &WKWebView) {
    let done = RcBlock::new(move |answer: *mut AnyObject, error: *mut NSError| {
        if !error.is_null() {
            log("can't ask a page about unsaved changes");
        }
        let answer =
            // SAFETY: the web engine gives a valid object or none.
            unsafe { answer.as_ref() }.and_then(|answer| answer.downcast_ref::<NSNumber>());
        if answer.is_some_and(NSNumber::boolValue) {
            dialogs::leave_page(id, "This page".to_owned(), |_| {});
        }
    });
    let script = NSString::from_str(SCRIPT);
    // SAFETY: called on the main thread, and the web engine copies the block.
    unsafe { webview.evaluateJavaScript_completionHandler(&script, Some(&done)) };
}
