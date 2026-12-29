use std::{
    sync::{Condvar, Mutex, PoisonError},
    time::Duration,
};

use crate::locked;

/// Counts the changes to apps under way, so that quitting can wait for them.
#[derive(Default)]
pub struct Changes {
    count: Mutex<u32>,
    ended: Condvar,
}

/// One change, under way until it is dropped.
pub struct Change<'a>(&'a Changes);

impl Changes {
    pub fn begin(&self) -> Change<'_> {
        *locked(&self.count) += 1;
        Change(self)
    }

    /// False when some are still under way after `limit`.
    pub fn wait(&self, limit: Duration) -> bool {
        let (count, _) = self
            .ended
            .wait_timeout_while(locked(&self.count), limit, |count| *count > 0)
            .unwrap_or_else(PoisonError::into_inner);
        *count == 0
    }
}

impl Drop for Change<'_> {
    fn drop(&mut self) {
        *locked(&self.0.count) -= 1;
        self.0.ended.notify_all();
    }
}
