//! Asks every page before the app quits, one after the other.

use std::{
    cell::{Cell, RefCell},
    ffi::CStr,
    ptr::NonNull,
    time::Instant,
};

use block2::RcBlock;
use islnd_core::log;
use objc2::{
    ClassType, MainThreadMarker, ffi, msg_send,
    rc::Retained,
    runtime::{AnyClass, AnyObject, Imp, Sel},
    sel,
};
use objc2_app_kit::{
    NSAlert, NSAlertFirstButtonReturn, NSAlertSecondButtonReturn, NSApplication,
    NSApplicationTerminateReply as Reply, NSWindow,
};
use objc2_foundation::{
    NSDistributedNotificationCenter, NSNotification, NSOperationQueue, NSString, ns_string,
};

use crate::{
    closing, downloads,
    later::later,
    leaving::{Goal, Stage},
    questions,
    site::{self, change},
    window,
};

#[derive(Default)]
struct Quitting {
    /// The page being asked.
    asking: Option<u32>,
    asking_is_used: bool,
    /// Pages that agreed without a question.
    quiet: Vec<u32>,
    /// Pages for which the person chose Leave or Close.
    chosen: Vec<u32>,
    time_passed: bool,
    /// macOS waits for a reply. Otherwise it is told to quit once every page agreed.
    macos_waits: bool,
}

impl Quitting {
    fn is_done(&self, id: u32) -> bool {
        self.quiet.contains(&id) || self.chosen.contains(&id)
    }

    /// Pages that had nothing to say are asked again once there was time to use them.
    fn agree(&mut self, id: u32, is_gone: bool) {
        if std::mem::take(&mut self.time_passed) || is_gone {
            self.quiet.clear();
        }
        if !self.asking_is_used && !self.is_done(id) {
            self.quiet.push(id);
        }
    }

    fn forget(&mut self, id: u32) {
        self.quiet.retain(|page| *page != id);
        self.chosen.retain(|page| *page != id);
        self.asking_is_used |= self.asking == Some(id);
    }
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
    follow_macos();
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
        log("can't take part in quitting, so pages may not be asked about unsaved changes");
    }
}

// SAFETY: the caller hands over a function that takes and gives what the types say.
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
    // SAFETY: the class we added this to is one below NSApplication, whose own method this calls.
    let _: () = unsafe { msg_send![super(app, NSApplication::class()), terminate: sender] };
}

unsafe extern "C-unwind" fn should_quit(_: &AnyObject, _: Sel, _: &AnyObject) -> Reply {
    if ALL_AGREED.get() {
        Reply::TerminateNow
    } else if ALERT.with_borrow(Option::is_some) || !may_drop_downloads() {
        Reply::TerminateCancel
    } else if start(true) {
        Reply::TerminateLater
    } else {
        Reply::TerminateNow
    }
}

/// Starts asking. Says whether a page has to think about it.
fn start(macos_waits: bool) -> bool {
    QUITTING.set(Some(Quitting {
        macos_waits,
        ..Quitting::default()
    }));
    ask_next()
}

/// The page being asked.
fn current() -> Option<u32> {
    QUITTING.with_borrow(|quitting| quitting.as_ref()?.asking)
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
    // A second request to quit ends the alert without an answer.
    let answer = loop {
        let answer = alert.runModal();
        if [NSAlertFirstButtonReturn, NSAlertSecondButtonReturn].contains(&answer) {
            break answer;
        }
    };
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
        // SAFETY: called on the main thread, and the sender may be left out.
        unsafe { button.performClick(None) };
    }
    alert.is_some()
}

/// Asks until a page has to think about it. Says whether one does.
fn ask_next() -> bool {
    loop {
        let next = change_quitting(|quitting| {
            let mut open = site::open_ids().into_iter();
            quitting.asking = open.find(|id| !quitting.is_done(*id));
            quitting.asking_is_used = false;
            quitting.asking
        });
        let Some(id) = next.flatten() else {
            return false;
        };
        if closing::ask(id, Goal::Quit) {
            return true;
        }
        change_quitting(|quitting| quitting.quiet.push(id));
    }
}

fn change_quitting<T>(act: impl FnOnce(&mut Quitting) -> T) -> Option<T> {
    QUITTING.with_borrow_mut(|quitting| quitting.as_mut().map(act))
}

/// The page agreed, or is gone.
pub fn agreed(id: u32) {
    if current() != Some(id) {
        return;
    }
    let is_gone = site::view(id).is_none();
    change_quitting(|quitting| quitting.agree(id, is_gone));
    if !ask_next() {
        finish();
    }
}

/// The person chose Leave or Close for this page.
pub fn chose(id: u32) {
    change_quitting(|quitting| {
        quitting.chosen.push(id);
        quitting.asking_is_used = false;
    });
}

/// A question was answered, so there was time to use the other pages.
pub fn answered() {
    change_quitting(|quitting| quitting.time_passed = true);
}

/// The person clicked or typed in this page.
pub fn used(id: u32) {
    change_quitting(|quitting| quitting.forget(id));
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
    end(Stage::quit_cancelled);
}

/// macOS stopped waiting, so a question that is still up is only about its page.
pub fn give_up() {
    if change_quitting(|quitting| quitting.macos_waits) == Some(true) {
        end(Stage::quit_given_up);
    }
}

fn end(change_stage: fn(&mut Stage, Instant)) {
    let Some(quitting) = QUITTING.take() else {
        return;
    };
    let now = Instant::now();
    change(|sites| {
        for site in &mut sites.open {
            change_stage(&mut site.stage, now);
        }
        Some(())
    });
    if quitting.macos_waits {
        reply(false);
    }
}

/// Hears when a log-out, restart or shutdown is called off. macOS announces it to every app, but
/// Apple doesn't document it.
fn follow_macos() {
    let center = NSDistributedNotificationCenter::defaultCenter();
    for name in ["com.apple.logoutCancelled", "com.apple.logoutInterrupted"] {
        let ended = RcBlock::new(|_: NonNull<NSNotification>| give_up());
        // Followed until the app quits, so nothing has to be removed.
        // SAFETY: the block runs on the main queue.
        unsafe {
            center.addObserverForName_object_queue_usingBlock(
                Some(&NSString::from_str(name)),
                None,
                Some(&NSOperationQueue::mainQueue()),
                &ended,
            );
        }
    }
}

fn reply(quit: bool) {
    if let Some(mtm) = MainThreadMarker::new() {
        NSApplication::sharedApplication(mtm).replyToApplicationShouldTerminate(quit);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn asking(id: u32) -> Quitting {
        Quitting {
            asking: Some(id),
            ..Quitting::default()
        }
    }

    #[test]
    fn quiet_pages_are_asked_again_after_a_question() {
        let mut quitting = asking(1);
        quitting.agree(1, false);
        assert!(quitting.is_done(1));
        quitting.asking = Some(2);
        quitting.chosen.push(2);
        quitting.time_passed = true;
        quitting.agree(2, false);
        assert!(!quitting.is_done(1) && quitting.is_done(2));
        quitting.agree(1, false);
        assert!(quitting.is_done(1) && quitting.is_done(2));
    }

    #[test]
    fn a_page_used_after_it_agreed_is_asked_again() {
        let mut quitting = asking(1);
        quitting.chosen.push(1);
        quitting.forget(1);
        quitting.agree(1, false);
        assert!(!quitting.is_done(1));
        quitting.asking = Some(2);
        quitting.asking_is_used = false;
        quitting.quiet.push(1);
        quitting.forget(1);
        quitting.agree(2, false);
        assert!(!quitting.is_done(1) && quitting.is_done(2));
    }
}
