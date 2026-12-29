//! Places the close, minimize and zoom buttons. Tauri does this too, but only when a window is
//! made, and the top row can come and go.

use std::cell::Cell;

use objc2_app_kit::{NSWindow, NSWindowButton, NSWindowStyleMask};

const X: f64 = 20.0;
const ABOVE_AND_BELOW: f64 = 24.0;

thread_local! {
    static USUAL: Cell<Option<(f64, f64)>> = const { Cell::new(None) };
}

/// Centers the buttons in the top row, or puts them where macOS does. AppKit moves them back
/// whenever it lays the window out.
pub fn place(window: &NSWindow, in_row: bool) {
    if window.styleMask().contains(NSWindowStyleMask::FullScreen) {
        return;
    }
    let buttons = [
        NSWindowButton::CloseButton,
        NSWindowButton::MiniaturizeButton,
        NSWindowButton::ZoomButton,
    ];
    let [Some(close), Some(minimize), Some(zoom)] =
        buttons.map(|button| window.standardWindowButton(button))
    else {
        return;
    };
    let Some(bar) = (unsafe { close.superview().and_then(|view| view.superview()) }) else {
        return;
    };
    let mut frame = bar.frame();
    let first = close.frame();
    let usual = USUAL.get().unwrap_or((first.origin.x, frame.size.height));
    USUAL.set(Some(usual));
    let (x, height) = if in_row {
        (X, first.size.height + ABOVE_AND_BELOW)
    } else {
        usual
    };
    let apart = minimize.frame().origin.x - first.origin.x;
    frame.size.height = height;
    frame.origin.y = window.frame().size.height - height;
    bar.setFrame(frame);
    for (index, button) in [close, minimize, zoom].iter().enumerate() {
        let mut origin = button.frame().origin;
        origin.x = x + index as f64 * apart;
        button.setFrameOrigin(origin);
    }
}
