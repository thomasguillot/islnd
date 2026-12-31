use std::{
    sync::{Condvar, Mutex, PoisonError},
    time::Duration,
};

use crate::locked;

/// Counts the changes to apps under way, so that quitting can wait for them.
#[derive(Default)]
pub struct Changes {
    state: Mutex<State>,
    ended: Condvar,
}

#[derive(Default)]
struct State {
    under_way: u32,
    paused: bool,
    stopped: bool,
}

/// One change, under way until it is dropped.
pub struct Change<'a>(&'a Changes);

/// Holds new changes up until it is dropped.
pub struct Pause<'a>(&'a Changes);

impl Changes {
    /// None once stopped.
    pub fn begin(&self) -> Option<Change<'_>> {
        let mut state = self
            .ended
            .wait_while(locked(&self.state), |state| state.paused && !state.stopped)
            .unwrap_or_else(PoisonError::into_inner);
        if state.stopped {
            return None;
        }
        state.under_way += 1;
        Some(Change(self))
    }

    /// Waits for the changes under way to end. None when some are left after `limit`.
    pub fn pause(&self, limit: Duration) -> Option<Pause<'_>> {
        let mut state = locked(&self.state);
        if state.paused || state.stopped {
            return None;
        }
        state.paused = true;
        drop(state);
        let pause = Pause(self);
        self.wait(limit).then_some(pause)
    }

    /// Lets no other change begin. False when some are still under way after `limit`.
    pub fn stop(&self, limit: Duration) -> bool {
        locked(&self.state).stopped = true;
        self.ended.notify_all();
        self.wait(limit)
    }

    fn wait(&self, limit: Duration) -> bool {
        let (state, _) = self
            .ended
            .wait_timeout_while(locked(&self.state), limit, |state| state.under_way > 0)
            .unwrap_or_else(PoisonError::into_inner);
        state.under_way == 0
    }
}

impl Drop for Pause<'_> {
    fn drop(&mut self) {
        locked(&self.0.state).paused = false;
        self.0.ended.notify_all();
    }
}

impl Drop for Change<'_> {
    fn drop(&mut self) {
        locked(&self.0.state).under_way -= 1;
        self.0.ended.notify_all();
    }
}

#[cfg(test)]
mod tests {
    use std::{sync::mpsc, thread};

    use super::*;

    const SHORT: Duration = Duration::from_millis(50);
    const LONG: Duration = Duration::from_secs(5);

    #[test]
    fn a_pause_waits_for_the_change_under_way() {
        let changes = Changes::default();
        let change = changes.begin().unwrap();
        assert!(changes.pause(SHORT).is_none());
        thread::scope(|scope| {
            let pause = scope.spawn(|| changes.pause(LONG).is_some());
            thread::sleep(SHORT);
            drop(change);
            assert!(pause.join().unwrap());
        });
        assert!(changes.begin().is_some());
    }

    #[test]
    fn a_change_waits_until_the_pause_is_over() {
        let changes = Changes::default();
        let pause = changes.pause(SHORT).unwrap();
        let (begun, begins) = mpsc::channel();
        thread::scope(|scope| {
            scope.spawn(|| begun.send(changes.begin().is_some()).unwrap());
            assert!(begins.recv_timeout(SHORT).is_err());
            drop(pause);
            assert!(begins.recv_timeout(LONG).unwrap());
        });
    }

    #[test]
    fn quitting_ends_the_wait_of_a_change() {
        let changes = Changes::default();
        let pause = changes.pause(SHORT).unwrap();
        thread::scope(|scope| {
            let change = scope.spawn(|| changes.begin().is_none());
            thread::sleep(SHORT);
            assert!(changes.stop(SHORT));
            assert!(change.join().unwrap());
        });
        drop(pause);
        assert!(changes.begin().is_none());
    }
}
