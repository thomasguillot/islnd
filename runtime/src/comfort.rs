//! What the person set under Accessibility, Display. The top row gets it from here, as the web
//! engine doesn't tell pages about all of it.

use std::ptr::NonNull;

use block2::RcBlock;
use objc2_app_kit::{NSWorkspace, NSWorkspaceAccessibilityDisplayOptionsDidChangeNotification};
use objc2_foundation::NSNotification;

use crate::row::push_row;

/// Solid colors and clear outlines.
pub fn is_plain() -> bool {
    let workspace = NSWorkspace::sharedWorkspace();
    workspace.accessibilityDisplayShouldReduceTransparency()
        || workspace.accessibilityDisplayShouldIncreaseContrast()
}

/// Nothing moves.
pub fn is_still() -> bool {
    NSWorkspace::sharedWorkspace().accessibilityDisplayShouldReduceMotion()
}

pub fn follow() {
    let changed = RcBlock::new(|_: NonNull<NSNotification>| push_row());
    // Followed until the app quits, so nothing has to be removed.
    // SAFETY: the name is the framework's own, and with no queue the block runs where the
    // notification is posted, which for this one is the main thread.
    unsafe {
        NSWorkspace::sharedWorkspace()
            .notificationCenter()
            .addObserverForName_object_queue_usingBlock(
                Some(NSWorkspaceAccessibilityDisplayOptionsDidChangeNotification),
                None,
                None,
                &changed,
            );
    }
}
