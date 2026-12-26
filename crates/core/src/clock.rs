//! What one location's clock reads at a given instant.

use chrono::{DateTime, NaiveDateTime, Timelike, Utc};

use crate::zone::Zone;

/// Local hours treated as daylight.
pub const DAY_START_HOUR: u32 = 6;
pub const DAY_END_HOUR: u32 = 18;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Reading {
    pub local: NaiveDateTime,
    pub offset_seconds: i32,
    pub is_dst: bool,
    /// Seconds ahead of (positive) or behind the home zone.
    pub difference_seconds: i32,
    /// Calendar days relative to the home zone: -1, 0 or 1.
    pub day_shift: i64,
    pub is_daytime: bool,
}

impl Reading {
    pub fn new(zone: &Zone, home: &Zone, at: DateTime<Utc>) -> Reading {
        let offset = zone.offset_at(at);
        let local = zone.to_local(at);
        Reading {
            local,
            offset_seconds: offset.seconds,
            is_dst: offset.is_dst,
            difference_seconds: offset.seconds - home.offset_at(at).seconds,
            day_shift: local.date().signed_duration_since(home.to_local(at).date()).num_days(),
            is_daytime: is_daytime(local),
        }
    }
}

pub fn is_daytime(local: NaiveDateTime) -> bool {
    (DAY_START_HOUR..DAY_END_HOUR).contains(&local.hour())
}
