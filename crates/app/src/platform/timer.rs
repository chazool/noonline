//! A single one-shot timer.

use std::cell::RefCell;
use std::ptr::NonNull;
use std::time::Duration;

use block2::RcBlock;
use objc2::rc::Retained;
use objc2_foundation::{NSRunLoop, NSRunLoopCommonModes, NSTimer};

#[derive(Default)]
pub struct OneShot(RefCell<Option<Retained<NSTimer>>>);

impl OneShot {
    /// Replaces the pending timer, or only cancels it when `after` is `None`.
    pub fn set(&self, after: Option<Duration>, action: impl Fn() + 'static) {
        if let Some(old) = self.0.take() {
            old.invalidate();
        }
        let Some(after) = after else { return };
        let block = RcBlock::new(move |_: NonNull<NSTimer>| action());
        // SAFETY: the timer is only added to the main run loop below, so the
        // block runs on the thread that created it.
        let timer =
            unsafe { NSTimer::timerWithTimeInterval_repeats_block(after.as_secs_f64(), false, &block) };
        // Lets macOS group this wake-up with others to save power, without a
        // visible lag behind the system clock.
        timer.setTolerance(if after > Duration::from_secs(1) { 0.2 } else { 0.05 });
        // Common modes keep clocks moving while a menu is open.
        // SAFETY: called on the main thread with a valid mode constant.
        unsafe { NSRunLoop::mainRunLoop().addTimer_forMode(&timer, NSRunLoopCommonModes) };
        self.0.replace(Some(timer));
    }
}
