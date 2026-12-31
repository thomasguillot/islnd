//! The number on the app's icon in the Dock.

use std::cell::RefCell;

use islnd_core::badge;
use objc2::MainThreadMarker;
use objc2_app_kit::NSApplication;
use objc2_foundation::NSString;

use crate::site::read;

thread_local! {
    static SHOWN: RefCell<Option<String>> = const { RefCell::new(None) };
}

/// Shows the largest count of all tabs, or none if the person doesn't want it.
pub fn show() {
    let label = read(|sites| {
        let tabs = sites.open.iter().filter(|site| site.popup.is_none());
        badge(tabs.map(|site| site.unread.count())).filter(|_| sites.unread_on)
    });
    if SHOWN.with_borrow(|shown| *shown == label) {
        return;
    }
    if let Some(mtm) = MainThreadMarker::new() {
        let text = label.as_deref().map(NSString::from_str);
        NSApplication::sharedApplication(mtm)
            .dockTile()
            .setBadgeLabel(text.as_deref());
        SHOWN.set(label);
    }
}
