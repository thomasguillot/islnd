use std::{cell::Cell, ptr::NonNull};

use block2::RcBlock;
use objc2_foundation::{NSRunLoop, NSRunLoopCommonModes, NSTimer};

use crate::border::guarded;

/// Runs on the main thread after everything on the stack has returned, also while a sheet is up.
pub fn later(seconds: f64, act: impl FnOnce() + 'static) {
    let act = Cell::new(Some(act));
    let block = RcBlock::new(move |_: NonNull<NSTimer>| {
        if let Some(act) = act.take() {
            guarded((), act);
        }
    });
    // SAFETY: only called on the main thread, whose run loop also runs the block, so what the block
    // holds never leaves it.
    unsafe {
        let timer = NSTimer::timerWithTimeInterval_repeats_block(seconds, false, &block);
        NSRunLoop::mainRunLoop().addTimer_forMode(&timer, NSRunLoopCommonModes);
    }
}
