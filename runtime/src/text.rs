//! Text from macOS that a page may have written.

use std::ptr::NonNull;

use objc2_foundation::{NSRange, NSString};

/// Puts U+FFFD where half a character stands. JavaScript text may hold one, and `to_string` on
/// such text is undefined behavior: macOS gives no pointer for it, and the binding relies on one.
pub fn text(from: &NSString) -> String {
    let mut units = vec![0; from.length()];
    if let Some(start) = NonNull::new(units.as_mut_ptr()) {
        // SAFETY: there is room for exactly the range asked for.
        unsafe { from.getCharacters_range(start, NSRange::new(0, units.len())) };
    }
    String::from_utf16_lossy(&units)
}

#[cfg(test)]
mod tests {
    use objc2::{AllocAnyThread, rc::Retained};

    use super::*;

    fn written(units: &[u16]) -> Retained<NSString> {
        let start = NonNull::new(units.as_ptr().cast_mut()).unwrap();
        unsafe { NSString::initWithCharacters_length(NSString::alloc(), start, units.len()) }
    }

    #[test]
    fn half_a_character_is_replaced() {
        let half = |unit: u16| text(&written(&[0x61, unit, 0x62]));
        assert_eq!(half(0xD800), "a\u{FFFD}b");
        assert_eq!(half(0xDC00), "a\u{FFFD}b");
        assert_eq!(text(&written(&[0xD83D])), "\u{FFFD}");
    }

    #[test]
    fn everything_else_stays() {
        for whole in ["", "Inbox (3)", "é 受信 👩\u{200d}👧\0\n"] {
            assert_eq!(text(&NSString::from_str(whole)), whole);
        }
    }
}
