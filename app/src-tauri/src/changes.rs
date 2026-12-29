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
    stopped: bool,
}

/// One change, under way until it is dropped.
pub struct Change<'a>(&'a Changes);

impl Changes {
    /// None once stopped.
    pub fn begin(&self) -> Option<Change<'_>> {
        let mut state = locked(&self.state);
        if state.stopped {
            return None;
        }
        state.under_way += 1;
        Some(Change(self))
    }

    /// Lets no other change begin. False when some are still under way after `limit`.
    pub fn stop(&self, limit: Duration) -> bool {
        let mut state = locked(&self.state);
        state.stopped = true;
        let (state, _) = self
            .ended
            .wait_timeout_while(state, limit, |state| state.under_way > 0)
            .unwrap_or_else(PoisonError::into_inner);
        state.under_way == 0
    }
}

impl Drop for Change<'_> {
    fn drop(&mut self) {
        locked(&self.0.state).under_way -= 1;
        self.0.ended.notify_all();
    }
}
