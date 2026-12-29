//! Keeps a panic in our code from ending the app when the web engine called it.

use std::panic::{AssertUnwindSafe, catch_unwind};

/// Rust can't unwind through the web engine. What went wrong is on the error output by then.
pub fn guarded<T>(otherwise: T, act: impl FnOnce() -> T) -> T {
    catch_unwind(AssertUnwindSafe(act)).unwrap_or(otherwise)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_panic_gives_the_other_answer() {
        assert_eq!(guarded(1, || 2), 2);
        assert_eq!(guarded(1, || panic!("on purpose")), 1);
    }
}
