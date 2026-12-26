//! Decides when clocks need redrawing, so the app sleeps as much as possible.

use std::time::Duration;

use chrono::{DateTime, Utc};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Event {
    /// The scheduled timer fired.
    Timer,
    /// The display slept or the Mac is about to sleep.
    Sleep,
    /// The display or the Mac woke.
    Wake,
    /// The system clock was set, or the time zone changed.
    ClockChanged,
    /// Something visible changed: settings, clocks, or the popover opened.
    ViewChanged,
}

#[derive(Debug, PartialEq, Eq)]
pub struct Response {
    pub redraw: bool,
    /// Replaces any pending timer. `None` means no timer at all.
    pub next_timer: Option<Duration>,
}

/// Tracks sleep state and lines timers up with the next visible change.
#[derive(Debug, Default)]
pub struct Ticker {
    asleep: bool,
}

impl Ticker {
    pub fn handle(&mut self, event: Event, now: DateTime<Utc>, shows_seconds: bool) -> Response {
        match event {
            Event::Sleep => self.asleep = true,
            // Someone using the app proves that it is awake, even if macOS never
            // sent the wake notification.
            Event::Wake | Event::ViewChanged => self.asleep = false,
            Event::Timer | Event::ClockChanged => {}
        }
        Response {
            redraw: !self.asleep,
            next_timer: (!self.asleep).then(|| until_next_change(now, shows_seconds)),
        }
    }
}

/// Time to the next second or minute boundary. Every current UTC offset is a
/// whole number of minutes, so all zones change minute together.
pub fn until_next_change(now: DateTime<Utc>, shows_seconds: bool) -> Duration {
    let period = if shows_seconds { 1_000 } else { 60_000 };
    let past = now.timestamp_millis().rem_euclid(period);
    Duration::from_millis((period - past) as u64)
}
