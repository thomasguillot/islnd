//! Asks every page before the app quits, one after the other.

use std::{cell::RefCell, ffi::CStr, time::Instant};

use objc2::{
    MainThreadMarker, ffi, msg_send,
    runtime::{AnyClass, AnyObject, Imp, Sel},
    sel,
};
use objc2_app_kit::{NSApplication, NSApplicationTerminateReply as Reply};

use crate::{
    closing,
    leaving::Goal,
    questions,
    site::{self, change},
    window,
};

thread_local! {
    /// The pages still to ask, the current one first. Nothing when the app isn't quitting.
    static ASKING: RefCell<Option<Vec<u32>>> = const { RefCell::new(None) };
}

/// Has macOS ask us before it quits the app, whether from the menu, the Dock or a restart. The
/// app's delegate belongs to Tauri, which doesn't offer this.
pub fn watch(mtm: MainThreadMarker) {
    const TYPES: &CStr = c"Q@:@";
    let app = NSApplication::sharedApplication(mtm);
    let Some(delegate) = app.delegate() else {
        return;
    };
    let class: *const AnyClass = unsafe { msg_send![&*delegate, class] };
    let answer: unsafe extern "C-unwind" fn(&AnyObject, Sel, &AnyObject) -> Reply = should_quit;
    // SAFETY: the function has the signature that the types describe, and the class is alive.
    unsafe {
        let answer = std::mem::transmute::<*const (), Imp>(answer as *const ());
        let selector = sel!(applicationShouldTerminate:);
        ffi::class_addMethod(class.cast_mut(), selector, answer, TYPES.as_ptr());
    }
}

unsafe extern "C-unwind" fn should_quit(_: &AnyObject, _: Sel, _: &AnyObject) -> Reply {
    if ASKING.with_borrow(Option::is_some) {
        return Reply::TerminateLater;
    }
    ASKING.set(Some(site::open_ids()));
    if ask_next() {
        Reply::TerminateLater
    } else {
        Reply::TerminateNow
    }
}

/// Asks until a page has to think about it. Says whether one does.
fn ask_next() -> bool {
    loop {
        let next = ASKING.with_borrow(|pages| pages.as_ref()?.first().copied());
        let Some(id) = next else {
            ASKING.set(None);
            return false;
        };
        if questions::waiting(id) {
            window::bring_forward(id);
        }
        if closing::ask(id, Goal::Quit) {
            return true;
        }
        drop_first(id);
    }
}

fn drop_first(id: u32) {
    ASKING.with_borrow_mut(|pages| {
        if let Some(pages) = pages {
            pages.retain(|page| *page != id);
        }
    });
}

/// The page agreed, or is gone.
pub fn agreed(id: u32) {
    let current = ASKING.with_borrow(|pages| pages.as_ref()?.first().copied());
    drop_first(id);
    if current == Some(id) && !ask_next() {
        reply(true);
    }
}

/// The person chose to stay on a page.
pub fn cancel() {
    if ASKING.take().is_none() {
        return;
    }
    let now = Instant::now();
    change(|sites| {
        for site in &mut sites.open {
            site.stage.quit_cancelled(now);
        }
        Some(())
    });
    reply(false);
}

fn reply(quit: bool) {
    if let Some(mtm) = MainThreadMarker::new() {
        NSApplication::sharedApplication(mtm).replyToApplicationShouldTerminate(quit);
    }
}
