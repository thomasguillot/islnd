//! What stands between our code and the web engine that calls it.

use std::{
    cell::Cell,
    panic::{AssertUnwindSafe, catch_unwind},
    rc::Rc,
};

/// Rust can't unwind through the web engine. What went wrong is on the error output by then.
pub fn guarded<T>(otherwise: T, act: impl FnOnce() -> T) -> T {
    catch_unwind(AssertUnwindSafe(act)).unwrap_or(otherwise)
}

/// An answer the web engine waits for. It ends the app when it gets a second one, so only the
/// first counts.
pub struct Once<T>(Rc<Cell<Option<Give<T>>>>);

type Give<T> = Box<dyn FnOnce(T)>;

impl<T> Clone for Once<T> {
    fn clone(&self) -> Self {
        Self(self.0.clone())
    }
}

impl<T> Once<T> {
    pub fn new(give: impl FnOnce(T) + 'static) -> Self {
        Self(Rc::new(Cell::new(Some(Box::new(give)))))
    }

    pub fn give(&self, answer: T) {
        if let Some(give) = self.0.take() {
            give(answer);
        }
    }

    /// Runs what gives the answer now or later. If that panics, this is the answer.
    pub fn or(&self, otherwise: T, act: impl FnOnce()) {
        let ran = guarded(false, || {
            act();
            true
        });
        if !ran {
            self.give(otherwise);
        }
    }
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;

    use super::*;

    #[test]
    fn a_panic_gives_the_other_answer() {
        assert_eq!(guarded(1, || 2), 2);
        assert_eq!(guarded(1, || panic!("on purpose")), 1);
    }

    #[test]
    fn only_the_first_answer_counts() {
        let given = Rc::new(RefCell::new(Vec::new()));
        let once = || {
            let given = given.clone();
            Once::new(move |answer| given.borrow_mut().push(answer))
        };
        let answer = once();
        answer.give(1);
        answer.clone().give(2);
        let answered = once();
        answered.or(4, || {
            answered.give(3);
            panic!("on purpose")
        });
        once().or(5, || panic!("on purpose"));
        let later = once();
        later.or(7, || {});
        later.give(6);
        assert_eq!(*given.borrow(), [1, 3, 5, 6]);
    }
}
