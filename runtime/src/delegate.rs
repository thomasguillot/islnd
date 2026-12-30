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
    NSDictionary, NSError, NSHTTPURLResponse, NSKeyValueObservingOptions,
    NSObjectNSKeyValueObserverRegistration, NSString, NSURL, NSURLRequest,
};
use objc2_web_kit::{
    WKBackForwardListItem, WKDownload, WKFrameInfo, WKNavigation, WKNavigationAction,
    WKNavigationActionPolicy, WKNavigationDelegate, WKNavigationResponse,
    WKNavigationResponsePolicy, WKNavigationType, WKUIDelegate, WKWebView, WKWebViewConfiguration,
    WKWindowFeatures,
};
use tauri::Url;

use crate::{
    address::readable_host,
    blocking,
    border::{Once, guarded},
    closing,
    dialogs::{self, Patience, Turn},
    downloads, failure, input,
    later::later,
    links, new_window, notifier, permission, private,
    questions::{self, Topic},
    row,
    shell::{LinkAction, can_download, classify},
    site,
    text::text,
    trial::Verdict,
};

// SAFETY, for the calls to the web engine without a note of their own: its views, frames and
// actions never leave the main thread, as their types make sure, and every argument is alive and of
// the kind the method takes. What it hands to a delegate is valid until the method returns, and
// what is kept for longer is retained.

const OBSERVED: [&str; 7] = [
    "title",
    "URL",
    "loading",
    "estimatedProgress",
    "canGoBack",
    "canGoForward",
    "fullscreenState",
];
const PUSH_DELAY: f64 = 0.05;
const ASKED_LIMIT: usize = 50;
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
    /// What was asked for and isn't on screen yet, and how many times something was.
    arriving: RefCell<Option<Arriving>>,
    loads: Cell<u32>,
    /// The page on screen crashed, and none has arrived since.
    is_gone: Cell<bool>,
    /// The places that a page of ours stands in for, or that would only send a form the person
    /// doesn't want to send. Back and Forward skip them.
    skipped: RefCell<Vec<Place>>,
    /// Where Back or Forward is about to go.
    stepping: RefCell<Option<Place>>,
    /// Addresses on their way, each with the frame that asked for it.
    asked: RefCell<Vec<(Retained<NSURL>, Retained<WKFrameInfo>)>>,
}

type Place = Retained<WKBackForwardListItem>;

#[derive(Clone)]
struct Arriving {
    request: Retained<NSURLRequest>,
    /// Known once the load starts, which is after the page before had its say.
    navigation: Option<Retained<WKNavigation>>,
}

define_class!(
    /// Stands in front of wry's own delegates, which say neither which frame asked nor
    /// why a page failed. Anything not handled here goes to them.
    // SAFETY: NSObject has no rules for its subclasses, and this one has no Drop.
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "IslndSiteDelegate"]
    #[ivars = Ivars]
    pub struct SiteDelegate;

    impl SiteDelegate {
        #[unsafe(method(respondsToSelector:))]
        fn responds(&self, selector: Sel) -> bool {
            private::asked_for(selector);
            // SAFETY: NSObject has this method, which takes a selector and gives a boolean.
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
                // SAFETY: `pushRow` is below and takes nothing. The run loop keeps this object
                // until then.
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
            guarded((), || row::changed(self.ivars().id));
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
            let answer = yes_or_no(handler);
            answer.or(false, || dialogs::leave(self.ivars().id, frame, answer.clone()));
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
            let handler = handler.copy();
            let answer = Once::new(move |policy| handler.call((policy,)));
            answer.or(WKNavigationActionPolicy::Cancel, || {
                self.decide_on(webview, action, answer.clone());
            });
        }

        #[unsafe(method(webView:decidePolicyForNavigationResponse:decisionHandler:))]
        fn decide_response(
            &self,
            webview: &WKWebView,
            response: &WKNavigationResponse,
            handler: &DynBlock<dyn Fn(WKNavigationResponsePolicy)>,
        ) {
            let handler = handler.copy();
            let answer = Once::new(move |policy| handler.call((policy,)));
            answer.or(WKNavigationResponsePolicy::Cancel, || {
                self.decide_on_response(webview, response, answer.clone());
            });
        }

        #[unsafe(method(webView:didStartProvisionalNavigation:))]
        fn started(&self, _webview: &WKWebView, navigation: Option<&WKNavigation>) {
            guarded((), || self.name_load(navigation));
        }

        #[unsafe(method(webView:didReceiveServerRedirectForProvisionalNavigation:))]
        fn redirected(&self, _webview: &WKWebView, navigation: Option<&WKNavigation>) {
            guarded((), || self.name_load(navigation));
        }

        #[unsafe(method(webView:didCommitNavigation:))]
        fn committed(&self, webview: &WKWebView, navigation: Option<&WKNavigation>) {
            if links::page(webview).is_some_and(|url| url.scheme() != "about") {
                self.ivars().empty.set(false);
            }
            if let Some(wry) = self.ivars().navigation.load() {
                // SAFETY: wry's delegate has this method, and gets the arguments WebKit gave.
                let _: () =
                    unsafe { msg_send![&wry, webView: webview, didCommitNavigation: navigation] };
            }
            guarded((), || {
                self.arrived(webview);
                questions::withdraw(self.ivars().id, Topic::Sending);
                input::left(self.ivars().id);
                notifier::left(self.ivars().id);
                row::changed(self.ivars().id);
            });
        }

        #[unsafe(method(webView:navigationAction:didBecomeDownload:))]
        fn action_downloads(
            &self,
            _webview: &WKWebView,
            _action: &WKNavigationAction,
            download: &WKDownload,
        ) {
            guarded((), || self.follow(download));
        }

        #[unsafe(method(webView:navigationResponse:didBecomeDownload:))]
        fn response_downloads(
            &self,
            _webview: &WKWebView,
            _response: &WKNavigationResponse,
            download: &WKDownload,
        ) {
            guarded((), || self.follow(download));
        }

        #[unsafe(method(webViewWebContentProcessDidTerminate:))]
        fn crashed(&self, webview: &WKWebView) {
            guarded((), || self.recover(webview));
        }

        #[unsafe(method(webView:didFailProvisionalNavigation:withError:))]
        fn failed(
            &self,
            webview: &WKWebView,
            navigation: Option<&WKNavigation>,
            error: &NSError,
        ) {
            guarded((), || self.explain(webview, navigation, error));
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
            guarded(None, || {
                new_window::open(self.ivars().id, webview, configuration, action, features)
            })
        }

        #[unsafe(method(webViewDidClose:))]
        fn closed(&self, _webview: &WKWebView) {
            let id = self.ivars().id;
            later(0.0, move || closing::closed(id));
        }

        #[unsafe(method(webView:runJavaScriptAlertPanelWithMessage:initiatedByFrame:completionHandler:))]
        fn alert(
            &self,
            _webview: &WKWebView,
            message: &NSString,
            frame: &WKFrameInfo,
            handler: &DynBlock<dyn Fn()>,
        ) {
            let handler = handler.copy();
            let done = Once::new(move |()| handler.call(()));
            done.or((), || dialogs::alert(self.ivars().id, frame, message, done.clone()));
        }

        #[unsafe(method(webView:runJavaScriptConfirmPanelWithMessage:initiatedByFrame:completionHandler:))]
        fn confirm(
            &self,
            _webview: &WKWebView,
            message: &NSString,
            frame: &WKFrameInfo,
            handler: &DynBlock<dyn Fn(Bool)>,
        ) {
            let answer = yes_or_no(handler);
            answer.or(false, || dialogs::confirm(self.ivars().id, frame, message, answer.clone()));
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
            let handler = handler.copy();
            let answer = Once::new(move |answer: Option<String>| {
                let answer = answer.map(|answer| NSString::from_str(&answer));
                let answer = answer.as_ref().map_or(std::ptr::null_mut(), |answer| {
                    Retained::as_ptr(answer).cast_mut()
                });
                handler.call((answer,));
            });
            answer.or(None, || {
                dialogs::prompt(self.ivars().id, frame, message, text, answer.clone());
            });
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

    fn decide_on(
        &self,
        webview: &WKWebView,
        action: &WKNavigationAction,
        answer: Once<WKNavigationActionPolicy>,
    ) {
        let request = unsafe { action.request() };
        let Some(url) = request.URL().and_then(|url| links::parse(&url)) else {
            return answer.give(WKNavigationActionPolicy::Cancel);
        };
        if unsafe { action.shouldPerformDownload() } {
            let frame = unsafe { action.sourceFrame() };
            return self.allow_download(webview, frame.as_deref(), &url, move |yes| {
                answer.give(if yes {
                    WKNavigationActionPolicy::Download
                } else {
                    WKNavigationActionPolicy::Cancel
                });
            });
        }
        if unsafe { action.navigationType() } == WKNavigationType::FormResubmitted {
            return self.ask_to_send(webview, action, answer);
        }
        let allowed = self.allows(webview, action, &url)
            && !new_window::open_as_tab(self.ivars().id, webview, action, &url);
        if allowed {
            self.note_asked(action, &request);
            self.expect(webview, action, &request);
        }
        answer.give(if allowed {
            WKNavigationActionPolicy::Allow
        } else {
            WKNavigationActionPolicy::Cancel
        });
    }

    fn decide_on_response(
        &self,
        webview: &WKWebView,
        response: &WKNavigationResponse,
        answer: Once<WKNavigationResponsePolicy>,
    ) {
        let reply = unsafe { response.response() };
        let noted = self.take_asked(webview, reply.URL().as_deref());
        let attached = reply
            .downcast_ref::<NSHTTPURLResponse>()
            .is_some_and(is_attachment);
        if unsafe { response.canShowMIMEType() } && !attached {
            return answer.give(WKNavigationResponsePolicy::Allow);
        }
        let Some(url) = reply.URL().and_then(|url| links::parse(&url)) else {
            return answer.give(WKNavigationResponsePolicy::Cancel);
        };
        let frame = private::asked_by(response).or(noted);
        self.allow_download(webview, frame.as_deref(), &url, move |yes| {
            answer.give(if yes {
                WKNavigationResponsePolicy::Download
            } else {
                WKNavigationResponsePolicy::Cancel
            });
        });
    }

    fn recover(&self, webview: &WKWebView) {
        questions::forget(self.ivars().id);
        self.ivars().is_gone.set(true);
        let before = self.ivars().crashed_at.replace(Some(Instant::now()));
        let is_first = before.is_none_or(|at| at.elapsed() >= CRASHED_AGAIN);
        if self.is_sending() {
            self.show_stopped(webview);
        } else if is_first {
            self.load_again(webview);
        } else {
            self.examine(webview);
        }
    }

    fn explain(&self, webview: &WKWebView, navigation: Option<&WKNavigation>, error: &NSError) {
        // Only a damaged list blocks the page a person goes to. One that a page opened in a
        // window of its own may be an ad.
        if failure::is_blocked(error) && !self.ivars().empty.get() && blocking::give_up() {
            return self.load_again(webview);
        }
        // A newer load may be what ended this one.
        self.ivars()
            .arriving
            .borrow_mut()
            .take_if(|arriving| arriving.navigation.as_deref() == navigation);
        failure::report(webview, error);
    }

    /// Every step of a redirect passes here, so an answer always comes from an address noted last.
    fn note_asked(&self, action: &WKNavigationAction, request: &NSURLRequest) {
        let frame = unsafe { action.sourceFrame() };
        if let Some((url, frame)) = request.URL().zip(frame) {
            let mut asked = self.ivars().asked.borrow_mut();
            asked.push((url, frame));
            if asked.len() > ASKED_LIMIT {
                asked.remove(0);
            }
        }
    }

    /// The frame that asked for this address. If several did, one of another site comes first.
    fn take_asked(
        &self,
        webview: &WKWebView,
        url: Option<&NSURL>,
    ) -> Option<Retained<WKFrameInfo>> {
        let plain = |url: &NSURL| {
            let mut url = links::parse(url)?;
            url.set_fragment(None);
            Some(url)
        };
        let wanted = plain(url?)?;
        let mut asked = self.ivars().asked.borrow_mut();
        let found = asked.extract_if(.., |(url, _)| plain(url).as_ref() == Some(&wanted));
        let found: Vec<_> = found.map(|(_, frame)| frame).collect();
        let other = found.iter().find(|frame| !self.is_own(webview, frame));
        other.or(found.first()).cloned()
    }

    /// Until a window has a site of its own, it belongs to the page that opened it.
    fn is_own(&self, webview: &WKWebView, frame: &WKFrameInfo) -> bool {
        let is_new = || !links::page(webview).is_some_and(|page| page.has_host());
        let opener = unsafe { frame.webView() };
        let opener = opener.filter(|_| self.ivars().empty.get() || is_new());
        links::is_own(opener.as_deref().unwrap_or(webview), frame)
    }

    /// Notes the page that comes next. A jump within the one on screen brings none.
    fn expect(&self, webview: &WKWebView, action: &WKNavigationAction, request: &NSURLRequest) {
        let is_main =
            unsafe { action.targetFrame() }.is_some_and(|frame| unsafe { frame.isMainFrame() });
        let reloads = unsafe { action.navigationType() } == WKNavigationType::Reload;
        if !is_main || !reloads && is_jump(links::page(webview), request) {
            return;
        }
        let load = self.ivars().loads.get().wrapping_add(1);
        self.ivars().loads.set(load);
        self.ivars().arriving.replace(Some(Arriving {
            request: request.retain(),
            navigation: None,
        }));
        blocking::watch_load(self.ivars().id, load);
    }

    fn name_load(&self, navigation: Option<&WKNavigation>) {
        if let Some(arriving) = &mut *self.ivars().arriving.borrow_mut() {
            arriving.navigation = navigation.map(Message::retain);
        }
    }

    fn arrived(&self, webview: &WKWebView) {
        self.ivars().arriving.take();
        self.ivars().stepping.take();
        self.ivars().is_gone.set(false);
        let list = unsafe { webview.backForwardList() };
        let others = unsafe { [list.backList(), list.forwardList()] };
        let mut skipped = self.ivars().skipped.borrow_mut();
        skipped.retain(|place| others.iter().any(|places| places.containsObject(place)));
    }

    /// The web engine is about to send a form once more, whoever asked for the page.
    fn ask_to_send(
        &self,
        webview: &WKWebView,
        action: &WKNavigationAction,
        answer: Once<WKNavigationActionPolicy>,
    ) {
        let (this, webview, action) = (self.retain(), webview.retain(), action.retain());
        dialogs::send_again(self.ivars().id, move |send| {
            answer.or(WKNavigationActionPolicy::Cancel, || {
                this.decide_to_send(&webview, &action, send, &answer);
            });
        });
    }

    fn decide_to_send(
        &self,
        webview: &WKWebView,
        action: &WKNavigationAction,
        send: bool,
        answer: &Once<WKNavigationActionPolicy>,
    ) {
        let request = unsafe { action.request() };
        if send {
            self.note_asked(action, &request);
            self.expect(webview, action, &request);
            return answer.give(WKNavigationActionPolicy::Allow);
        }
        answer.give(WKNavigationActionPolicy::Cancel);
        let place = self.ivars().stepping.take();
        self.ivars().skipped.borrow_mut().extend(place);
        row::changed(self.ivars().id);
        if self.ivars().is_gone.get()
            && let Some(url) = request.URL()
        {
            let place = unsafe { webview.backForwardList().currentItem() };
            let place = place.filter(|place| *unsafe { place.URL() } == *url);
            self.stand_in(webview, &url, place);
        }
    }

    /// Whether a form is on its way.
    fn is_sending(&self) -> bool {
        let arriving = self.ivars().arriving.borrow();
        arriving
            .as_ref()
            .is_some_and(|arriving| !gets(&arriving.request))
    }

    /// Loads the page that didn't arrive once more, or the one on screen. A form on its way is
    /// given up instead, and the page it was on stays.
    fn load_again(&self, webview: &WKWebView) {
        let arriving = self.ivars().arriving.borrow().clone();
        match arriving {
            Some(arriving) if gets(&arriving.request) => unsafe {
                webview.loadRequest(&arriving.request);
            },
            Some(_) => {
                unsafe { webview.stopLoading() };
                if links::page(webview).is_none() {
                    self.show_stopped(webview);
                }
                self.ivars().arriving.take();
            }
            None => unsafe { drop(webview.reload()) },
        }
    }

    fn show_stopped(&self, webview: &WKWebView) {
        if let Some(url) = self.address(webview) {
            self.stand_in(webview, &url, self.place(webview));
        }
    }

    fn stand_in(&self, webview: &WKWebView, url: &NSURL, skipped: Option<Place>) {
        self.ivars().skipped.borrow_mut().extend(skipped);
        failure::show_instead(webview, url, failure::stopped_page);
    }

    /// The place of the page on screen, unless another one was on its way.
    fn place(&self, webview: &WKWebView) -> Option<Place> {
        let is_other = self.ivars().arriving.borrow().is_some() && !self.is_sending();
        let list = unsafe { webview.backForwardList() };
        unsafe { list.currentItem() }.filter(|_| !is_other)
    }

    /// The page crashed again. Loads it without the rules if they are to blame.
    fn examine(&self, webview: &WKWebView) {
        let Some(url) = self.address(webview) else {
            return;
        };
        let (id, load) = (self.ivars().id, self.ivars().loads.get());
        let (page, place) = (url.clone(), self.place(webview));
        blocking::examine(blocking::lists(), &url, move |verdict| {
            site::read_site(id, |site| site.attached.judged(load, &page, place, verdict));
        });
    }

    /// Of the page that failed. A form's own address is the last choice, as it can do nothing
    /// without what was sent.
    fn address(&self, webview: &WKWebView) -> Option<Retained<NSURL>> {
        let arriving = self.ivars().arriving.borrow();
        let arriving = arriving.as_ref().map(|arriving| &arriving.request);
        let page = || links::page(webview).as_ref().and_then(links::native);
        arriving
            .filter(|request| gets(request))
            .and_then(|request| request.URL())
            .or_else(page)
            .or_else(|| arriving?.URL())
    }

    fn allows(&self, webview: &WKWebView, action: &WKNavigationAction, url: &Url) -> bool {
        match classify(url) {
            LinkAction::Web | LinkAction::Blank => true,
            LinkAction::External(url) => {
                links::ask(self.ivars().id, webview, action, url.scheme());
                false
            }
            LinkAction::Refuse => {
                let inside = unsafe { action.targetFrame() }
                    .is_some_and(|frame| !unsafe { frame.isMainFrame() });
                inside && url.scheme() == "data"
            }
        }
    }

    /// The frame is the one that asked for the file, wherever the file comes from. One that isn't
    /// known counts as another site's.
    fn allow_download(
        &self,
        webview: &WKWebView,
        frame: Option<&WKFrameInfo>,
        url: &Url,
        decide: impl FnOnce(bool) + 'static,
    ) {
        if !can_download(url) {
            return decide(false);
        }
        let is_own = frame.is_some_and(|frame| self.is_own(webview, frame));
        let host = match frame {
            Some(_) => links::frame_host(frame),
            None => url.host_str().map(readable_host),
        };
        let id = self.ivars().id;
        permission::ask(id, is_own, host, move |yes| {
            decide(yes);
            if !yes {
                later(0.0, move || closing::close_if_empty(id));
            }
        });
    }

    fn follow(&self, download: &WKDownload) {
        downloads::follow(download);
        let id = self.ivars().id;
        later(0.0, move || closing::close_if_empty(id));
    }
}

fn yes_or_no(handler: &DynBlock<dyn Fn(Bool)>) -> Once<bool> {
    let handler = handler.copy();
    Once::new(move |yes| handler.call((Bool::new(yes),)))
}

fn responds(object: &AnyObject, selector: Sel) -> bool {
    // SAFETY: every delegate is an NSObject, which has this method.
    unsafe { msg_send![object, respondsToSelector: selector] }
}

fn is_jump(page: Option<Url>, request: &NSURLRequest) -> bool {
    let url = request.URL().and_then(|url| links::parse(&url));
    let (Some(mut page), Some(mut url)) = (page, url) else {
        return false;
    };
    let has_place = url.fragment().is_some();
    page.set_fragment(None);
    url.set_fragment(None);
    has_place && page == url && gets(request)
}

fn gets(request: &NSURLRequest) -> bool {
    let method = request.HTTPMethod();
    method.is_none_or(|method| text(&method) == "GET")
}

fn is_attachment(response: &NSHTTPURLResponse) -> bool {
    let header = response.valueForHTTPHeaderField(&NSString::from_str("Content-Disposition"));
    header.is_some_and(|header| {
        let header = text(&header);
        let kind = header.split(';').next().unwrap_or_default();
        kind.trim().eq_ignore_ascii_case("attachment")
    })
}

#[derive(Clone, Copy, PartialEq)]
pub enum Step {
    Back,
    Forward,
}

/// A webview with its delegate. Drop it before closing the webview.
pub struct Attached {
    pub webview: Retained<WKWebView>,
    delegate: Retained<SiteDelegate>,
}

impl Attached {
    pub fn new(webview: Retained<WKWebView>, id: u32, empty: bool, mtm: MainThreadMarker) -> Self {
        // SAFETY: both give an object or none.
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
            arriving: RefCell::default(),
            loads: Cell::new(0),
            is_gone: Cell::new(false),
            skipped: RefCell::default(),
            stepping: RefCell::default(),
            asked: RefCell::default(),
        });
        // SAFETY: the plain init of NSObject.
        let delegate: Retained<SiteDelegate> = unsafe { msg_send![super(delegate), init] };
        // SAFETY: the web view doesn't keep its delegates or observers alive. `Attached` holds the
        // delegate for as long as it is one, and takes it off as an observer when dropped.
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

    /// What was asked for, if this load of it hasn't arrived yet.
    pub fn arriving(&self, load: u32) -> Option<Retained<NSURLRequest>> {
        let ivars = self.delegate.ivars();
        let arriving = ivars.arriving.borrow();
        let request = arriving.as_ref().map(|arriving| arriving.request.clone());
        request.filter(|_| ivars.loads.get() == load)
    }

    /// The page on screen didn't let go, so the load that asked it never starts.
    pub fn stay(&self) {
        let mut arriving = self.delegate.ivars().arriving.borrow_mut();
        arriving.take_if(|arriving| arriving.navigation.is_none());
        self.delegate.ivars().stepping.take();
    }

    pub fn is_sending(&self) -> bool {
        self.delegate.is_sending()
    }

    /// Goes on after a crash, unless something else was loaded meanwhile. The web view has forgotten
    /// its page by now.
    fn judged(&self, load: u32, page: &NSURL, place: Option<Place>, verdict: Verdict) {
        if self.delegate.ivars().loads.get() != load {
            return;
        }
        if verdict == Verdict::Passed {
            self.delegate.stand_in(&self.webview, page, place);
        } else {
            let request = NSURLRequest::requestWithURL(page);
            unsafe { self.webview.loadRequest(&request) };
        }
    }

    /// Whether there is a page to go back to, or forward.
    pub fn can_step(&self, step: Step) -> bool {
        self.skipping(step).map_or_else(
            || match step {
                Step::Back => unsafe { self.webview.canGoBack() },
                Step::Forward => unsafe { self.webview.canGoForward() },
            },
            |place| place.is_some(),
        )
    }

    pub fn step(&self, step: Step) {
        self.start_over();
        let skipping = self.skipping(step);
        let list = unsafe { self.webview.backForwardList() };
        let next = skipping.clone().unwrap_or_else(|| match step {
            Step::Back => unsafe { list.backItem() },
            Step::Forward => unsafe { list.forwardItem() },
        });
        self.delegate.ivars().stepping.replace(next);
        match (skipping, step) {
            (Some(place), _) => {
                if let Some(place) = place {
                    unsafe { self.webview.goToBackForwardListItem(&place) };
                }
            }
            (None, Step::Back) => unsafe { drop(self.webview.goBack()) },
            (None, Step::Forward) => unsafe { drop(self.webview.goForward()) },
        }
    }

    /// Where a step leads that has to skip a place, if there is anywhere.
    fn skipping(&self, step: Step) -> Option<Option<Place>> {
        let list = unsafe { self.webview.backForwardList() };
        let skipped = self.delegate.ivars().skipped.borrow();
        let mut places = match step {
            Step::Back => unsafe { list.backList() }.to_vec(),
            Step::Forward => unsafe { list.forwardList() }.to_vec(),
        };
        if step == Step::Back {
            places.reverse();
        }
        let skips = places.first().is_some_and(|place| skipped.contains(place));
        skips.then(|| places.into_iter().find(|place| !skipped.contains(place)))
    }

    pub fn reload(&self) {
        self.start_over();
        self.delegate.ivars().stepping.take();
        unsafe { self.webview.reload() };
    }

    pub fn load_again(&self) {
        self.delegate.load_again(&self.webview);
    }

    /// The next crash counts as the first one.
    pub fn forgive(&self) {
        self.delegate.ivars().crashed_at.set(None);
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
            // SAFETY: `new` added it once for each of these.
            unsafe {
                self.webview
                    .removeObserver_forKeyPath(&self.delegate, &NSString::from_str(key));
            }
        }
    }
}
