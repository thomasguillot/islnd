//! What every page starts with: our script, and the one way it can reach us.

use std::cell::RefCell;

use block2::DynBlock;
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

use crate::{
    border::guarded,
    isolation, links,
    notifier::{self, Reply},
    site,
};

const SCRIPT: &str = include_str!("notifications.js");
const PERMISSION: &str = "__PERMISSION__";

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
            let answer: Retained<AnyObject> =
                match guarded(Reply::Done(false), || notifier::received(message)) {
                    Reply::Permission(permission) => NSString::from_str(permission).into(),
                    Reply::Done(done) => NSNumber::new_bool(done).into(),
                };
            reply.call((Retained::as_ptr(&answer).cast_mut(), std::ptr::null_mut()));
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
    }
    isolation::close_schemes(&configuration, mtm);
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
    unsafe { script.source() }.to_string().starts_with(start)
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
    for controller in controllers() {
        // The array itself can turn empty with the controller.
        let scripts = unsafe { controller.userScripts() }.to_vec();
        unsafe { controller.removeAllUserScripts() };
        for script in &scripts {
            let script = if is_ours(script) { &ours } else { script };
            unsafe { controller.addUserScript(script) };
        }
    }
}

/// Tells an open page the permission there is now. By the same rule as when it loaded, some may
/// never notify.
pub fn tell_permission(webview: &WKWebView, frame: Option<&WKFrameInfo>) {
    let permission = notifier::permission();
    let detail = format!(
        "{{permission:self.origin===\"null\"||!isSecureContext?\"denied\":\"{permission}\"}}"
    );
    send(webview, frame, &detail);
}

pub fn tell_click(webview: &WKWebView, frame: Option<&WKFrameInfo>, page: u32, id: u32) {
    send(webview, frame, &format!("{{page:{page},id:{id}}}"));
}

fn send(webview: &WKWebView, frame: Option<&WKFrameInfo>, detail: &str) {
    let event = format!("new CustomEvent(\"islnd-notifications\",{{detail:{detail}}})");
    links::run_in_frame(webview, frame, &format!("dispatchEvent({event})"));
}
