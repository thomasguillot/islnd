//! Says whose page fills the screen, as such a page could draw a false top row.

use std::cell::RefCell;

use islnd_core::log;
use objc2::{MainThreadMarker, MainThreadOnly, Message, rc::Retained};
use objc2_app_kit::{
    NSBackingStoreType, NSBox, NSBoxType, NSColor, NSFont, NSPanel, NSStandardKeyBindingResponding,
    NSTextField, NSTitlePosition, NSWindow, NSWindowAnimationBehavior, NSWindowOrderingMode,
    NSWindowStyleMask,
};
use objc2_foundation::{NSPoint, NSRect, NSSize, NSString};
use objc2_web_kit::{WKFullscreenState, WKWebView};

use crate::{address, later::later, leaving::HANGS_AFTER, links, private, site, window};

// SAFETY, for the calls to the web engine without a note of their own: its views, frames and
// actions never leave the main thread, as their types make sure, and every argument is alive and of
// the kind the method takes.

const SHOWN_FOR: f64 = 3.0;
const BACK_BY: f64 = 0.5;
const FROM_TOP: f64 = 64.0;
/// How close to the top edge the pointer has to come.
const EDGE: f64 = 4.0;
const PADDING: (f64, f64) = (24.0, 14.0);
/// How much of the screen's width the notice may take.
const WIDEST: f64 = 0.8;

struct Filled {
    site: u32,
    host: Option<String>,
    notice: Option<Retained<NSPanel>>,
}

thread_local! {
    static FILLED: RefCell<Vec<Filled>> = const { RefCell::new(Vec::new()) };
}

/// Follows a page into full screen and out of it, and ends it when the page moves elsewhere.
pub fn check(id: u32) {
    let Some(view) = site::view(id) else {
        return forget(id);
    };
    let host = host(&view);
    let known = FILLED.with_borrow(|all| {
        let filled = all.iter().find(|filled| filled.site == id);
        filled.map(|filled| filled.host.clone())
    });
    match known {
        None if fills(&view) => enter(id, &view, host),
        Some(_) if unsafe { view.fullscreenState() } == WKFullscreenState::NotInFullscreen => {
            forget(id);
            later(BACK_BY, move || bring_back(&view));
        }
        Some(before) if before != host => leave(&view),
        _ => {}
    }
}

/// Escape always works, whatever the page does with it. Says whether it was for this.
pub fn escape(window: &NSWindow) -> bool {
    let here = filling_in(window);
    if let Some((_, view)) = &here {
        leave(view);
    }
    here.is_some()
}

fn filling_in(window: &NSWindow) -> Option<(u32, Retained<WKWebView>)> {
    let views = filling()
        .into_iter()
        .filter_map(|id| Some((id, site::view(id)?)));
    let mut here = views.filter(|(_, view)| view.window().is_some_and(|place| *place == *window));
    here.next()
}

/// Ends it for a tab that is no longer in front.
pub fn leave_behind(active: u32) {
    for id in filling() {
        if id != active && !site::is_popup(id) {
            site::view(id).as_deref().into_iter().for_each(leave);
        }
    }
}

fn filling() -> Vec<u32> {
    FILLED.with_borrow(|all| all.iter().map(|filled| filled.site).collect())
}

/// Asks the page to leave, as Escape does in the web engine. One that hangs is ended, as nothing
/// else gives the screen back, and it loads again.
fn leave(view: &WKWebView) {
    let Some(window) = view.window().filter(|_| fills(view)) else {
        return;
    };
    // SAFETY: called on the main thread, and the sender may be left out.
    unsafe { window.cancelOperation(None) };
    let view = view.retain();
    later(HANGS_AFTER.as_secs_f64(), move || {
        if fills(&view) {
            log("a page hangs and keeps the screen, so it is ended");
            private::end_process(&view);
        }
    });
}

// After a crash the web engine leaves the page without a window.
fn bring_back(view: &WKWebView) {
    if unsafe { view.superview() }.is_none()
        && let Some(content) = site::home_window(view).and_then(|window| window.contentView())
    {
        view.setFrame(content.bounds());
        content.addSubview(view);
    }
    window::arrange();
}

fn fills(view: &WKWebView) -> bool {
    let state = unsafe { view.fullscreenState() };
    state == WKFullscreenState::InFullscreen
}

fn enter(id: u32, view: &WKWebView, host: Option<String>) {
    FILLED.with_borrow_mut(|all| {
        all.push(Filled {
            site: id,
            host,
            notice: None,
        });
    });
    if let Some(window) = view.window() {
        window.setAcceptsMouseMovedEvents(true);
        announce(id, &window);
    }
}

/// Shows the notice again when the pointer reaches the top edge, where the top row would be.
pub fn pointed(window: &NSWindow, place: NSPoint) {
    if window.frame().size.height - place.y <= EDGE
        && let Some((id, _)) = filling_in(window)
    {
        announce(id, window);
    }
}

fn announce(id: u32, window: &NSWindow) {
    let host = FILLED.with_borrow(|all| {
        let mut waiting = all.iter().filter(|filled| filled.notice.is_none());
        let filled = waiting.find(|filled| filled.site == id)?;
        Some(filled.host.clone())
    });
    let Some(host) = host else { return };
    let shown = notice(window, host.as_deref().unwrap_or("This page"));
    FILLED.with_borrow_mut(|all| {
        if let Some(filled) = all.iter_mut().find(|filled| filled.site == id) {
            filled.notice = Some(shown.clone());
        }
    });
    later(SHOWN_FOR, move || {
        let notice = FILLED.with_borrow_mut(|all| {
            let filled = all.iter_mut().find(|filled| filled.site == id)?;
            filled.notice.take_if(|notice| *notice == shown)
        });
        notice.as_deref().into_iter().for_each(remove);
    });
}

pub fn forget(id: u32) {
    let gone: Vec<_> =
        FILLED.with_borrow_mut(|all| all.extract_if(.., |filled| filled.site == id).collect());
    for notice in gone.iter().filter_map(|filled| filled.notice.as_deref()) {
        remove(notice);
    }
}

fn remove(notice: &NSPanel) {
    if let Some(window) = notice.parentWindow() {
        window.removeChildWindow(notice);
    }
    notice.orderOut(None);
}

fn host(view: &WKWebView) -> Option<String> {
    if links::is_unknown(view) {
        return Some(address::UNKNOWN.to_owned());
    }
    let page = links::page(view)?;
    page.host_str().map(address::readable_host)
}

/// A window of its own above the page, which can neither cover nor change it.
fn notice(window: &NSWindow, host: &str) -> Retained<NSPanel> {
    let mtm = MainThreadMarker::from(window);
    let screen = window.frame();
    let label = NSTextField::labelWithString(&NSString::new(), mtm);
    label.setFont(Some(&NSFont::boldSystemFontOfSize(17.0)));
    label.setTextColor(Some(&NSColor::whiteColor()));
    let write = |host: &str| {
        let text = format!("{host} is now full screen. Press Escape to leave.");
        label.setStringValue(&NSString::from_str(&text));
        label.sizeToFit();
        label.frame().size
    };
    let text = write(&address::shortened(host, |host| {
        write(host).width <= screen.size.width * WIDEST
    }));
    let size = NSSize::new(text.width + 2.0 * PADDING.0, text.height + 2.0 * PADDING.1);
    let place = NSPoint::new(
        screen.origin.x + (screen.size.width - size.width) / 2.0,
        screen.origin.y + screen.size.height - FROM_TOP - size.height,
    );
    let panel = NSPanel::initWithContentRect_styleMask_backing_defer(
        NSPanel::alloc(mtm),
        NSRect::new(place, size),
        NSWindowStyleMask::Borderless | NSWindowStyleMask::NonactivatingPanel,
        NSBackingStoreType::Buffered,
        false,
    );
    let plate = NSBox::initWithFrame(NSBox::alloc(mtm), NSRect::new(NSPoint::ZERO, size));
    plate.setBoxType(NSBoxType::Custom);
    plate.setTitlePosition(NSTitlePosition::NoTitle);
    plate.setBorderWidth(0.0);
    plate.setCornerRadius(12.0);
    plate.setFillColor(&NSColor::colorWithWhite_alpha(0.1, 0.95));
    label.setFrameOrigin(NSPoint::new(PADDING.0, PADDING.1));
    // SAFETY: this leaves releasing it to `Retained`.
    unsafe { panel.setReleasedWhenClosed(false) };
    panel.setAnimationBehavior(NSWindowAnimationBehavior::None);
    panel.setOpaque(false);
    panel.setBackgroundColor(Some(&NSColor::clearColor()));
    panel.setIgnoresMouseEvents(true);
    if let Some(content) = panel.contentView() {
        content.addSubview(&plate);
        content.addSubview(&label);
    }
    // SAFETY: both windows are alive, and `remove` takes the panel off again.
    unsafe { window.addChildWindow_ordered(&panel, NSWindowOrderingMode::Above) };
    panel
}
