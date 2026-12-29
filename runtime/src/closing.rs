use std::time::Instant;

use islnd_core::Closed;
use objc2_app_kit::NSView;

use crate::{
    fullscreen, input,
    later::later,
    leaving::{Goal, Next, Stage},
    private, questions, quit, session,
    site::{change, change_site, read, read_site, show_active, top_row, view},
    unsaved,
};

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
    change_site(id, |site| site.stage = Stage::Asking(goal, Instant::now()));
    let waits = match private::try_close(&view) {
        Some(now) => !now,
        None => {
            unsaved::ask(id, &view);
            true
        }
    };
    if !waits {
        change_site(id, |site| site.stage = Stage::Stayed(Instant::now()));
    }
    waits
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
    let has_question = questions::waiting(id);
    let now = Instant::now();
    if !has_question && read_site(id, |site| site.stage.is_overdue(now)) == Some(true) {
        eprintln!("a page didn't answer, so it closes without being asked");
    }
    let next = change_site(id, |site| site.stage.closed(has_question, now));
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
    drop(site.attached);
    let closed = site.webview.close();
    match site.popup {
        Some(window) => {
            let _ = window.destroy();
        }
        None => show_active(!on_top_row),
    }
    if let Err(e) = closed {
        eprintln!("can't close: {e}");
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
