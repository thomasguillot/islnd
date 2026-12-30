//! Where a page stands between being asked to go and going.

use std::time::{Duration, Instant};

// The web engine reports a page as closed 50 ms after asking it, answer or not. That can come after
// the person chose Stay.
const STAYS_FOR: Duration = Duration::from_secs(5);
/// How long a page may take to answer before the person is asked instead.
pub const HANGS_AFTER: Duration = Duration::from_secs(3);

/// Why a page should go.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Goal {
    Close,
    Quit,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Asked(Instant);

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Stage {
    Open,
    /// Since when, and when the wait for its answer last started.
    Asking(Goal, Asked, Instant),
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
            Self::Asking(goal, ..) => Some(goal),
            _ => None,
        }
    }

    /// Tells one time of asking from the next, as a page may answer the first one late.
    pub fn asked(self) -> Option<Asked> {
        match self {
            Self::Asking(_, asked, _) => Some(asked),
            _ => None,
        }
    }

    /// Says whether the page has to be asked. One that already is isn't asked twice, but if the
    /// app is to quit now, its answer counts for that.
    pub fn ask(&mut self, wanted: Goal, now: Instant) -> bool {
        match self {
            Self::Asking(goal, ..) | Self::Closing(goal) => {
                if wanted == Goal::Quit {
                    *goal = wanted;
                }
                false
            }
            Self::Open | Self::Stayed(_) => {
                *self = Self::Asking(wanted, Asked(now), now);
                true
            }
        }
    }

    /// Gives a page that is being asked its full time again.
    pub fn wait(&mut self, now: Instant) -> Option<Asked> {
        if let Self::Asking(.., at) = self {
            *at = now;
        }
        self.asked()
    }

    /// Whether a page never answered.
    pub fn hangs(self, now: Instant) -> bool {
        matches!(self, Self::Asking(.., at) if now.duration_since(at) >= HANGS_AFTER)
    }

    pub fn answer(&mut self, leave: bool, now: Instant) {
        if let Self::Asking(goal, ..) = *self {
            *self = if leave {
                Self::Closing(goal)
            } else {
                Self::Stayed(now)
            };
        }
    }

    /// The page is through with being asked. Unless its question is up, it had none.
    pub fn settled(&mut self, has_question: bool, now: Instant) -> Next {
        match *self {
            Self::Asking(goal, ..) if !has_question => {
                *self = Self::Stayed(now);
                Next::Go(goal)
            }
            _ => Next::Nothing,
        }
    }

    /// The web engine says the page closed. While it is being asked, that means nothing.
    pub fn closed(&mut self, now: Instant) -> Next {
        match *self {
            Self::Open => Next::Go(Goal::Close),
            Self::Asking(..) => Next::Nothing,
            Self::Closing(goal) => {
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
            Self::Closing(_) => self.closed(now),
            _ => Next::Nothing,
        }
    }

    /// macOS no longer waits for the app to quit.
    pub fn quit_given_up(&mut self, now: Instant) {
        if let Self::Asking(goal, ..) = self {
            *goal = Goal::Close;
        }
        self.quit_cancelled(now);
    }

    /// The app doesn't quit after all.
    pub fn quit_cancelled(&mut self, now: Instant) {
        if let Self::Asking(Goal::Quit, ..) | Self::Closing(Goal::Quit) = *self {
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
        assert_eq!(stage.closed(Instant::now()), Next::Go(Goal::Close));
    }

    #[test]
    fn only_the_page_itself_says_that_it_has_no_question() {
        let now = Instant::now();
        let mut stage = Stage::Asking(Goal::Close, Asked(now), now);
        assert_eq!(stage.closed(now), Next::Nothing);
        assert_eq!(stage.settled(true, now), Next::Nothing);
        assert_eq!(stage, Stage::Asking(Goal::Close, Asked(now), now));
        assert_eq!(stage.settled(false, now), Next::Go(Goal::Close));
        assert_eq!(stage.settled(false, now), Next::Nothing);
    }

    #[test]
    fn a_page_that_stays_ignores_the_web_engine_for_a_while() {
        let now = Instant::now();
        let mut stage = Stage::Asking(Goal::Close, Asked(now), now);
        stage.answer(false, now);
        let soon = now + Duration::from_millis(250);
        assert_eq!(stage.closed(soon), Next::Nothing);
        assert_eq!(stage.waited(soon), Next::Nothing);
        assert_eq!(stage.closed(now + STAYS_FOR), Next::Go(Goal::Close));
    }

    #[test]
    fn a_page_goes_once_when_leave_was_chosen() {
        let now = Instant::now();
        let mut stage = Stage::Asking(Goal::Quit, Asked(now), now);
        stage.answer(true, now);
        assert_eq!(stage.waited(now), Next::Go(Goal::Quit));
        assert_eq!(stage.closed(now), Next::Nothing);
        assert_eq!(stage.waited(now), Next::Nothing);
    }

    #[test]
    fn a_cancelled_quit_leaves_other_closings_alone() {
        let now = Instant::now();
        for goal in [Goal::Close, Goal::Quit] {
            let mut stage = Stage::Asking(goal, Asked(now), now);
            stage.quit_cancelled(now);
            assert_eq!(stage == Stage::Stayed(now), goal == Goal::Quit);
        }
    }

    #[test]
    fn a_question_outlives_a_shutdown_that_was_given_up() {
        let now = Instant::now();
        let mut stage = Stage::Asking(Goal::Quit, Asked(now), now);
        stage.quit_given_up(now);
        assert_eq!(stage, Stage::Asking(Goal::Close, Asked(now), now));
        stage = Stage::Closing(Goal::Quit);
        stage.quit_given_up(now);
        assert_eq!(stage, Stage::Stayed(now));
    }

    #[test]
    fn a_page_that_never_answers_hangs() {
        let now = Instant::now();
        let mut stage = Stage::Asking(Goal::Close, Asked(now), now);
        assert!(!stage.hangs(now) && stage.hangs(now + HANGS_AFTER));
        assert!(!Stage::Open.hangs(now + STAYS_FOR));
        assert_eq!(stage.wait(now + HANGS_AFTER), Some(Asked(now)));
        assert!(!stage.hangs(now + HANGS_AFTER) && stage.hangs(now + 2 * HANGS_AFTER));
        assert_eq!(Stage::Stayed(now).wait(now), None);
    }

    #[test]
    fn a_page_is_asked_once_at_a_time() {
        let now = Instant::now();
        let mut stage = Stage::Open;
        assert!(stage.ask(Goal::Close, now));
        assert!(!stage.ask(Goal::Close, now));
        assert!(!stage.ask(Goal::Quit, now) && !stage.ask(Goal::Close, now));
        assert_eq!(stage.goal(), Some(Goal::Quit));
        stage.answer(true, now);
        assert!(!stage.ask(Goal::Close, now));
        stage = Stage::Stayed(now);
        assert!(stage.ask(Goal::Close, now));
    }

    #[test]
    fn asking_again_after_stay_is_another_time() {
        let now = Instant::now();
        let mut stage = Stage::Open;
        stage.ask(Goal::Close, now);
        let first = stage.asked();
        stage.answer(false, now);
        stage.ask(Goal::Quit, now + Duration::from_millis(1));
        assert!(stage.asked().is_some() && stage.asked() != first);
    }

    #[test]
    fn an_answer_about_going_elsewhere_changes_nothing() {
        let mut stage = Stage::Open;
        stage.answer(false, Instant::now());
        assert_eq!(stage, Stage::Open);
    }
}
