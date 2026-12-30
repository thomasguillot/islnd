use std::time::Instant;

use block2::DynBlock;
use objc2::{rc::Retained, runtime::Bool};
use objc2_foundation::NSString;
use objc2_web_kit::WKFrameInfo;

use crate::{
    closing, links,
    questions::{self, Question, Topic},
    site, window,
};

const PATIENCE: u32 = 3;

/// How often a page asked without the person doing anything in it.
#[derive(Default)]
pub struct Patience {
    in_a_row: u32,
    last: Option<Instant>,
    stopped_on: Option<String>,
}

#[derive(Debug, PartialEq)]
pub enum Turn {
    Ask,
    AskOrStop,
    Skip,
}

impl Patience {
    pub fn turn(&mut self, host: &str, pressed: Option<Instant>, now: Instant) -> Turn {
        if self.stopped_on.as_deref() == Some(host) {
            return Turn::Skip;
        }
        self.stopped_on = None;
        if pressed > self.last {
            self.in_a_row = 0;
        }
        self.last = Some(now);
        self.in_a_row += 1;
        if self.in_a_row > PATIENCE {
            Turn::AskOrStop
        } else {
            Turn::Ask
        }
    }

    pub fn stop(&mut self, host: &str) {
        self.stopped_on = Some(host.to_owned());
    }

    pub fn start_over(&mut self) {
        *self = Self::default();
    }
}

/// Before a form is sent once more. A page can cause this too, so it gets no more than its share.
pub fn send_again(site: u32, done: impl FnOnce(bool) + 'static) {
    if closing::is_asked(site) || questions::waiting(site) {
        return done(false);
    }
    let can_stop = match site::turn(site) {
        Turn::Skip => return done(false),
        Turn::AskOrStop => true,
        Turn::Ask => false,
    };
    let question = Question {
        title: "Send this form again?".to_owned(),
        text: "This page is the answer to something you sent. Loading it again sends it a second \
               time, for example an order."
            .to_owned(),
        buttons: ["Don't Send", "Send Again"],
        careful: true,
        can_stop,
        topic: Topic::Sending,
        ..Question::default()
    };
    questions::ask(site, question, move |answer| {
        if answer.stop {
            site::stop_asking(site);
        }
        done(answer.button == Some(1));
    });
}

/// The frame that asked, not the page around it: an ad must not borrow the site's name.
pub fn asker(frame: Option<&WKFrameInfo>) -> String {
    links::frame_host(frame).unwrap_or_else(|| {
        let main = frame.is_some_and(|frame| unsafe { frame.isMainFrame() });
        let name = if main {
            "This page"
        } else {
            "An embedded page"
        };
        name.to_owned()
    })
}

pub fn alert(site: u32, frame: &WKFrameInfo, message: &NSString, done: &DynBlock<dyn Fn()>) {
    let question = Question {
        title: format!("{} says", asker(Some(frame))),
        text: message.to_string(),
        buttons: ["OK", ""],
        ..Question::default()
    };
    let done = done.copy();
    ask(site, question, move |_| done.call(()));
}

pub fn confirm(site: u32, frame: &WKFrameInfo, message: &NSString, done: &DynBlock<dyn Fn(Bool)>) {
    let question = Question {
        title: format!("{} asks", asker(Some(frame))),
        text: message.to_string(),
        buttons: ["OK", "Cancel"],
        escape: 1,
        ..Question::default()
    };
    let done = done.copy();
    ask(site, question, move |answer| {
        done.call((Bool::new(answer.is_some()),));
    });
}

pub fn prompt(
    site: u32,
    frame: &WKFrameInfo,
    message: &NSString,
    text: Option<&NSString>,
    done: &DynBlock<dyn Fn(*mut NSString)>,
) {
    let question = Question {
        title: format!("{} asks", asker(Some(frame))),
        text: message.to_string(),
        buttons: ["OK", "Cancel"],
        escape: 1,
        field: Some(text.map(ToString::to_string).unwrap_or_default()),
        ..Question::default()
    };
    let done = done.copy();
    ask(site, question, move |answer| {
        let text = answer.map(|text| NSString::from_str(&text));
        let text = text.as_ref().map_or(std::ptr::null_mut(), |text| {
            Retained::as_ptr(text).cast_mut()
        });
        done.call((text,));
    });
}

pub fn leave(site: u32, frame: &WKFrameInfo, done: &DynBlock<dyn Fn(Bool)>) {
    let done = done.copy();
    leave_page(site, asker(Some(frame)), move |leave| {
        if !leave && !closing::is_asked(site) {
            site::read_site(site, |site| site.attached.stay());
        }
        done.call((Bool::new(leave),));
    });
}

pub fn leave_page(site: u32, asker: String, done: impl FnOnce(bool) + 'static) {
    if closing::is_asked(site) {
        questions::withdraw(site, Topic::Hanging);
        window::bring_forward(site);
    }
    let question = Question {
        title: "Leave this page?".to_owned(),
        text: format!("{asker} may not have saved your changes."),
        buttons: ["Stay", "Leave"],
        topic: Topic::Leaving,
        ..Question::default()
    };
    questions::ask(site, question, move |answer| {
        let leave = answer.button == Some(1) || answer.is_gone;
        done(leave);
        closing::answered(site, leave);
    });
}

// A page that is being asked whether it can go gets no more of its own questions, or it could put
// that off forever.
fn ask(site: u32, mut question: Question, answer: impl FnOnce(Option<String>) + 'static) {
    if closing::is_asked(site) {
        return answer(None);
    }
    match site::turn(site) {
        Turn::Skip => return answer(None),
        Turn::AskOrStop => question.can_stop = true,
        Turn::Ask => {}
    }
    questions::ask(site, question, move |given| {
        if given.stop {
            site::stop_asking(site);
        }
        answer((given.button == Some(0)).then_some(given.text));
    });
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::*;

    #[test]
    fn the_fourth_in_a_row_offers_to_stop() {
        let (mut patience, now) = (Patience::default(), Instant::now());
        for _ in 0..3 {
            assert_eq!(patience.turn("a.com", None, now), Turn::Ask);
        }
        assert_eq!(patience.turn("a.com", None, now), Turn::AskOrStop);
        assert_eq!(patience.turn("a.com", None, now), Turn::AskOrStop);
    }

    #[test]
    fn a_press_in_the_page_starts_the_count_again() {
        let (mut patience, start) = (Patience::default(), Instant::now());
        let at = |seconds| start + Duration::from_secs(seconds);
        assert_eq!(patience.turn("a.com", Some(at(0)), at(1)), Turn::Ask);
        assert_eq!(patience.turn("a.com", Some(at(0)), at(2)), Turn::Ask);
        assert_eq!(patience.turn("a.com", Some(at(0)), at(3)), Turn::Ask);
        assert_eq!(patience.turn("a.com", Some(at(4)), at(5)), Turn::Ask);
        assert_eq!(patience.turn("a.com", Some(at(4)), at(6)), Turn::Ask);
        assert_eq!(patience.turn("a.com", Some(at(4)), at(7)), Turn::Ask);
        assert_eq!(patience.turn("a.com", Some(at(4)), at(8)), Turn::AskOrStop);
    }

    #[test]
    fn a_stopped_page_stays_stopped_until_the_site_changes() {
        let (mut patience, now) = (Patience::default(), Instant::now());
        patience.stop("a.com");
        assert_eq!(patience.turn("a.com", Some(now), now), Turn::Skip);
        assert_eq!(patience.turn("b.com", None, now), Turn::Ask);
        patience.stop("b.com");
        patience.start_over();
        assert_eq!(patience.turn("b.com", None, now), Turn::Ask);
    }
}
