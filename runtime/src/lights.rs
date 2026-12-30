//! Places the close, minimize and zoom buttons. Tauri does this too, but only when a window is
//! made, and the top row can come and go.

use std::cell::Cell;

use objc2::rc::Retained;
use objc2_app_kit::{NSButton, NSView, NSWindow, NSWindowButton, NSWindowStyleMask};
use objc2_foundation::NSPoint;

use crate::geometry::TOOLBAR_HEIGHT;

const X: f64 = 20.0;

/// Where the first button is, how far the others are apart, and how high the bar is.
#[derive(Clone, Copy)]
struct Place {
    first: NSPoint,
    apart: f64,
    height: f64,
}

thread_local! {
    static USUAL: Cell<Option<Place>> = const { Cell::new(None) };
    static PLACING: Cell<bool> = const { Cell::new(false) };
}

type Buttons = [Retained<NSButton>; 3];

fn parts(window: &NSWindow) -> Option<(Buttons, Retained<NSView>)> {
    let button = |kind| window.standardWindowButton(kind);
    let close = button(NSWindowButton::CloseButton)?;
    let minimize = button(NSWindowButton::MiniaturizeButton)?;
    let zoom = button(NSWindowButton::ZoomButton)?;
    // SAFETY: called on the main thread, and the views above are retained.
    let bar = unsafe { close.superview()?.superview() }?;
    Some(([close, minimize, zoom], bar))
}

/// The views that change when AppKit moves the buttons back.
pub fn moved_with(window: &NSWindow) -> Vec<Retained<NSView>> {
    let Some((buttons, bar)) = parts(window) else {
        return Vec::new();
    };
    let buttons = buttons.map(|button| button.into_super().into_super());
    let views: Vec<_> = buttons.into_iter().chain([bar]).collect();
    for view in &views {
        view.setPostsFrameChangedNotifications(true);
    }
    views
}

/// Centers the buttons in the top row, or puts them where macOS does. AppKit moves them back
/// whenever it lays the window out.
pub fn place(window: &NSWindow, in_row: bool) {
    let full_screen = window.styleMask().contains(NSWindowStyleMask::FullScreen);
    // Moving them here brings us here again.
    if full_screen || PLACING.replace(true) {
        return;
    }
    if let Some((buttons, bar)) = parts(window) {
        put(&buttons, &bar, window.frame().size.height, in_row);
    }
    PLACING.set(false);
}

fn put(buttons: &Buttons, bar: &NSView, window_height: f64, in_row: bool) {
    let [close, minimize, _] = buttons;
    let mut frame = bar.frame();
    let size = close.frame().size;
    let usual = USUAL.get().unwrap_or_else(|| Place {
        first: close.frame().origin,
        apart: minimize.frame().origin.x - close.frame().origin.x,
        height: frame.size.height,
    });
    USUAL.set(Some(usual));
    let wanted = if in_row {
        Place {
            first: NSPoint::new(X, (TOOLBAR_HEIGHT - size.height) / 2.0),
            height: TOOLBAR_HEIGHT,
            ..usual
        }
    } else {
        usual
    };
    frame.size.height = wanted.height;
    frame.origin.y = window_height - wanted.height;
    bar.setFrame(frame);
    for (index, button) in buttons.iter().enumerate() {
        let x = wanted.first.x + index as f64 * wanted.apart;
        button.setFrameOrigin(NSPoint::new(x, wanted.first.y));
    }
}
