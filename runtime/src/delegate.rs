use std::{
    cell::{Cell, RefCell},
    ffi::c_void,
    time::{Duration, Instant},
};

use block2::DynBlock;
use objc2::{
    DefinedClass, MainThreadMarker, MainThreadOnly, Message, define_class, msg_send,
    rc::{Retained, Weak},
    runtime::{AnyObject, Bool, NSObject, NSObjectProtocol, ProtocolObject, Sel},
    sel,
};
use objc2_foundation::{
    NSDictionary, NSError, NSHTTPURLResponse, NSKeyValueObservingOptions, NSNumber,
    NSObjectNSKeyValueObserverRegistration, NSString, NSURL, NSURLErrorCancelled, NSURLErrorDomain,
    NSURLErrorFailingURLErrorKey, NSURLErrorFailingURLPeerTrustErrorKey,
    NSURLErrorServerCertificateHasBadDate, NSURLErrorServerCertificateHasUnknownRoot,
    NSURLErrorServerCertificateNotYetValid, NSURLErrorServerCertificateUntrusted, NSURLRequest,
};
use objc2_web_kit::{
    WKContentWorld, WKDownload, WKFrameInfo, WKNavigation, WKNavigationAction,
    WKNavigationActionPolicy, WKNavigationDelegate, WKNavigationResponse,
    WKNavigationResponsePolicy, WKNavigationType, WKUIDelegate, WKWebView, WKWebViewConfiguration,
    WKWindowFeatures,
};
use tauri::Url;

use crate::{
    address::readable_host,
    dialogs::{self, Patience, Turn},
    downloads,
    input::{self, Use},
    later::later,
    links, questions,
    shell::{
        LinkAction, NewWindow, can_download, classify, new_window, not_private_page, stopped_page,
        unreachable_page,
    },
    site::{self, Source},
};

const OBSERVED: [&str; 6] = [
    "title",
    "URL",
    "loading",
    "estimatedProgress",
    "canGoBack",
    "canGoForward",
];
const PUSH_DELAY: f64 = 0.05;
const CRASHED_AGAIN: Duration = Duration::from_secs(60);

pub struct Ivars {
    id: u32,
    /// A page opened it for an address that hasn't shown yet.
    empty: Cell<bool>,
    // Weak, because wry's delegates hold on to the webview that holds on to this one.
    navigation: Weak<AnyObject>,
    ui: Weak<AnyObject>,
    push_planned: Cell<bool>,
    patience: RefCell<Patience>,
    crashed_at: Cell<Option<Instant>>,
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
            site::changed(self.ivars().id);
        }

        // Not public. Without it, the web engine leaves pages without asking.
        #[unsafe(method(_webView:runBeforeUnloadConfirmPanelWithMessage:initiatedByFrame:completionHandler:))]
        fn before_leaving(
            &self,
            _webview: &WKWebView,
            _message: Option<&NSString>,
            frame: &WKFrameInfo,
            handler: &DynBlock<dyn Fn(Bool)>,
        ) {
            dialogs::leave(self.ivars().id, frame, handler);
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
            let request = unsafe { action.request() };
            let Some(url) = request.URL().and_then(|url| links::parse(&url)) else {
                return handler.call((WKNavigationActionPolicy::Cancel,));
            };
            if unsafe { action.shouldPerformDownload() } {
                let host = frame_host(unsafe { action.sourceFrame() }.as_deref());
                let handler = handler.copy();
                return self.allow_download(&url, host, move |yes| {
                    handler.call((if yes {
                        WKNavigationActionPolicy::Download
                    } else {
                        WKNavigationActionPolicy::Cancel
                    },));
                });
            }
            let allowed = self.allows(action, &url) && !self.open_as_tab(webview, action, &url);
            handler.call((if allowed {
                WKNavigationActionPolicy::Allow
            } else {
                WKNavigationActionPolicy::Cancel
            },));
        }

        #[unsafe(method(webView:decidePolicyForNavigationResponse:decisionHandler:))]
        fn decide_response(
            &self,
            webview: &WKWebView,
            response: &WKNavigationResponse,
            handler: &DynBlock<dyn Fn(WKNavigationResponsePolicy)>,
        ) {
            let answer = unsafe { response.response() };
            let attached = answer
                .downcast_ref::<NSHTTPURLResponse>()
                .is_some_and(is_attachment);
            if unsafe { response.canShowMIMEType() } && !attached {
                return handler.call((WKNavigationResponsePolicy::Allow,));
            }
            let Some(url) = answer.URL().and_then(|url| links::parse(&url)) else {
                return handler.call((WKNavigationResponsePolicy::Cancel,));
            };
            // A frame's file is named after where it comes from, not after the page around it.
            let page = links::page(webview)
                .filter(|_| unsafe { response.isForMainFrame() })
                .filter(Url::has_host);
            let host = page.as_ref().unwrap_or(&url).host_str().map(readable_host);
            let handler = handler.copy();
            self.allow_download(&url, host, move |yes| {
                handler.call((if yes {
                    WKNavigationResponsePolicy::Download
                } else {
                    WKNavigationResponsePolicy::Cancel
                },));
            });
        }

        #[unsafe(method(webView:didCommitNavigation:))]
        fn committed(&self, webview: &WKWebView, navigation: Option<&WKNavigation>) {
            if links::page(webview).is_some_and(|url| url.scheme() != "about") {
                self.ivars().empty.set(false);
            }
            if let Some(wry) = self.ivars().navigation.load() {
                let _: () =
                    unsafe { msg_send![&wry, webView: webview, didCommitNavigation: navigation] };
            }
            site::changed(self.ivars().id);
        }

        #[unsafe(method(webView:navigationAction:didBecomeDownload:))]
        fn action_downloads(
            &self,
            _webview: &WKWebView,
            _action: &WKNavigationAction,
            download: &WKDownload,
        ) {
            self.follow(download);
        }

        #[unsafe(method(webView:navigationResponse:didBecomeDownload:))]
        fn response_downloads(
            &self,
            _webview: &WKWebView,
            _response: &WKNavigationResponse,
            download: &WKDownload,
        ) {
            self.follow(download);
        }

        #[unsafe(method(webViewWebContentProcessDidTerminate:))]
        fn crashed(&self, webview: &WKWebView) {
            questions::forget(self.ivars().id);
            let before = self.ivars().crashed_at.replace(Some(Instant::now()));
            if before.is_none_or(|at| at.elapsed() >= CRASHED_AGAIN) {
                unsafe { webview.reload() };
            } else if let Some(url) = unsafe { webview.URL() } {
                show_instead(webview, &url, stopped_page);
            }
        }

        #[unsafe(method(webView:didFailProvisionalNavigation:withError:))]
        fn failed(
            &self,
            webview: &WKWebView,
            _navigation: Option<&WKNavigation>,
            error: &NSError,
        ) {
            let Some(url) = failed_page(error) else {
                return;
            };
            if is_certificate_problem(error) {
                show_instead(webview, &url, not_private_page);
            } else {
                show_instead(webview, &url, unreachable_page);
            }
        }
    }

    unsafe impl WKUIDelegate for SiteDelegate {
        #[unsafe(method_id(webView:createWebViewWithConfiguration:forNavigationAction:windowFeatures:))]
        fn new_window(
            &self,
            webview: &WKWebView,
            configuration: &WKWebViewConfiguration,
            action: &WKNavigationAction,
            features: &WKWindowFeatures,
        ) -> Option<Retained<WKWebView>> {
            self.make_window(webview, configuration, action, features)
        }

        #[unsafe(method(webViewDidClose:))]
        fn closed(&self, _webview: &WKWebView) {
            let id = self.ivars().id;
            // The web engine gives a slow page up, even while its question is on screen.
            if !(site::is_closing(id) && questions::waiting(id)) {
                later(0.0, move || site::close(id));
            }
        }

        #[unsafe(method(webView:runJavaScriptAlertPanelWithMessage:initiatedByFrame:completionHandler:))]
        fn alert(
            &self,
            _webview: &WKWebView,
            message: &NSString,
            frame: &WKFrameInfo,
            handler: &DynBlock<dyn Fn()>,
        ) {
            dialogs::alert(self.ivars().id, frame, message, handler);
        }

        #[unsafe(method(webView:runJavaScriptConfirmPanelWithMessage:initiatedByFrame:completionHandler:))]
        fn confirm(
            &self,
            _webview: &WKWebView,
            message: &NSString,
            frame: &WKFrameInfo,
            handler: &DynBlock<dyn Fn(Bool)>,
        ) {
            dialogs::confirm(self.ivars().id, frame, message, handler);
        }

        #[unsafe(method(webView:runJavaScriptTextInputPanelWithPrompt:defaultText:initiatedByFrame:completionHandler:))]
        fn prompt(
            &self,
            _webview: &WKWebView,
            message: &NSString,
            text: Option<&NSString>,
            frame: &WKFrameInfo,
            handler: &DynBlock<dyn Fn(*mut NSString)>,
        ) {
            dialogs::prompt(self.ivars().id, frame, message, text, handler);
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

    fn allows(&self, action: &WKNavigationAction, url: &Url) -> bool {
        match classify(url) {
            LinkAction::Web | LinkAction::Blank => true,
            LinkAction::External(url) => {
                links::ask(self.ivars().id, action, url.scheme());
                false
            }
            LinkAction::Refuse => {
                let inside = unsafe { action.targetFrame() }
                    .is_some_and(|frame| !unsafe { frame.isMainFrame() });
                inside && url.scheme() == "data"
            }
        }
    }

    fn make_window(
        &self,
        webview: &WKWebView,
        configuration: &WKWebViewConfiguration,
        action: &WKNavigationAction,
        features: &WKWindowFeatures,
    ) -> Option<Retained<WKWebView>> {
        let id = self.ivars().id;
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
            site::open_popup(webview, &url, configuration, size, position)?
        } else {
            site::open_tab(Source::Page(&url, configuration), background)?
        };
        input::lend_download(new);
        Some(view)
    }

    /// Turns a middle or Command click on a link into a tab. The frame opens it itself, so the
    /// address gets the request a link would send.
    fn open_as_tab(&self, webview: &WKWebView, action: &WKNavigationAction, url: &Url) -> bool {
        let followed = unsafe { action.navigationType() } == WKNavigationType::LinkActivated;
        let stays = unsafe { action.targetFrame() }.is_some();
        if !followed || !stays || !input::wants_tab(self.ivars().id) {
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

    fn allow_download(&self, url: &Url, host: Option<String>, decide: impl FnOnce(bool) + 'static) {
        if can_download(url) {
            downloads::allow(self.ivars().id, host, decide);
        } else {
            decide(false);
        }
    }

    fn follow(&self, download: &WKDownload) {
        downloads::follow(download);
        let id = self.ivars().id;
        later(0.0, move || site::close_if_empty(id));
    }
}

fn responds(object: &AnyObject, selector: Sel) -> bool {
    unsafe { msg_send![object, respondsToSelector: selector] }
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

fn frame_host(frame: Option<&WKFrameInfo>) -> Option<String> {
    let host = unsafe { frame?.securityOrigin().host() }.to_string();
    (!host.is_empty()).then(|| readable_host(&host))
}

fn is_attachment(response: &NSHTTPURLResponse) -> bool {
    let header = response.valueForHTTPHeaderField(&NSString::from_str("Content-Disposition"));
    header.is_some_and(|header| {
        let header = header.to_string();
        let kind = header.split(';').next().unwrap_or_default();
        kind.trim().eq_ignore_ascii_case("attachment")
    })
}

fn failed_page(error: &NSError) -> Option<Retained<NSURL>> {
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

fn is_certificate_problem(error: &NSError) -> bool {
    let key = unsafe { NSURLErrorFailingURLPeerTrustErrorKey };
    error.userInfo().objectForKey(key).is_some()
        || [
            NSURLErrorServerCertificateHasBadDate,
            NSURLErrorServerCertificateHasUnknownRoot,
            NSURLErrorServerCertificateNotYetValid,
            NSURLErrorServerCertificateUntrusted,
        ]
        .contains(&error.code())
}

/// Shows a page of ours at the address it stands in for, so Reload tries that address again.
fn show_instead(webview: &WKWebView, url: &NSURL, page: fn(&str) -> String) {
    let host = url.host().map(|host| readable_host(&host.to_string()));
    let page = NSString::from_str(&page(&host.unwrap_or_default()));
    let request = NSURLRequest::requestWithURL(url);
    unsafe { webview.loadSimulatedRequest_responseHTMLString(&request, &page) };
}

/// A webview with its delegate. Drop it before closing the webview.
pub struct Attached {
    pub webview: Retained<WKWebView>,
    delegate: Retained<SiteDelegate>,
}

impl Attached {
    pub fn new(webview: Retained<WKWebView>, id: u32, empty: bool, mtm: MainThreadMarker) -> Self {
        let wry: Option<Retained<AnyObject>> = unsafe { msg_send![&webview, navigationDelegate] };
        let navigation = wry.as_deref().map(Weak::new).unwrap_or_default();
        let wry: Option<Retained<AnyObject>> = unsafe { msg_send![&webview, UIDelegate] };
        let ui = wry.as_deref().map(Weak::new).unwrap_or_default();

        let delegate = SiteDelegate::alloc(mtm).set_ivars(Ivars {
            id,
            empty: Cell::new(empty),
            navigation,
            ui,
            push_planned: Cell::new(false),
            patience: RefCell::default(),
            crashed_at: Cell::new(None),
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

    pub fn is_empty(&self) -> bool {
        self.delegate.ivars().empty.get()
    }

    pub fn turn(&self, pressed: Option<Instant>, now: Instant) -> Turn {
        let mut patience = self.delegate.ivars().patience.borrow_mut();
        patience.turn(&self.host(), pressed, now)
    }

    pub fn stop_asking(&self) {
        let mut patience = self.delegate.ivars().patience.borrow_mut();
        patience.stop(&self.host());
    }

    pub fn start_over(&self) {
        self.delegate.ivars().patience.borrow_mut().start_over();
    }

    fn host(&self) -> String {
        let page = links::page(&self.webview);
        page.and_then(|url| url.host_str().map(ToOwned::to_owned))
            .unwrap_or_default()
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
