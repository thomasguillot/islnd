use std::{
    cell::Cell,
    ptr::NonNull,
    time::{Duration, Instant},
};

use block2::RcBlock;
use objc2::{MainThreadMarker, msg_send, rc::Retained, sel};
use objc2_app_kit::{NSEvent, NSEventMask, NSEventType, NSView, NSWindow};
use objc2_web_kit::WKWebView;

use crate::{links, site};

// As long as browsers let a page act on a click.
const FRESH: Duration = Duration::from_secs(5);

thread_local! {
    static LAST: Cell<Option<Instant>> = const { Cell::new(None) };
}

/// Whether the site got a click or key press just now. Each one counts once.
pub fn take() -> bool {
    LAST.take().is_some_and(|at| at.elapsed() < FRESH)
}

/// Watches input natively, because a page can fake its own events but not these.
pub fn watch() {
    let handler = RcBlock::new(|event: NonNull<NSEvent>| {
        if let Some(mtm) = MainThreadMarker::new() {
            seen(unsafe { event.as_ref() }, mtm);
        }
        event.as_ptr()
    });
    let mask = NSEventMask::LeftMouseDown | NSEventMask::RightMouseDown | NSEventMask::KeyDown;
    unsafe { NSEvent::addLocalMonitorForEventsMatchingMask_handler(mask, &handler) };
}

fn seen(event: &NSEvent, mtm: MainThreadMarker) {
    let (Some(window), Some(site)) = (event.window(mtm), site::active()) else {
        return;
    };
    links::cancel_with_escape(event, &window);
    let focused = window
        .firstResponder()
        .and_then(|responder| responder.downcast::<NSView>().ok())
        .is_some_and(|view| view.isDescendantOf(&site));
    if event.r#type() == NSEventType::KeyDown {
        if focused && !event.isARepeat() {
            LAST.set(Some(Instant::now()));
        }
    } else if clicked(&window, event).is_some_and(|view| view.isDescendantOf(&site)) {
        LAST.set(Some(Instant::now()));
    } else if focused {
        keep_focus(&window, &site);
    }
}

fn clicked(window: &NSWindow, event: &NSEvent) -> Option<Retained<NSView>> {
    window.contentView()?.hitTest(event.locationInWindow())
}

// A click on the top row must not take the keyboard away from the page.
fn keep_focus(window: &NSWindow, site: &WKWebView) {
    let _: () = unsafe {
        msg_send![
            window,
            performSelector: sel!(makeFirstResponder:),
            withObject: site,
            afterDelay: 0.0_f64
        ]
    };
}
