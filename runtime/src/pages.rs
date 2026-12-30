//! What every page starts with: our script, and the one way it can reach us.

use std::cell::RefCell;

use block2::{DynBlock, RcBlock};
use objc2::{
    MainThreadMarker, MainThreadOnly, define_class, msg_send,
    rc::Retained,
    runtime::{AnyObject, NSObject, NSObjectProtocol, ProtocolObject},
    sel,
};
use objc2_foundation::{NSNumber, NSString, ns_string};
use objc2_web_kit::{
    WKContentWorld, WKFrameInfo, WKInactiveSchedulingPolicy, WKScriptMessage,
    WKScriptMessageHandlerWithReply, WKUserContentController, WKUserScript,
    WKUserScriptInjectionTime, WKWebView, WKWebViewConfiguration,
};

use crate::{blocking, border::guarded, cookies, isolation, links, notifier, site};

// SAFETY, for the calls to the web engine without a note of their own: its views, frames and
// actions never leave the main thread, as their types make sure, and every argument is alive and of
// the kind the method takes.

const SCRIPT: &str = include_str!("notifications.js");
const PERMISSION: &str = "__PERMISSION__";

/// The way back to a page that sent a message. Using it takes it, as it works only once.
pub struct Reply(RcBlock<dyn Fn(*mut AnyObject, *mut NSString)>);

impl Reply {
    pub fn done(self, done: bool) {
        self.answer(&NSNumber::new_bool(done));
    }

    pub fn permission(self, permission: &str) {
        self.answer(&NSString::from_str(permission));
    }

    fn answer(self, answer: &AnyObject) {
        let answer = std::ptr::from_ref(answer).cast_mut();
        self.0.call((answer, std::ptr::null_mut()));
    }
}

define_class!(
    // SAFETY: NSObject has no rules for its subclasses.
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "IslndNotificationHandler"]
    struct Handler;

    unsafe impl NSObjectProtocol for Handler {}

    unsafe impl WKScriptMessageHandlerWithReply for Handler {
        #[unsafe(method(userContentController:didReceiveScriptMessage:replyHandler:))]
        fn received(
            &self,
            _controller: &WKUserContentController,
            message: &WKScriptMessage,
            reply: &DynBlock<dyn Fn(*mut AnyObject, *mut NSString)>,
        ) {
            // Without an answer, the web engine gives the page an error by itself.
            let reply = Reply(reply.copy());
            guarded((), || notifier::received(message, reply));
        }
    }
);

thread_local! {
    static HANDLER: RefCell<Option<Retained<Handler>>> = const { RefCell::new(None) };
}

/// For a web view that no page asked for. The others get the one of the page that opened them,
/// with all of this in it.
pub fn configuration(mtm: MainThreadMarker) -> Retained<WKWebViewConfiguration> {
    let configuration = unsafe { WKWebViewConfiguration::new(mtm) };
    let controller = unsafe { configuration.userContentController() };
    let handler = HANDLER.with_borrow_mut(|handler| {
        // SAFETY: the plain init of NSObject.
        let new = || unsafe { msg_send![super(Handler::alloc(mtm).set_ivars(())), init] };
        handler.get_or_insert_with(new).clone()
    });
    unsafe {
        controller.addScriptMessageHandlerWithReply_contentWorld_name(
            ProtocolObject::from_ref(&*handler),
            &WKContentWorld::pageWorld(mtm),
            ns_string!("islndNotifications"),
        );
        controller.addUserScript(&script(mtm));
        for script in cookies::scripts(mtm) {
            controller.addUserScript(&script);
        }
    }
    isolation::close_schemes(&configuration, mtm);
    for list in blocking::lists() {
        unsafe { controller.addContentRuleList(&list) };
    }
    if works_in_background() {
        keep_awake(&configuration);
    }
    configuration
}

fn works_in_background() -> bool {
    notifier::is_on() || site::read(|sites| Some(sites.unread_on)) == Some(true)
}

// The web engine only looks at this when it makes the web view.
fn keep_awake(configuration: &WKWebViewConfiguration) {
    let preferences = unsafe { configuration.preferences() };
    let selector = sel!(setInactiveSchedulingPolicy:);
    let can: bool = unsafe { msg_send![&preferences, respondsToSelector: selector] };
    if can {
        unsafe { preferences.setInactiveSchedulingPolicy(WKInactiveSchedulingPolicy::None) };
    }
}

fn script(mtm: MainThreadMarker) -> Retained<WKUserScript> {
    let source = SCRIPT.replace(PERMISSION, notifier::permission());
    unsafe {
        WKUserScript::initWithSource_injectionTime_forMainFrameOnly(
            WKUserScript::alloc(mtm),
            &NSString::from_str(&source),
            WKUserScriptInjectionTime::AtDocumentStart,
            false,
        )
    }
}

fn is_ours(script: &WKUserScript) -> bool {
    let start = SCRIPT.split(PERMISSION).next().unwrap_or_default();
    starts_with(script, start)
}

pub fn starts_with(script: &WKUserScript, start: &str) -> bool {
    unsafe { script.source() }.hasPrefix(&NSString::from_str(start))
}

/// Those of all open sites, each once.
pub fn controllers() -> Vec<Retained<WKUserContentController>> {
    let mut all = Vec::new();
    for (_, view) in site::views() {
        let controller = unsafe { view.configuration().userContentController() };
        if !all.contains(&controller) {
            all.push(controller);
        }
    }
    all
}

/// Has pages that load from now on start with the permission there is now.
pub fn renew_script(mtm: MainThreadMarker) {
    let ours = script(mtm);
    change_scripts(|scripts| {
        for script in scripts.iter_mut().filter(|script| is_ours(script)) {
            *script = ours.clone();
        }
    });
}

/// Changes what the pages of all open sites start with, from their next load on.
pub fn change_scripts(change: impl Fn(&mut Vec<Retained<WKUserScript>>)) {
    for controller in controllers() {
        // The array itself can turn empty with the controller.
        let mut scripts = unsafe { controller.userScripts() }.to_vec();
        change(&mut scripts);
        unsafe { controller.removeAllUserScripts() };
        for script in &scripts {
            unsafe { controller.addUserScript(script) };
        }
    }
}

/// Tells a frame that its notification was clicked. This counts as a click in the page too.
pub fn tell_click(webview: &WKWebView, frame: &WKFrameInfo, page: u32, id: u32) {
    let script = format!(
        "dispatchEvent(new CustomEvent(\"islnd-notifications\",{{detail:{{page:{page},id:{id}}}}}))"
    );
    links::run_in_frame(webview, Some(frame), &script);
}
