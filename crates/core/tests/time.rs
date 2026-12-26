//! Conversion, DST, date boundaries, offsets, formats and refresh timing.

use std::path::PathBuf;
use std::time::Duration;

use chrono::{DateTime, NaiveDate, NaiveDateTime, TimeZone, Utc};
use noonline_core::clock::Reading;
use noonline_core::config::{Config, LabelStyle, Separator, TimeFormat};
use noonline_core::format;
use noonline_core::ticker::{Event, Ticker, until_next_change};
use noonline_core::zone::{Zone, ZoneService};

fn utc(y: i32, m: u32, d: u32, h: u32, min: u32) -> DateTime<Utc> {
    Utc.with_ymd_and_hms(y, m, d, h, min, 0).unwrap()
}

fn local(y: i32, m: u32, d: u32, h: u32, min: u32) -> NaiveDateTime {
    NaiveDate::from_ymd_opt(y, m, d).unwrap().and_hms_opt(h, min, 0).unwrap()
}

/// Each check runs against the system's rules and the compiled-in ones.
fn services() -> [ZoneService; 2] {
    [ZoneService::default(), ZoneService::with_root(None)]
}

fn zone(service: &ZoneService, id: &str) -> Zone {
    service.get(id).unwrap()
}

#[test]
fn converts_the_example_from_the_brief() {
    for s in services() {
        let at = utc(2026, 7, 1, 10, 0);
        assert_eq!(zone(&s, "Asia/Colombo").to_local(at), local(2026, 7, 1, 15, 30));
        assert_eq!(zone(&s, "America/Toronto").to_local(at), local(2026, 7, 1, 6, 0));
        assert_eq!(zone(&s, "Asia/Dubai").to_local(at), local(2026, 7, 1, 14, 0));
    }
}

#[test]
fn dst_changes_at_the_right_second() {
    for s in services() {
        let ny = zone(&s, "America/New_York");
        // 8 March 2026, 02:00 EST → 03:00 EDT.
        let change = utc(2026, 3, 8, 7, 0);
        assert_eq!(ny.to_local(change - chrono::TimeDelta::minutes(1)), local(2026, 3, 8, 1, 59));
        assert_eq!(ny.to_local(change), local(2026, 3, 8, 3, 0));
        assert!(ny.offset_at(change).is_dst);
        // 1 November 2026, 02:00 EDT → 01:00 EST.
        let change = utc(2026, 11, 1, 6, 0);
        assert_eq!(ny.to_local(change - chrono::TimeDelta::minutes(1)), local(2026, 11, 1, 1, 59));
        assert_eq!(ny.to_local(change), local(2026, 11, 1, 1, 0));
        assert!(!ny.offset_at(change).is_dst);
    }
}

#[test]
fn skipped_and_repeated_local_times_resolve_predictably() {
    for s in services() {
        let ny = zone(&s, "America/New_York");
        // 02:30 does not exist on 8 March; it becomes 03:30 EDT.
        assert_eq!(ny.to_utc(local(2026, 3, 8, 2, 30)), utc(2026, 3, 8, 7, 30));
        // 01:30 happens twice on 1 November; the first (EDT) wins.
        assert_eq!(ny.to_utc(local(2026, 11, 1, 1, 30)), utc(2026, 11, 1, 5, 30));
        // Lord Howe moves by only 30 minutes.
        let howe = zone(&s, "Australia/Lord_Howe");
        assert_eq!(howe.to_utc(local(2026, 10, 4, 2, 15)), utc(2026, 10, 3, 15, 45));
    }
}

#[test]
fn local_times_round_trip_through_a_whole_year() {
    let s = ZoneService::default();
    for id in ["America/New_York", "Europe/London", "Australia/Sydney", "Asia/Kathmandu", "Pacific/Apia"] {
        let zone = zone(&s, id);
        for hour in 0..365 * 24 {
            let at = utc(2026, 1, 1, 0, 0) + chrono::TimeDelta::hours(hour);
            let wall = zone.to_local(at);
            assert_eq!(zone.to_local(zone.to_utc(wall)), wall, "{id} {wall}");
        }
    }
}

#[test]
fn updated_rules_override_the_compiled_in_ones() {
    // British Columbia stopped changing its clocks in 2026, after the rules in
    // chrono-tz 0.10.4 were compiled. The fixture is macOS's 2026f file.
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/data/zoneinfo");
    let updated = ZoneService::with_root(Some(root));
    let winter = utc(2026, 12, 25, 12, 0);
    assert_eq!(zone(&updated, "America/Vancouver").offset_at(winter).seconds, -7 * 3600);
    // No fixture for this zone, so it falls back instead of failing.
    assert_eq!(zone(&updated, "Asia/Colombo").offset_at(winter).seconds, 19_800);
}

#[test]
fn unknown_identifiers_are_rejected() {
    let s = ZoneService::default();
    for id in ["", "Mars/Olympus", "../../etc/passwd", "/etc/passwd", "EST5EDT4"] {
        assert!(s.get(id).is_none(), "{id}");
    }
    assert_eq!(s.get_or_utc("Mars/Olympus").id(), "UTC");
}

#[test]
fn date_boundaries_and_differences() {
    for s in services() {
        let (colombo, honolulu, kiritimati) =
            (zone(&s, "Asia/Colombo"), zone(&s, "Pacific/Honolulu"), zone(&s, "Pacific/Kiritimati"));
        // New Year's Eve 19:00 UTC is already 2027 in Colombo.
        let at = utc(2026, 12, 31, 19, 0);
        let from_colombo = Reading::new(&honolulu, &colombo, at);
        assert_eq!(colombo.to_local(at), local(2027, 1, 1, 0, 30));
        assert_eq!(from_colombo.day_shift, -1);
        assert_eq!(from_colombo.difference_seconds, -(15 * 3600 + 1800));
        assert_eq!(Reading::new(&colombo, &honolulu, at).day_shift, 1);
        // The widest pair: 24 hours apart, same time, different day.
        let widest = Reading::new(&kiritimati, &honolulu, at);
        assert_eq!((widest.difference_seconds, widest.day_shift), (24 * 3600, 1));
    }
}

#[test]
fn leap_years() {
    for s in services() {
        let tokyo = zone(&s, "Asia/Tokyo");
        assert_eq!(tokyo.to_local(utc(2028, 2, 28, 15, 0)), local(2028, 2, 29, 0, 0));
        assert_eq!(tokyo.to_local(utc(2027, 2, 28, 15, 0)), local(2027, 3, 1, 0, 0));
        assert_eq!(tokyo.to_utc(local(2028, 2, 29, 9, 0)), utc(2028, 2, 29, 0, 0));
        assert_eq!(tokyo.to_local(utc(2100, 2, 28, 15, 0)), local(2100, 3, 1, 0, 0));
    }
}

#[test]
fn daytime_is_six_to_six() {
    let s = ZoneService::default();
    let utc_zone = zone(&s, "UTC");
    let is_day = |h, m| Reading::new(&utc_zone, &utc_zone, utc(2026, 1, 1, h, m)).is_daytime;
    assert_eq!([is_day(5, 59), is_day(6, 0), is_day(17, 59), is_day(18, 0)], [false, true, true, false]);
}

#[test]
fn time_formats() {
    let t = |h, m| local(2026, 1, 1, h, m);
    assert_eq!(format::time(t(0, 5), TimeFormat::H24, false), "00:05");
    assert_eq!(format::time(t(0, 5), TimeFormat::H12, false), "12:05 AM");
    assert_eq!(format::time(t(12, 0), TimeFormat::H12, false), "12:00 PM");
    assert_eq!(format::time(t(15, 30), TimeFormat::H12, true), "3:30:00 PM");
    assert_eq!(format::time(t(15, 30), TimeFormat::H24, true), "15:30:00");
}

#[test]
fn offset_difference_and_flag_text() {
    assert_eq!(format::utc_offset(19_800), "UTC+05:30");
    assert_eq!(format::utc_offset(-12_600), "UTC−03:30");
    assert_eq!(format::utc_offset(0), "UTC");
    assert_eq!(format::difference(0), "Same time");
    assert_eq!(format::difference(-5 * 3600), "−5h");
    assert_eq!(format::difference(20_700), "+5h 45m");
    assert_eq!(format::difference(1800), "+30m");
    assert_eq!(format::flag("LK").as_deref(), Some("🇱🇰"));
    assert_eq!(format::flag("lk"), None);
    assert_eq!(format::flag("L"), None);
}

#[test]
fn menu_bar_text_follows_settings() {
    let s = ZoneService::default();
    let at = utc(2026, 7, 1, 10, 0);
    let mut config = Config::defaults("Asia/Colombo");
    assert_eq!(format::menu_bar(&config, &s, at).unwrap(), "🇬🇧 London 11:00 | 🇺🇸 New York 06:00");
    config.settings.show_flags = false;
    config.settings.label_style = LabelStyle::Short;
    config.settings.separator = Separator::Dot;
    config.settings.time_format = TimeFormat::H12;
    config.settings.show_offset = true;
    config.settings.show_date = true;
    assert_eq!(
        format::menu_bar(&config, &s, at).unwrap(),
        "LON Wed 1 Jul 11:00 AM UTC+01:00 · NY Wed 1 Jul 6:00 AM UTC−04:00"
    );
    config.clocks.iter_mut().for_each(|c| c.in_menu_bar = false);
    assert_eq!(format::menu_bar(&config, &s, at), None);
}

#[test]
fn timers_line_up_with_the_next_visible_change() {
    let at = utc(2026, 1, 1, 10, 0) + chrono::TimeDelta::milliseconds(12_345);
    assert_eq!(until_next_change(at, false), Duration::from_millis(47_655));
    assert_eq!(until_next_change(at, true), Duration::from_millis(655));
    // Exactly on a boundary waits a full period instead of spinning.
    assert_eq!(until_next_change(utc(2026, 1, 1, 10, 0), false), Duration::from_secs(60));
}

#[test]
fn sleeping_stops_the_timer_and_waking_redraws_at_once() {
    let mut ticker = Ticker::default();
    let before = utc(2026, 3, 8, 6, 30);
    assert!(ticker.handle(Event::Timer, before, false).next_timer.is_some());

    let asleep = ticker.handle(Event::Sleep, before, true);
    assert_eq!((asleep.redraw, asleep.next_timer), (false, None));
    // Stray events during sleep do not restart it.
    for event in [Event::Timer, Event::ClockChanged] {
        let r = ticker.handle(event, before, true);
        assert_eq!((r.redraw, r.next_timer), (false, None));
    }

    // Wake eight hours later, after a DST change, 20 s into a minute.
    let after = before + chrono::TimeDelta::seconds(8 * 3600 + 20);
    let awake = ticker.handle(Event::Wake, after, false);
    assert!(awake.redraw);
    assert_eq!(awake.next_timer, Some(Duration::from_secs(40)));
    let ny = zone(&ZoneService::default(), "America/New_York");
    assert_eq!(ny.to_local(after).format("%H:%M").to_string(), "10:30");
}

#[test]
fn using_the_app_counts_as_awake() {
    let mut ticker = Ticker::default();
    let now = utc(2026, 1, 1, 10, 0);
    ticker.handle(Event::Sleep, now, false);
    let response = ticker.handle(Event::ViewChanged, now, false);
    assert!(response.redraw && response.next_timer.is_some());
}
