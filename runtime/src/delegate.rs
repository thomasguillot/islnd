use std::{cell::Cell, ffi::c_void};

use block2::DynBlock;
use objc2::{
    DefinedClass, MainThreadMarker, MainThreadOnly, define_class, msg_send,
    rc::{Retained, Weak},
    runtime::{AnyObject, NSObject, NSObjectProtocol, ProtocolObject, Sel},
    sel,
};
use objc2_foundation::{
    NSDictionary, NSError, NSKeyValueObservingOptions, NSObjectNSKeyValueObserverRegistration,
    NSString, NSURL, NSURLErrorCancelled, NSURLErrorDomain, NSURLErrorFailingURLErrorKey,
    NSURLRequest,
};
use objc2_web_kit::{
    WKNavigation, WKNavigationAction, WKNavigationActionPolicy, WKNavigationDelegate, WKUIDelegate,
    WKWebView, WKWebViewConfiguration, WKWindowFeatures,
};

use crate::{
    links,
    shell::{LinkAction, classify, unreachable_page},
    site,
};

const OBSERVED: [&str; 5] = ["title", "URL", "loading", "canGoBack", "canGoForward"];
const PUSH_DELAY: f64 = 0.05;

pub struct Ivars {
    // Weak, because wry's delegates hold on to the webview that holds on to this one.
    navigation: Weak<AnyObject>,
    ui: Weak<AnyObject>,
    push_planned: Cell<bool>,
}

define_class!(
    /// Stands in front of wry's own delegates, which say neither which frame asked nor
    /// why a page failed. Anything not handled here goes to them.
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "IslndSiteDelegate"]
    #[ivars = Ivars]
    pub struct SiteDelegate;

    impl SiteDelegate {
        #[unsafe(method(respondsToSelector:))]
        fn responds(&self, selector: Sel) -> bool {
            let own: bool = unsafe { msg_send![super(self), respondsToSelector: selector] };
            own || self.wry(selector).is_some()
        }

        #[unsafe(method_id(forwardingTargetForSelector:))]
        fn forwarding_target(&self, selector: Sel) -> Option<Retained<AnyObject>> {
            self.wry(selector)
        }

        #[unsafe(method(observeValueForKeyPath:ofObject:change:context:))]
        fn changed(
            &self,
            _key: Option<&NSString>,
            _object: Option<&AnyObject>,
            _change: Option<&NSDictionary<NSString, AnyObject>>,
            _context: *mut c_void,
        ) {
            if !self.ivars().push_planned.replace(true) {
                let _: () = unsafe {
                    msg_send![
                        self,
                        performSelector: sel!(pushRow),
                        withObject: None::<&AnyObject>,
                        afterDelay: PUSH_DELAY
                    ]
                };
            }
        }

        #[unsafe(method(pushRow))]
        fn push_row(&self) {
            self.ivars().push_planned.set(false);
            site::push_row();
        }
    }

    unsafe impl NSObjectProtocol for SiteDelegate {}

    unsafe impl WKNavigationDelegate for SiteDelegate {
        #[unsafe(method(webView:decidePolicyForNavigationAction:decisionHandler:))]
        fn decide(
            &self,
            webview: &WKWebView,
            action: &WKNavigationAction,
            handler: &DynBlock<dyn Fn(WKNavigationActionPolicy)>,
        ) {
            match self.ivars().navigation.load() {
                Some(wry) if allows(webview, action) => unsafe {
                    msg_send![
                        &wry,
                        webView: webview,
                        decidePolicyForNavigationAction: action,
                        decisionHandler: handler
                    ]
                },
                _ => handler.call((WKNavigationActionPolicy::Cancel,)),
            }
        }

        #[unsafe(method(webView:didFailProvisionalNavigation:withError:))]
        fn failed(
            &self,
            webview: &WKWebView,
            _navigation: Option<&WKNavigation>,
            error: &NSError,
        ) {
            if let Some(url) = unreachable(error) {
                let host = url.host().map(|host| host.to_string()).unwrap_or_default();
                let page = NSString::from_str(&unreachable_page(&host));
                let request = NSURLRequest::requestWithURL(&url);
                unsafe { webview.loadSimulatedRequest_responseHTMLString(&request, &page) };
            }
        }
    }

    unsafe impl WKUIDelegate for SiteDelegate {
        #[unsafe(method_id(webView:createWebViewWithConfiguration:forNavigationAction:windowFeatures:))]
        fn new_window(
            &self,
            webview: &WKWebView,
            _configuration: &WKWebViewConfiguration,
            action: &WKNavigationAction,
            _features: &WKWindowFeatures,
        ) -> Option<Retained<WKWebView>> {
            let request = unsafe { action.request() };
            match request.URL().and_then(|url| links::parse(&url)).as_ref().map(classify) {
                Some(LinkAction::Web) => {
                    unsafe { webview.loadRequest(&request) };
                }
                Some(LinkAction::External(url)) => links::ask(webview, action, url.scheme()),
                _ => {}
            }
            None
        }
    }
);

impl SiteDelegate {
    fn wry(&self, selector: Sel) -> Option<Retained<AnyObject>> {
        [&self.ivars().navigation, &self.ivars().ui]
            .into_iter()
            .filter_map(Weak::load)
            .find(|delegate| responds(delegate, selector))
    }
}

fn responds(object: &AnyObject, selector: Sel) -> bool {
    unsafe { msg_send![object, respondsToSelector: selector] }
}

fn allows(webview: &WKWebView, action: &WKNavigationAction) -> bool {
    let request = unsafe { action.request() };
    let Some(url) = request.URL().and_then(|url| links::parse(&url)) else {
        return false;
    };
    match classify(&url) {
        LinkAction::Web | LinkAction::Blank => true,
        LinkAction::External(url) => {
            links::ask(webview, action, url.scheme());
            false
        }
        LinkAction::Refuse => {
            let inside = unsafe { action.targetFrame() }
                .is_some_and(|frame| !unsafe { frame.isMainFrame() });
            inside && url.scheme() == "data"
        }
    }
}

fn unreachable(error: &NSError) -> Option<Retained<NSURL>> {
    let network = unsafe { NSURLErrorDomain };
    if *error.domain() != *network || error.code() == NSURLErrorCancelled {
        return None;
    }
    let key = unsafe { NSURLErrorFailingURLErrorKey };
    let url = error
        .userInfo()
        .objectForKey(key)?
        .downcast::<NSURL>()
        .ok()?;
    links::is_web(&url).then_some(url)
}

/// A webview with its delegate. Drop it before closing the webview.
pub struct Attached {
    pub webview: Retained<WKWebView>,
    delegate: Retained<SiteDelegate>,
}

impl Attached {
    pub fn new(webview: Retained<WKWebView>, mtm: MainThreadMarker) -> Self {
        let wry: Option<Retained<AnyObject>> = unsafe { msg_send![&webview, navigationDelegate] };
        let navigation = wry.as_deref().map(Weak::new).unwrap_or_default();
        let wry: Option<Retained<AnyObject>> = unsafe { msg_send![&webview, UIDelegate] };
        let ui = wry.as_deref().map(Weak::new).unwrap_or_default();

        let delegate = SiteDelegate::alloc(mtm).set_ivars(Ivars {
            navigation,
            ui,
            push_planned: Cell::new(false),
        });
        let delegate: Retained<SiteDelegate> = unsafe { msg_send![super(delegate), init] };
        unsafe {
            webview.setNavigationDelegate(Some(ProtocolObject::from_ref(&*delegate)));
            webview.setUIDelegate(Some(ProtocolObject::from_ref(&*delegate)));
            for key in OBSERVED {
                webview.addObserver_forKeyPath_options_context(
                    &delegate,
                    &NSString::from_str(key),
                    NSKeyValueObservingOptions::empty(),
                    std::ptr::null_mut(),
                );
            }
        }
        Self { webview, delegate }
    }
}

impl Drop for Attached {
    fn drop(&mut self) {
        for key in OBSERVED {
            unsafe {
                self.webview
                    .removeObserver_forKeyPath(&self.delegate, &NSString::from_str(key));
            }
        }
    }
}
