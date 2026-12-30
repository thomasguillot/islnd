//! Passes the notifications of pages to macOS, and clicks on them back to the pages.

use std::{cell::RefCell, collections::HashMap, ptr::NonNull, rc::Rc, time::Instant};

use block2::RcBlock;
use objc2::{MainThreadMarker, Message as _, msg_send, rc::Retained, runtime::AnyObject};
use objc2_app_kit::{NSApplication, NSApplicationDidBecomeActiveNotification};
use objc2_foundation::{NSNotification, NSNotificationCenter, NSString, NSURL};
use objc2_web_kit::{WKFrameInfo, WKScriptMessage};
use tauri::AppHandle;

use crate::{
    address::readable_host,
    center::{Center, MacCenter, Then},
    input,
    later::later,
    links,
    notifications::{self, Mac, Message, Origin, Pace, Recent, Shown},
    pages::{self, Reply},
    questions::{self, Question},
    session, site,
    text::text,
    window,
};

// SAFETY, for the calls to the web engine without a note of their own: its views, frames and
// actions never leave the main thread, as their types make sure, and every argument is alive and of
// the kind the method takes.

const FRAME_LIMIT: usize = 50;
// macOS is suspected of refusing without a prompt when it is asked right after the launch.
const SHOWN_FOR: f64 = 1.0;
const SETTINGS: &str = "x-apple.systempreferences:com.apple.Notifications-Settings.extension?id=";

/// A page or frame that hears once its permission isn't this one any more.
struct Waiting {
    site: u32,
    is_main: bool,
    permission: String,
    reply: Reply,
}

struct Notifier {
    app: AppHandle,
    center: Rc<dyn Center>,
    on: bool,
    mac: Mac,
    will_ask: bool,
    /// Once each time the setting is turned on, even if macOS gives no clear answer.
    has_asked: bool,
    recent: Recent<Retained<WKFrameInfo>>,
    paces: HashMap<u32, Pace>,
    waiting: Vec<Waiting>,
}

thread_local! {
    static NOTIFIER: RefCell<Option<Notifier>> = const { RefCell::new(None) };
}

fn with<T>(act: impl FnOnce(&mut Notifier) -> T) -> Option<T> {
    NOTIFIER.with_borrow_mut(|notifier| notifier.as_mut().map(act))
}

/// Call it before the first page is made and before the app has finished launching.
pub fn start(app: &AppHandle, on: bool, was_refused: bool) {
    let center = center(app);
    // The pages these came from are gone.
    center.remove_all();
    NOTIFIER.set(Some(Notifier {
        app: app.clone(),
        center,
        on,
        mac: if was_refused {
            Mac::Refused
        } else {
            Mac::NotAsked
        },
        will_ask: false,
        has_asked: false,
        recent: Recent::default(),
        paces: HashMap::new(),
        waiting: Vec::new(),
    }));
    if !on {
        session::keep(|state| state.told_refused = false);
    }
    look();
    let active = RcBlock::new(|_: NonNull<NSNotification>| look());
    // Followed until the app quits, so nothing has to be removed.
    // SAFETY: the name is the framework's own, and with no queue the block runs where the
    // notification is posted, which for this one is the main thread.
    unsafe {
        NSNotificationCenter::defaultCenter().addObserverForName_object_queue_usingBlock(
            Some(NSApplicationDidBecomeActiveNotification),
            None,
            None,
            &active,
        );
    }
}

fn center(app: &AppHandle) -> Rc<dyn Center> {
    #[cfg(debug_assertions)]
    if crate::check::on() {
        return Rc::new(crate::check::StandIn);
    }
    let app = app.clone();
    Rc::new(MacCenter::new(move |key| {
        site::on_main(&app, move || clicked(&key));
    }))
}

/// Before the app quits.
pub fn finish() {
    if let Some(center) = with(|notifier| notifier.center.clone()) {
        center.remove_all();
    }
}

pub fn is_on() -> bool {
    with(|notifier| notifier.on) == Some(true)
}

/// What pages are told.
pub fn permission() -> &'static str {
    with(|notifier| notifications::permission(notifier.on, notifier.mac)).unwrap_or("denied")
}

/// Follows the person's setting.
pub fn switch(on: bool) {
    if is_on() == on {
        return;
    }
    with(|notifier| {
        notifier.on = on;
        notifier.has_asked = false;
    });
    tell_pages();
    if on {
        look();
    } else {
        session::keep(|state| state.told_refused = false);
    }
}

/// Reads what macOS says now.
fn look() {
    ask_center(|center, then| center.status(then));
}

fn ask_center(ask: impl FnOnce(&dyn Center, Then)) {
    if let Some((app, center)) = with(|notifier| (notifier.app.clone(), notifier.center.clone())) {
        ask(
            &*center,
            Box::new(move |mac| site::on_main(&app, move || learned(mac))),
        );
    }
}

fn learned(mac: Mac) {
    let before = permission();
    with(|notifier| notifier.mac = mac);
    session::keep(|state| {
        state.mac_refuses = mac == Mac::Refused;
        state.told_refused &= mac != Mac::Allowed;
    });
    if permission() != before {
        tell_pages();
    }
    follow_up();
}

fn tell_pages() {
    if let Some(mtm) = MainThreadMarker::new() {
        pages::renew_script(mtm);
    }
    let now = permission();
    for page in take_waiting(|page| page.permission != now) {
        page.reply.permission(now);
    }
}

// One that is dropped gets an error from the web engine, so nothing may be borrowed by then.
fn take_waiting(wanted: impl Fn(&Waiting) -> bool) -> Vec<Waiting> {
    with(|notifier| {
        let taken = notifier.waiting.extract_if(.., |page| wanted(page));
        taken.collect()
    })
    .unwrap_or_default()
}

/// Asks macOS, or tells the person that it refuses, once the window is there to see it.
pub fn follow_up() {
    let on = with(|notifier| notifier.on.then_some(notifier.mac));
    match on.flatten().filter(|_| is_in_front()) {
        Some(Mac::NotAsked) => ask_soon(),
        Some(Mac::Refused) => say_refused(),
        _ => {}
    }
}

fn is_in_front() -> bool {
    let visible = window::native().is_some_and(|window| window.isVisible());
    let active =
        MainThreadMarker::new().is_some_and(|mtm| NSApplication::sharedApplication(mtm).isActive());
    active && visible
}

fn ask_soon() {
    let is_new =
        with(|notifier| !notifier.has_asked && !std::mem::replace(&mut notifier.will_ask, true));
    if is_new != Some(true) {
        return;
    }
    later(SHOWN_FOR, || {
        let in_front = is_in_front();
        let asks = with(|notifier| {
            notifier.will_ask = false;
            let asks = in_front && notifier.on && notifier.mac == Mac::NotAsked;
            notifier.has_asked |= asks;
            asks
        });
        if asks == Some(true) {
            ask_center(|center, then| center.ask(then));
        }
    });
}

fn say_refused() {
    let Some(site) = site::active_id().filter(|_| !session::was_told_refused()) else {
        return;
    };
    session::keep(|state| state.told_refused = true);
    let question = Question {
        title: format!("macOS is blocking notifications from {}", site::app_name()),
        text: "Allow them in System Settings, under Notifications.".to_owned(),
        buttons: ["Not Now", "Open System Settings"],
        careful: true,
        ..Question::default()
    };
    questions::ask(site, question, |answer| {
        if answer.button == Some(1) {
            open_settings();
        }
    });
}

fn open_settings() {
    let id = with(|notifier| notifier.app.config().identifier.clone()).unwrap_or_default();
    if let Some(url) = NSURL::URLWithString(&NSString::from_str(&format!("{SETTINGS}{id}"))) {
        links::open(&url);
    }
}

/// Answers a message from a page. Who sent it comes from the web engine, never from the message.
pub fn received(message: &WKScriptMessage, reply: Reply) {
    // Nothing for undefined or a symbol, which the binding doesn't expect.
    // SAFETY: it gives an object or none.
    let body: Option<Retained<AnyObject>> = unsafe { msg_send![message, body] };
    let body = body.and_then(|body| body.downcast::<NSString>().ok());
    let said = body.and_then(|body| Message::read(&body));
    let view = unsafe { message.webView() };
    let site = view.as_ref().and_then(|view| site::id_of(view));
    let (Some(view), Some(site), Some(said)) = (view, site, said) else {
        return reply.done(false);
    };
    let frame = unsafe { message.frameInfo() };
    let is_main = unsafe { frame.isMainFrame() };
    let is_news = !matches!(said, Message::Close { .. } | Message::Wait { .. });
    if is_main && is_news && site::read_site(site, |site| site.is_from_before) == Some(false) {
        session::keep(|state| state.detected.notifications = true);
    }
    let origin = origin(&frame);
    let is_own = is_main || links::page(&view).is_some_and(|page| origin.is_of(&page));
    let may_notify = is_own && origin.may_notify();
    let permission = if may_notify { permission() } else { "denied" };
    let allowed = permission == "granted";
    match said {
        Message::Wait { permission: known } if may_notify => {
            if known == permission {
                wait(site, is_main, known, reply);
            } else {
                reply.permission(permission);
            }
        }
        Message::Wait { .. } => reply.done(false),
        Message::Ask {} => reply.permission(permission),
        Message::Seen {} => reply.done(allowed),
        Message::Show {
            page,
            id,
            title,
            body,
            tag,
        } => {
            reply.done(allowed && show(site, origin, &frame, (page, id), (&title, &body, &tag)));
        }
        Message::Close { page, id } => reply.done(allowed && close(site, &origin, page, id)),
    }
}

/// Keeps one answer open for the page itself, and some for its frames.
fn wait(site: u32, is_main: bool, permission: String, reply: Reply) {
    let of_same_kind = |page: &Waiting| page.site == site && page.is_main == is_main;
    let limit = if is_main { 1 } else { FRAME_LIMIT };
    let dropped = with(|notifier| {
        let waiting = &mut notifier.waiting;
        let is_full = waiting.iter().filter(|page| of_same_kind(page)).count() >= limit;
        let first = waiting.iter().position(of_same_kind).filter(|_| is_full);
        let dropped = first.map(|first| waiting.remove(first));
        waiting.push(Waiting {
            site,
            is_main,
            permission,
            reply,
        });
        dropped
    });
    drop(dropped);
}

pub fn origin(frame: &WKFrameInfo) -> Origin {
    let origin = unsafe { frame.securityOrigin() };
    unsafe {
        Origin {
            protocol: text(&origin.protocol()),
            host: text(&origin.host()),
            port: origin.port(),
        }
    }
}

fn show(
    site: u32,
    origin: Origin,
    frame: &WKFrameInfo,
    (page, id): (u32, u32),
    (title, body, tag): (&str, &str, &str),
) -> bool {
    let Some(home) = site::read(|sites| Some(sites.home.clone())) else {
        return false;
    };
    let host = origin.subtitle(&home);
    let asker = readable_host(&origin.host);
    let added = with(|notifier| {
        let pace = notifier.paces.entry(site).or_default();
        if !pace.allows(Instant::now()) {
            return None;
        }
        let key = notifier.recent.key(&origin, tag);
        notifier.recent.add(Shown {
            key: key.clone(),
            site,
            origin,
            frame: frame.retain(),
            page,
            id,
            is_left: false,
        });
        Some((notifier.center.clone(), key))
    });
    let Some((center, key)) = added.flatten() else {
        return false;
    };
    let title = if title.is_empty() { &asker } else { title };
    center.show(&key, title, host.as_deref(), body);
    true
}

fn close(site: u32, origin: &Origin, page: u32, id: u32) -> bool {
    let closed = with(|notifier| {
        let key = notifier.recent.close(site, origin, page, id)?;
        Some((notifier.center.clone(), key))
    });
    let Some((center, key)) = closed.flatten() else {
        return false;
    };
    center.remove(&key);
    true
}

/// The person clicked a notification.
pub fn clicked(key: &str) {
    let shown = with(|notifier| notifier.recent.find(key).cloned()).flatten();
    let view = shown.as_ref().and_then(|shown| site::view(shown.site));
    let (Some(shown), Some(view)) = (shown, view) else {
        MainThreadMarker::new()
            .into_iter()
            .for_each(window::activate);
        return window::show();
    };
    window::bring_forward(shown.site);
    if !shown.is_left {
        input::lend_window(shown.site, shown.frame.clone());
        pages::tell_click(&view, &shown.frame, shown.page, shown.id);
    }
}

/// A tab shows another page now. One that comes back from the history asks again.
pub fn left(site: u32) {
    site::change_site(site, |site| site.is_from_before = false);
    with(|notifier| notifier.recent.leave(site));
    take_waiting(|page| page.site == site);
}

pub fn forget(site: u32) {
    with(|notifier| {
        notifier.recent.forget(site);
        notifier.paces.remove(&site);
    });
    take_waiting(|page| page.site == site);
}
