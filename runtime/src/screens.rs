//! AppKit counts from the bottom of the first screen, pages and the rest of this app from its top.

use objc2::MainThreadMarker;
use objc2_app_kit::NSScreen;
use objc2_foundation::NSRect;

use crate::geometry::Rect;

pub fn from_top(frame: NSRect, mtm: MainThreadMarker) -> Rect {
    let first = NSScreen::screens(mtm).firstObject();
    let height = first.map_or(0.0, |screen| screen.frame().size.height);
    Rect {
        x: frame.origin.x,
        y: height - frame.origin.y - frame.size.height,
        width: frame.size.width,
        height: frame.size.height,
    }
}

/// The part of each screen that the menu bar and the Dock leave free.
pub fn usable(mtm: MainThreadMarker) -> Vec<Rect> {
    let screens = NSScreen::screens(mtm);
    let frames = screens
        .iter()
        .map(|screen| from_top(screen.visibleFrame(), mtm));
    frames.collect()
}
