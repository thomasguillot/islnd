use std::{
    cell::RefCell,
    collections::HashMap,
    ptr::{NonNull, null_mut},
    time::{Duration, Instant},
};

use block2::RcBlock;
use objc2::{MainThreadMarker, msg_send, rc::Retained, sel};
use objc2_app_kit::{NSEvent, NSEventMask, NSEventModifierFlags, NSEventType, NSView, NSWindow};
use objc2_web_kit::WKWebView;

use crate::{field, fullscreen, questions, quit, site};

// As long as browsers let a page act on a click.
const FRESH: Duration = Duration::from_secs(5);
const ESCAPE: u16 = 53;
const RETURN: [u16; 2] = [36, 76];

/// What a click or key press lets a page do, each of them once.
#[derive(Clone, Copy)]
pub enum Use {
    Window,
    Question,
    Download,
}

/// Where a link goes on a middle or Command click, or with Command-Return.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Place {
    Behind,
    InFront,
}

struct Press {
    at: Instant,
    tab: Option<Place>,
    used: [bool; 3],
}

#[derive(Default)]
struct Presses(HashMap<u32, Press>);

impl Presses {
    fn press(&mut self, site: u32, at: Instant, tab: Option<Place>) {
        let used = [false; 3];
        self.0.insert(site, Press { at, tab, used });
    }

    fn lend_download(&mut self, site: u32, at: Instant) {
        let used = [true, true, false];
        self.0.insert(
            site,
            Press {
                at,
                tab: None,
                used,
            },
        );
    }

    fn lend_window(&mut self, site: u32, at: Instant) {
        let used = [false, true, true];
        self.0.insert(
            site,
            Press {
                at,
                tab: None,
                used,
            },
        );
    }

    fn take(&mut self, site: u32, what: Use, now: Instant) -> Option<bool> {
        let press = self.0.get_mut(&site)?;
        let fresh = now.duration_since(press.at) < FRESH;
        let used = std::mem::replace(&mut press.used[what as usize], true);
        (fresh && !used).then_some(press.tab == Some(Place::Behind))
    }

    fn wants_tab(&self, site: u32, now: Instant) -> bool {
        self.0.get(&site).is_some_and(|press| {
            press.tab.is_some()
                && !press.used[Use::Window as usize]
                && now.duration_since(press.at) < FRESH
        })
    }
}

thread_local! {
    static PRESSES: RefCell<Presses> = RefCell::default();
}

/// Uses up the last click or key press in this site for one purpose. Says whether it asked for
/// the background, as a middle click does, or nothing if there was none.
pub fn take(site: u32, what: Use) -> Option<bool> {
    PRESSES.with_borrow_mut(|presses| presses.take(site, what, Instant::now()))
}

/// Lets a window opened by a click start the download the click was for.
pub fn lend_download(site: u32) {
    PRESSES.with_borrow_mut(|presses| presses.lend_download(site, Instant::now()));
}

/// Lets a page open one window for a click on its notification.
pub fn lend_window(site: u32) {
    PRESSES.with_borrow_mut(|presses| presses.lend_window(site, Instant::now()));
}

/// Whether the last click asked for its link in a tab.
pub fn wants_tab(site: u32) -> bool {
    PRESSES.with_borrow(|presses| presses.wants_tab(site, Instant::now()))
}

pub fn last(site: u32) -> Option<Instant> {
    PRESSES.with_borrow(|presses| presses.0.get(&site).map(|press| press.at))
}

pub fn forget(site: u32) {
    PRESSES.with_borrow_mut(|presses| presses.0.remove(&site));
}

/// A shortcut that a menu took wasn't meant for the page.
pub fn forget_all() {
    PRESSES.with_borrow_mut(|presses| presses.0.clear());
}

/// Watches input natively, because a page can fake its own events but not these.
pub fn watch() {
    let handler = RcBlock::new(|event: NonNull<NSEvent>| {
        let handled =
            MainThreadMarker::new().is_some_and(|mtm| seen(unsafe { event.as_ref() }, mtm));
        if handled { null_mut() } else { event.as_ptr() }
    });
    let mask = NSEventMask::LeftMouseDown
        | NSEventMask::LeftMouseUp
        | NSEventMask::RightMouseDown
        | NSEventMask::OtherMouseDown
        | NSEventMask::KeyDown
        | NSEventMask::MouseMoved;
    unsafe { NSEvent::addLocalMonitorForEventsMatchingMask_handler(mask, &handler) };
}

fn seen(event: &NSEvent, mtm: MainThreadMarker) -> bool {
    let Some(window) = event.window(mtm) else {
        return false;
    };
    if event.r#type() == NSEventType::MouseMoved {
        fullscreen::pointed(&window, event.locationInWindow());
        return false;
    }
    let focused = window
        .firstResponder()
        .and_then(|responder| responder.downcast::<NSView>().ok())
        .and_then(|view| site::owner(&view));
    let flags = event.modifierFlags();
    let command = flags.contains(NSEventModifierFlags::Command);
    let place = if flags.contains(NSEventModifierFlags::Shift) {
        Place::InFront
    } else {
        Place::Behind
    };

    if event.r#type() == NSEventType::KeyDown {
        let code = event.keyCode();
        if code == ESCAPE {
            return questions::escape(&window)
                || quit::escape(&window)
                || fullscreen::escape(&window);
        }
        if let Some((site, _)) = focused
            && !event.isARepeat()
        {
            press(site, (command && RETURN.contains(&code)).then_some(place));
            field::pressed_elsewhere();
        }
        return false;
    }

    let Some(view) = clicked(&window, event) else {
        return false;
    };
    if window.attachedSheet().is_some() {
        return pass_to_top_row(&view, event);
    }
    if event.r#type() == NSEventType::LeftMouseUp {
        return false;
    }
    if let Some((site, _)) = site::owner(&view) {
        let middle = event.r#type() == NSEventType::OtherMouseDown;
        press(site, (command || middle).then_some(place));
        field::pressed_elsewhere();
    } else if let Some((_, webview)) = focused {
        keep_focus(&window, &webview);
    }
    false
}

fn press(site: u32, tab: Option<Place>) {
    PRESSES.with_borrow_mut(|presses| presses.press(site, Instant::now(), tab));
}

// A sheet blocks its whole window. A question from one page must not keep the other tabs away.
fn pass_to_top_row(view: &NSView, event: &NSEvent) -> bool {
    if !site::is_top_row(view) {
        return false;
    }
    match event.r#type() {
        NSEventType::LeftMouseDown => view.mouseDown(event),
        NSEventType::LeftMouseUp => view.mouseUp(event),
        _ => {}
    }
    true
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nothing_without_a_press() {
        let mut presses = Presses::default();
        assert_eq!(presses.take(1, Use::Window, Instant::now()), None);
    }

    #[test]
    fn one_press_opens_one_window() {
        let (mut presses, now) = (Presses::default(), Instant::now());
        presses.press(1, now, None);
        assert_eq!(presses.take(1, Use::Window, now), Some(false));
        assert_eq!(presses.take(1, Use::Window, now), None);
        presses.press(1, now, Some(Place::Behind));
        assert_eq!(presses.take(1, Use::Window, now), Some(true));
    }

    #[test]
    fn a_press_counts_only_where_it_happened() {
        let (mut presses, now) = (Presses::default(), Instant::now());
        presses.press(1, now, None);
        assert_eq!(presses.take(2, Use::Window, now), None);
        assert_eq!(presses.take(1, Use::Window, now), Some(false));
    }

    #[test]
    fn a_middle_click_wants_one_tab() {
        let (mut presses, now) = (Presses::default(), Instant::now());
        presses.press(1, now, None);
        assert!(!presses.wants_tab(1, now));
        presses.press(1, now, Some(Place::InFront));
        assert!(presses.wants_tab(1, now) && !presses.wants_tab(1, now + FRESH));
        assert_eq!(presses.take(1, Use::Window, now), Some(false));
        assert!(!presses.wants_tab(1, now));
    }

    #[test]
    fn a_press_goes_stale() {
        let (mut presses, now) = (Presses::default(), Instant::now());
        presses.press(1, now, None);
        assert_eq!(presses.take(1, Use::Window, now + FRESH), None);
    }

    #[test]
    fn each_purpose_is_counted_apart() {
        let (mut presses, now) = (Presses::default(), Instant::now());
        presses.press(1, now, None);
        assert!(presses.take(1, Use::Window, now).is_some());
        assert!(presses.take(1, Use::Download, now).is_some());
        assert!(presses.take(1, Use::Question, now).is_some());
        assert!(presses.take(1, Use::Download, now).is_none());
    }

    #[test]
    fn a_clicked_notification_opens_one_window_and_nothing_else() {
        let (mut presses, now) = (Presses::default(), Instant::now());
        presses.lend_window(1, now);
        assert!(presses.take(1, Use::Question, now).is_none());
        assert!(presses.take(1, Use::Download, now).is_none());
        assert_eq!(presses.take(1, Use::Window, now), Some(false));
        assert!(presses.take(1, Use::Window, now).is_none());
    }

    #[test]
    fn a_new_window_may_only_download() {
        let (mut presses, now) = (Presses::default(), Instant::now());
        presses.lend_download(2, now);
        assert!(presses.take(2, Use::Window, now).is_none());
        assert!(presses.take(2, Use::Question, now).is_none());
        assert!(presses.take(2, Use::Download, now).is_some());
        assert!(presses.take(2, Use::Download, now).is_none());
    }
}
