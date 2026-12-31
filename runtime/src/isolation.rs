//! Closes Tauri's own ways into the app for sites. They get no commands, and what they send there
//! could end the app.

use std::cell::RefCell;

use objc2::{
    MainThreadMarker, MainThreadOnly, define_class, msg_send,
    rc::Retained,
    runtime::{NSObject, NSObjectProtocol, ProtocolObject},
};
use objc2_foundation::{NSError, NSURLErrorDomain, NSURLErrorUnsupportedURL, ns_string};
use objc2_web_kit::{WKURLSchemeHandler, WKURLSchemeTask, WKWebView, WKWebViewConfiguration};

// SAFETY, for the calls to the web engine without a note of their own: its views, frames and
// actions never leave the main thread, as their types make sure, and every argument is alive and of
// the kind the method takes.

define_class!(
    // SAFETY: NSObject has no rules for its subclasses.
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "IslndClosedScheme"]
    struct Closed;

    unsafe impl NSObjectProtocol for Closed {}

    unsafe impl WKURLSchemeHandler for Closed {
        #[unsafe(method(webView:startURLSchemeTask:))]
        fn start(&self, _webview: &WKWebView, task: &ProtocolObject<dyn WKURLSchemeTask>) {
            let error = unsafe {
                NSError::errorWithDomain_code_userInfo(
                    NSURLErrorDomain,
                    NSURLErrorUnsupportedURL,
                    None,
                )
            };
            unsafe { task.didFailWithError(&error) };
        }

        #[unsafe(method(webView:stopURLSchemeTask:))]
        fn stop(&self, _webview: &WKWebView, _task: &ProtocolObject<dyn WKURLSchemeTask>) {}
    }
);

thread_local! {
    static CLOSED: RefCell<Option<Retained<Closed>>> = const { RefCell::new(None) };
}

/// Takes Tauri's addresses before Tauri does, which then leaves them alone. A page's own windows
/// get a copy of this.
pub fn close_schemes(configuration: &WKWebViewConfiguration, mtm: MainThreadMarker) {
    let closed = CLOSED.with_borrow_mut(|closed| {
        // SAFETY: the plain init of NSObject.
        let new = || unsafe { msg_send![super(Closed::alloc(mtm).set_ivars(())), init] };
        closed.get_or_insert_with(new).clone()
    });
    for scheme in [ns_string!("ipc"), ns_string!("tauri")] {
        unsafe {
            configuration
                .setURLSchemeHandler_forURLScheme(Some(ProtocolObject::from_ref(&*closed)), scheme);
        }
    }
}

/// Takes away the handler that wry adds with a web view. A page in it can't have run yet.
pub fn remove_ipc(webview: &WKWebView) {
    unsafe {
        let controller = webview.configuration().userContentController();
        controller.removeScriptMessageHandlerForName(ns_string!("ipc"));
    }
}
