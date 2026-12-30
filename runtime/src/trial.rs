//! Tells whether rules break a page. The page is an empty one at the same address, so the web engine
//! asks the rules about it, and the site hears nothing.

use std::cell::Cell;

use objc2::{
    DefinedClass, MainThreadMarker, MainThreadOnly, define_class, msg_send,
    rc::Retained,
    runtime::{NSObject, NSObjectProtocol, ProtocolObject},
};
use objc2_foundation::{NSError, NSRect, NSURLRequest, ns_string};
use objc2_web_kit::{
    WKNavigation, WKNavigationDelegate, WKWebView, WKWebViewConfiguration, WKWebsiteDataStore,
};

use crate::{blocking::List, border::guarded, later::later, private};

const LIMIT: f64 = 3.0;

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Verdict {
    Passed,
    Fails,
    Hangs,
}

type Then = Box<dyn FnOnce(Verdict)>;

define_class!(
    // SAFETY: NSObject has no rules for its subclasses.
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "IslndTrial"]
    #[ivars = Cell<Option<Then>>]
    struct Trial;

    unsafe impl NSObjectProtocol for Trial {}

    unsafe impl WKNavigationDelegate for Trial {
        #[unsafe(method(webView:didFinishNavigation:))]
        fn finished(&self, _webview: &WKWebView, _navigation: Option<&WKNavigation>) {
            self.end(Verdict::Passed);
        }

        #[unsafe(method(webView:didFailProvisionalNavigation:withError:))]
        fn failed(
            &self,
            _webview: &WKWebView,
            _navigation: Option<&WKNavigation>,
            _error: &NSError,
        ) {
            self.end(Verdict::Fails);
        }

        #[unsafe(method(webViewWebContentProcessDidTerminate:))]
        fn crashed(&self, _webview: &WKWebView) {
            self.end(Verdict::Fails);
        }
    }
);

impl Trial {
    /// Says whether this is the first verdict.
    fn end(&self, verdict: Verdict) -> bool {
        let then = self.ivars().take();
        let is_first = then.is_some();
        then.into_iter()
            .for_each(|then| guarded((), || then(verdict)));
        is_first
    }
}

pub fn run(lists: &[List], request: &NSURLRequest, then: impl FnOnce(Verdict) + 'static) {
    let mtm = MainThreadMarker::from(&*lists[0]);
    let Some(url) = request.URL() else { return };
    let then: Then = Box::new(then);
    let trial = Trial::alloc(mtm).set_ivars(Cell::new(Some(then)));
    // SAFETY: the plain init of NSObject.
    let trial: Retained<Trial> = unsafe { msg_send![super(trial), init] };
    // SAFETY: called on the main thread. The web view doesn't keep its delegate alive, but `later`
    // below does.
    let view = unsafe {
        let configuration = WKWebViewConfiguration::new(mtm);
        configuration.setWebsiteDataStore(&WKWebsiteDataStore::nonPersistentDataStore(mtm));
        let controller = configuration.userContentController();
        for list in lists {
            controller.addContentRuleList(list);
        }
        let view = WKWebView::alloc(mtm);
        let view = WKWebView::initWithFrame_configuration(view, NSRect::ZERO, &configuration);
        view.setNavigationDelegate(Some(ProtocolObject::from_ref(&*trial)));
        view.loadSimulatedRequest_responseHTMLString(
            &NSURLRequest::requestWithURL(&url),
            ns_string!("<!doctype html>"),
        );
        view
    };
    // This also keeps both alive until then.
    later(LIMIT, move || {
        if trial.end(Verdict::Hangs) {
            private::end_process(&view);
        }
    });
}
