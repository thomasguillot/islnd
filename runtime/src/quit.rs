//! Asks every page before the app quits, one after the other.

use std::{
    cell::{Cell, RefCell},
    ffi::CStr,
    time::Instant,
};

use objc2::{
    ClassType, MainThreadMarker, ffi, msg_send,
    rc::Retained,
    runtime::{AnyClass, AnyObject, Imp, Sel},
    sel,
};
use objc2_app_kit::{
    NSAlert, NSAlertSecondButtonReturn, NSApplication, NSApplicationTerminateReply as Reply,
    NSWindow,
};
use objc2_foundation::{NSString, ns_string};

use crate::{
    closing, downloads,
    later::later,
    leaving::Goal,
    questions,
    site::{self, change},
    window,
};

struct Quitting {
    /// The pages still to ask, the current one first.
    pages: Vec<u32>,
    /// macOS waits for a reply. Otherwise it is told to quit once every page agreed.
    macos_waits: bool,
}

thread_local! {
    /// Nothing when the app isn't quitting.
    static QUITTING: RefCell<Option<Quitting>> = const { RefCell::new(None) };
    /// From then on pages get no more questions, and macOS no other answer than yes.
    static ALL_AGREED: Cell<bool> = const { Cell::new(false) };
    /// The question about downloads, while it is up.
    static ALERT: RefCell<Option<Retained<NSAlert>>> = const { RefCell::new(None) };
}

/// Has macOS ask us before it quits the app, whether from the menu, the Dock or a restart. The
/// app and its delegate belong to Tauri, which doesn't offer this.
pub fn watch(mtm: MainThreadMarker) {
    let app = NSApplication::sharedApplication(mtm);
    let delegate = app.delegate();
    let should: unsafe extern "C-unwind" fn(&AnyObject, Sel, &AnyObject) -> Reply = should_quit;
    let terminate: unsafe extern "C-unwind" fn(&NSApplication, Sel, *mut AnyObject) = terminate;
    let added = delegate.is_some_and(|delegate| {
        let selector = sel!(applicationShouldTerminate:);
        // SAFETY: the function has the signature that the types describe.
        unsafe { add_method((*delegate).as_ref(), selector, should as *const (), c"Q@:@") }
    });
    // SAFETY: as above.
    let app_added = unsafe { add_method(&app, sel!(terminate:), terminate as *const (), c"v@:@") };
    if !added || !app_added {
        eprintln!("can't take part in quitting, so pages may not be asked about unsaved changes");
    }
}

unsafe fn add_method(object: &AnyObject, selector: Sel, with: *const (), types: &CStr) -> bool {
    let class: *const AnyClass = object.class();
    unsafe {
        let with = std::mem::transmute::<*const (), Imp>(with);
        ffi::class_addMethod(class.cast_mut(), selector, with, types.as_ptr()).as_bool()
    }
}

// Told twice, macOS quits without waiting for our reply or for an answer to our alert. With a sheet
// up it does nothing at all.
unsafe extern "C-unwind" fn terminate(app: &NSApplication, _: Sel, sender: *mut AnyObject) {
    if let Some(id) = current() {
        return closing::insist(id);
    }
    if let Some(alert) = ALERT.with_borrow(Clone::clone) {
        window::activate(MainThreadMarker::from(app));
        return alert.window().makeKeyAndOrderFront(None);
    }
    if questions::any_shown() && !ALL_AGREED.get() {
        if may_drop_downloads() && !start(false) {
            finish();
        }
        return;
    }
    let _: () = unsafe { msg_send![super(app, NSApplication::class()), terminate: sender] };
}

unsafe extern "C-unwind" fn should_quit(_: &AnyObject, _: Sel, _: &AnyObject) -> Reply {
    if ALL_AGREED.get() {
        Reply::TerminateNow
    } else if !may_drop_downloads() {
        Reply::TerminateCancel
    } else if start(true) {
        Reply::TerminateLater
    } else {
        Reply::TerminateNow
    }
}

/// Starts asking. Says whether a page has to think about it.
fn start(macos_waits: bool) -> bool {
    let pages = site::open_ids();
    QUITTING.set(Some(Quitting { pages, macos_waits }));
    ask_next()
}

/// The page being asked.
fn current() -> Option<u32> {
    QUITTING.with_borrow(|quitting| quitting.as_ref()?.pages.first().copied())
}

fn may_drop_downloads() -> bool {
    let (Some(mtm), Some(title)) = (MainThreadMarker::new(), question(downloads::under_way()))
    else {
        return true;
    };
    let alert = NSAlert::new(mtm);
    alert.setMessageText(&NSString::from_str(&title));
    alert.setInformativeText(ns_string!("What is missing won't be saved."));
    alert.addButtonWithTitle(ns_string!("Don't Quit"));
    let quit = alert.addButtonWithTitle(ns_string!("Quit"));
    quit.setKeyEquivalent(ns_string!(""));
    // Otherwise a forgotten question keeps the Mac from shutting down.
    alert
        .window()
        .setPreventsApplicationTerminationWhenModal(false);
    window::activate(mtm);
    ALERT.set(Some(alert.clone()));
    let answer = alert.runModal();
    ALERT.set(None);
    answer == NSAlertSecondButtonReturn
}

fn question(downloads: usize) -> Option<String> {
    match downloads {
        0 => None,
        1 => Some("Quit while 1 file is downloading?".to_owned()),
        count => Some(format!("Quit while {count} files are downloading?")),
    }
}

/// Escape stands for Don't Quit. Says whether it was for this.
pub fn escape(window: &NSWindow) -> bool {
    let alert = ALERT.with_borrow(Clone::clone);
    let alert = alert.filter(|alert| *alert.window() == *window);
    if let Some(button) = alert
        .as_ref()
        .and_then(|alert| alert.buttons().firstObject())
    {
        unsafe { button.performClick(None) };
    }
    alert.is_some()
}

/// Asks until a page has to think about it. Says whether one does.
fn ask_next() -> bool {
    while let Some(id) = current() {
        if closing::ask(id, Goal::Quit) {
            return true;
        }
        drop_first(id);
    }
    false
}

fn drop_first(id: u32) {
    QUITTING.with_borrow_mut(|quitting| {
        if let Some(quitting) = quitting {
            quitting.pages.retain(|page| *page != id);
        }
    });
}

/// The page agreed, or is gone.
pub fn agreed(id: u32) {
    let current = current();
    drop_first(id);
    if current == Some(id) && !ask_next() {
        finish();
    }
}

fn finish() {
    let macos_waits = QUITTING.take().is_some_and(|quitting| quitting.macos_waits);
    ALL_AGREED.set(true);
    questions::abandon();
    if macos_waits {
        reply(true);
    }
    // After a reply, macOS needs a moment to get to it.
    let seconds = if macos_waits { 1.0 } else { 0.0 };
    later(seconds, move || {
        if let Some(mtm) = MainThreadMarker::new().filter(|_| !macos_waits) {
            NSApplication::sharedApplication(mtm).terminate(None);
        }
        // Only reached if macOS doesn't quit after all, as with its own print sheet up.
        ALL_AGREED.set(false);
    });
}

pub fn all_agreed() -> bool {
    ALL_AGREED.get()
}

/// The person chose to stay on a page.
pub fn cancel() {
    let Some(quitting) = QUITTING.take() else {
        return;
    };
    let now = Instant::now();
    change(|sites| {
        for site in &mut sites.open {
            site.stage.quit_cancelled(now);
        }
        Some(())
    });
    if quitting.macos_waits {
        reply(false);
    }
}

fn reply(quit: bool) {
    if let Some(mtm) = MainThreadMarker::new() {
        NSApplication::sharedApplication(mtm).replyToApplicationShouldTerminate(quit);
    }
}
