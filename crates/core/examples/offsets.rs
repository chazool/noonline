//! Prints every zone's offsets for four years. `scripts/verify-zones.py`
//! compares them with Python's independent `zoneinfo` implementation.
use chrono::{TimeDelta, TimeZone, Utc};
use noonline_core::zone::ZoneService;

fn main() {
    let service = ZoneService::default();
    let start = Utc.with_ymd_and_hms(2026, 1, 1, 0, 0, 0).unwrap();
    for tz in chrono_tz::TZ_VARIANTS {
        let zone = service.get(tz.name()).expect("known zone");
        print!("{}", tz.name());
        for hours in (0..4 * 366 * 24).step_by(3) {
            print!(" {}", zone.offset_at(start + TimeDelta::hours(hours)).seconds);
        }
        println!();
    }
}
