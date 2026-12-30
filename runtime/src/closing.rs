use std::time::Instant;

use block2::RcBlock;
use islnd_core::{Closed, log_error};
use objc2::runtime::AnyObject;
use objc2_app_kit::NSView;
use objc2_foundation::{NSError, ns_string};

use crate::{
    field, fullscreen, input,
    later::later,
    leaving::{Goal, HANGS_AFTER, Next, Stage},
    notifier, permission, private,
    questions::{self, Question, Topic},
    quit, session,
    site::{active_id, change, change_site, read, read_site, show_active, top_row, view},
    unsaved, window,
};

// SAFETY, for the calls to the web engine: its views, frames and actions never leave the main
// thread, as their types make sure, and every argument is alive and of the kind the method takes.

// The page usually closes first.
const CLOSED_BY: f64 = 1.0;

/// Closes a tab or pop-up, unless its page wants to ask first. The last tab stays.
pub fn request(id: u32) {
    let last = read(|sites| {
        let tab = sites.tabs.all().iter().any(|tab| tab.id == id);
        Some(tab && sites.tabs.all().len() == 1)
    });
    if last != Some(true) && !ask(id, Goal::Close) {
        close(id);
    }
}

/// Has a page say whether it can go. Says whether to wait for its answer.
pub fn ask(id: u32, goal: Goal) -> bool {
    let Some(view) = view(id) else { return false };
    if change_site(id, |site| site.stage.ask(goal, Instant::now())) == Some(false) {
        window::bring_forward(id);
        return true;
    }
    match private::try_close(&view) {
        // The script that asks counts as a click, so a page nobody used doesn't get it.
        None if input::is_used(id) => {
            input::forget_press(id);
            unsaved::ask(id, &view);
        }
        None | Some(true) => {
            change_site(id, |site| site.stage = Stage::Stayed(Instant::now()));
            return false;
        }
        Some(false) => {}
    }
    if questions::waiting(id) {
        window::bring_forward(id);
    }
    wait_for(id);
    true
}

/// Waits for a page that is being asked, and has the person decide if it takes too long.
pub fn wait_for(id: u32) {
    let asked = change_site(id, |site| site.stage.wait(Instant::now()));
    let (Some(Some(asked)), Some(view)) = (asked, view(id)) else {
        return;
    };
    // The page runs this after its own check, and only gets to it once it is through.
    let done = RcBlock::new(move |_: *mut AnyObject, _: *mut NSError| {
        // One that stayed and is asked again hasn't looked at the new question yet.
        if read_site(id, |site| site.stage.asked()) == Some(Some(asked)) {
            settled(id);
        }
    });
    unsafe { view.evaluateJavaScript_completionHandler(ns_string!("0"), Some(&done)) };
    later(HANGS_AFTER.as_secs_f64(), move || {
        let hangs = read_site(id, |site| site.stage.hangs(Instant::now())) == Some(true);
        if hangs && !questions::waiting(id) {
            ask_instead(id);
        }
    });
}

// Any other answer than Close leaves the page being asked, and then the wait starts again.
fn ask_instead(id: u32) {
    questions::withdraw(id, Topic::Hanging);
    window::bring_forward(id);
    let question = Question {
        title: "This page isn't responding.".to_owned(),
        text: "Changes may be lost.".to_owned(),
        buttons: ["Wait", "Close"],
        careful: true,
        topic: Topic::Hanging,
        ..Question::default()
    };
    questions::ask(id, question, move |answer| {
        if answer.button == Some(1) {
            quit::chose(id);
            settled(id);
        }
    });
}

/// Brings the choice to the front that a page being asked is waiting for. A question of its own
/// that has nothing to do with it goes.
pub fn insist(id: u32) {
    window::bring_forward(id);
    if questions::withdraw(id, Topic::Other) | questions::withdraw(id, Topic::Sending) {
        wait_for(id);
    }
}

/// The page is through with being asked, or the person won't wait for it.
fn settled(id: u32) {
    let has_question = questions::waiting(id);
    let next = change_site(id, |site| site.stage.settled(has_question, Instant::now()));
    if !has_question {
        questions::withdraw(id, Topic::Hanging);
    }
    follow(id, next);
}

pub fn is_asked(id: u32) -> bool {
    read_site(id, |site| site.stage.goal().is_some()) == Some(true)
}

/// What the person chose when a page asked.
pub fn answered(id: u32, leave: bool) {
    let goal = change_site(id, |site| {
        let goal = site.stage.goal();
        site.stage.answer(leave, Instant::now());
        goal
    });
    if leave && goal.flatten() == Some(Goal::Quit) {
        quit::chose(id);
    }
    match goal.flatten() {
        Some(_) if leave => later(CLOSED_BY, move || {
            let next = change_site(id, |site| site.stage.waited(Instant::now()));
            follow(id, next);
        }),
        Some(Goal::Quit) => quit::cancel(),
        _ => {}
    }
}

/// The web engine says that a page closed.
pub fn closed(id: u32) {
    let next = change_site(id, |site| site.stage.closed(Instant::now()));
    follow(id, next);
}

fn follow(id: u32, next: Option<Next>) {
    match next {
        Some(Next::Go(Goal::Close)) => close(id),
        Some(Next::Go(Goal::Quit)) => quit::agreed(id),
        _ => {}
    }
}

/// Closes a tab or pop-up now. The last tab stays.
pub fn close(id: u32) {
    // The address field belongs to the tab in front, and goes with it.
    let ends_field = field::is_open() && active_id() == Some(id);
    let Some(site) = change(|sites| {
        let index = sites.open.iter().position(|site| site.id == id);
        let popup = index.is_some_and(|index| sites.open[index].popup.is_some());
        if !popup && sites.tabs.close(id) == Closed::LastOne {
            return None;
        }
        Some(index.map(|index| sites.open.remove(index)))
    }) else {
        return;
    };
    // A tab that was never shown has no page yet.
    let Some(site) = site else {
        return show_active(false);
    };
    let on_top_row = top_row().is_some_and(|row| {
        let responder = row.window().and_then(|window| window.firstResponder());
        let view = responder.and_then(|responder| responder.downcast::<NSView>().ok());
        view.is_some_and(|view| view.isDescendantOf(&row))
    });
    questions::forget(id);
    input::forget(id);
    fullscreen::forget(id);
    notifier::forget(id);
    permission::start_over(id);
    drop(site.attached);
    let closed = site.webview.close();
    match site.popup {
        Some(window) => {
            let _ = window.destroy();
        }
        None => {
            if ends_field {
                field::close(false);
            }
            show_active(ends_field || !on_top_row);
        }
    }
    if let Err(e) = closed {
        log_error("can't close a page", &e);
    }
    quit::agreed(id);
    session::note();
}

/// Closes a window that only opened to start a download.
pub fn close_if_empty(id: u32) {
    if read_site(id, |site| site.attached.is_empty()) == Some(true) {
        close(id);
    }
}
