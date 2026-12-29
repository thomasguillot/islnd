//! Where a page stands between being asked to go and going.

use std::time::{Duration, Instant};

// The web engine gives a page up half a second after asking it, also when the answer was Stay.
const STAYS_FOR: Duration = Duration::from_secs(5);
const GIVEN_UP_AFTER: Duration = Duration::from_millis(400);

/// Why a page should go.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Goal {
    Close,
    Quit,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Stage {
    Open,
    Asking(Goal, Instant),
    /// Leave was chosen, or there was nothing to ask.
    Closing(Goal),
    Stayed(Instant),
}

/// What to do about a page that says it is done.
#[derive(Debug, PartialEq)]
pub enum Next {
    Nothing,
    Go(Goal),
}

impl Stage {
    pub fn goal(self) -> Option<Goal> {
        match self {
            Self::Asking(goal, _) => Some(goal),
            _ => None,
        }
    }

    /// Whether the web engine gave up on a page that never answered.
    pub fn is_overdue(self, now: Instant) -> bool {
        matches!(self, Self::Asking(_, at) if now.duration_since(at) >= GIVEN_UP_AFTER)
    }

    pub fn answer(&mut self, leave: bool, now: Instant) {
        if let Self::Asking(goal, _) = *self {
            *self = if leave {
                Self::Closing(goal)
            } else {
                Self::Stayed(now)
            };
        }
    }

    /// The web engine says the page closed: by itself, because it agreed, or because it took
    /// too long.
    pub fn closed(&mut self, has_question: bool, now: Instant) -> Next {
        match *self {
            Self::Open => Next::Go(Goal::Close),
            Self::Asking(..) if has_question => Next::Nothing,
            Self::Asking(goal, _) | Self::Closing(goal) => {
                *self = Self::Stayed(now);
                Next::Go(goal)
            }
            Self::Stayed(at) if now.duration_since(at) < STAYS_FOR => Next::Nothing,
            Self::Stayed(_) => {
                *self = Self::Open;
                Next::Go(Goal::Close)
            }
        }
    }

    /// Leave was chosen a while ago.
    pub fn waited(&mut self, now: Instant) -> Next {
        match *self {
            Self::Closing(_) => self.closed(false, now),
            _ => Next::Nothing,
        }
    }

    /// The app doesn't quit after all.
    pub fn quit_cancelled(&mut self, now: Instant) {
        if let Self::Asking(Goal::Quit, _) | Self::Closing(Goal::Quit) = *self {
            *self = Self::Stayed(now);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_page_may_close_itself() {
        let mut stage = Stage::Open;
        assert_eq!(stage.closed(false, Instant::now()), Next::Go(Goal::Close));
    }

    #[test]
    fn a_page_without_an_answer_goes_unless_its_question_is_up() {
        let now = Instant::now();
        let mut stage = Stage::Asking(Goal::Close, now);
        assert_eq!(stage.closed(true, now), Next::Nothing);
        assert_eq!(stage, Stage::Asking(Goal::Close, now));
        assert_eq!(stage.closed(false, now), Next::Go(Goal::Close));
    }

    #[test]
    fn a_page_that_stays_ignores_the_web_engine_for_a_while() {
        let now = Instant::now();
        let mut stage = Stage::Asking(Goal::Close, now);
        stage.answer(false, now);
        let soon = now + Duration::from_millis(250);
        assert_eq!(stage.closed(false, soon), Next::Nothing);
        assert_eq!(stage.waited(soon), Next::Nothing);
        assert_eq!(stage.closed(false, now + STAYS_FOR), Next::Go(Goal::Close));
    }

    #[test]
    fn a_page_goes_once_when_leave_was_chosen() {
        let now = Instant::now();
        let mut stage = Stage::Asking(Goal::Quit, now);
        stage.answer(true, now);
        assert_eq!(stage.waited(now), Next::Go(Goal::Quit));
        assert_eq!(stage.closed(false, now), Next::Nothing);
        assert_eq!(stage.waited(now), Next::Nothing);
    }

    #[test]
    fn a_cancelled_quit_leaves_other_closings_alone() {
        let now = Instant::now();
        for goal in [Goal::Close, Goal::Quit] {
            let mut stage = Stage::Asking(goal, now);
            stage.quit_cancelled(now);
            assert_eq!(stage == Stage::Stayed(now), goal == Goal::Quit);
        }
    }

    #[test]
    fn a_page_that_never_answers_is_overdue() {
        let now = Instant::now();
        let stage = Stage::Asking(Goal::Close, now);
        assert!(!stage.is_overdue(now) && stage.is_overdue(now + GIVEN_UP_AFTER));
        assert!(!Stage::Open.is_overdue(now + STAYS_FOR));
    }

    #[test]
    fn an_answer_about_going_elsewhere_changes_nothing() {
        let mut stage = Stage::Open;
        stage.answer(false, Instant::now());
        assert_eq!(stage, Stage::Open);
    }
}
