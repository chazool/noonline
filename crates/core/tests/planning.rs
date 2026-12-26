//! Working-hour overlaps, suitability and the timeline.

use chrono::{DateTime, TimeDelta, TimeZone, Utc};
use noonline_core::config::{Config, TimeFormat, WorkingHours};
use noonline_core::places;
use noonline_core::planner::*;
use noonline_core::zone::ZoneService;

fn utc(y: i32, m: u32, d: u32, h: u32, min: u32) -> DateTime<Utc> {
    Utc.with_ymd_and_hms(y, m, d, h, min, 0).unwrap()
}

fn config(zones: &[&str]) -> Config {
    let mut config = Config::defaults("UTC");
    config.clocks.clear();
    for zone in zones {
        config.add(places::for_zone(zone), false).unwrap();
    }
    config
}

fn plan(zones: &[&str]) -> (ZoneService, Vec<Location>) {
    let service = ZoneService::default();
    let list = locations(&config(zones), &service, zones[0]);
    (service, list)
}

#[test]
fn full_overlap() {
    let (s, list) = plan(&["Europe/London", "America/New_York"]);
    // Wednesday 1 July 2026: London works 08–16 UTC, New York 13–21 UTC.
    let day = day_span(&s.get("Europe/London").unwrap(), utc(2026, 7, 1, 12, 0));
    let result = availability(&list, day);
    assert!(result.is_full());
    assert_eq!(result.spans, [Span { start: utc(2026, 7, 1, 13, 0), end: utc(2026, 7, 1, 16, 0) }]);
}

#[test]
fn overlap_shrinks_between_the_two_dst_changes() {
    // 8–29 March 2026: New York has changed its clocks, London has not.
    let (s, list) = plan(&["Europe/London", "America/New_York"]);
    let day = day_span(&s.get("Europe/London").unwrap(), utc(2026, 3, 18, 12, 0));
    let result = availability(&list, day);
    assert_eq!(result.spans, [Span { start: utc(2026, 3, 18, 13, 0), end: utc(2026, 3, 18, 17, 0) }]);
}

#[test]
fn best_partial_overlap_when_not_everyone_is_working() {
    let (s, list) = plan(&["Europe/London", "America/Los_Angeles", "Europe/Paris"]);
    let day = day_span(&s.get("Europe/London").unwrap(), utc(2026, 7, 1, 12, 0));
    let result = availability(&list, day);
    assert_eq!((result.working, result.total, result.is_full()), (2, 3, false));
    assert_eq!(result.spans, [Span { start: utc(2026, 7, 1, 8, 0), end: utc(2026, 7, 1, 15, 0) }]);
}

#[test]
fn weekends_and_custom_days() {
    let service = ZoneService::default();
    let mut config = config(&["Asia/Riyadh", "Europe/London"]);
    let sunday_to_thursday =
        WorkingHours { days: [true, true, true, true, false, false, true], ..WorkingHours::default() };
    config.clocks[0].working_hours = Some(sunday_to_thursday);
    let list = locations(&config, &service, "Asia/Riyadh");
    let sunday = utc(2026, 7, 5, 9, 0);
    assert_eq!(list[0].suitability(sunday), Suitability::Working);
    assert_eq!(list[1].suitability(sunday), Suitability::DayOff);
    let nobody = availability(&list[1..], day_span(&list[1].zone, sunday));
    assert_eq!((nobody.working, nobody.spans.len()), (0, 0));
}

#[test]
fn suitability_through_a_day() {
    let (_, list) = plan(&["UTC"]);
    let at = |h, m| list[0].suitability(utc(2026, 7, 1, h, m));
    assert_eq!(at(6, 59), Suitability::Night);
    assert_eq!(at(7, 0), Suitability::OffHours);
    assert_eq!(at(9, 0), Suitability::Working);
    assert_eq!(at(16, 59), Suitability::Working);
    assert_eq!(at(17, 0), Suitability::OffHours);
    assert_eq!(at(22, 0), Suitability::Night);
}

#[test]
fn night_shift_belongs_to_the_day_it_starts() {
    let service = ZoneService::default();
    let zone = service.get("UTC").unwrap();
    let friday_only =
        WorkingHours { start: 22 * 60, end: 6 * 60, days: [false, false, false, false, true, false, false] };
    // Saturday 4 July 2026 sees the tail of Friday's shift.
    let saturday = day_span(&zone, utc(2026, 7, 4, 12, 0));
    assert_eq!(
        working_spans(&zone, friday_only, saturday),
        [Span { start: utc(2026, 7, 4, 0, 0), end: utc(2026, 7, 4, 6, 0) }]
    );
}

#[test]
fn days_are_23_or_25_hours_when_clocks_change() {
    let service = ZoneService::default();
    let ny = service.get("America/New_York").unwrap();
    let hours = |at| {
        let day = day_span(&ny, at);
        (day.end - day.start).num_hours()
    };
    assert_eq!(hours(utc(2026, 3, 8, 12, 0)), 23);
    assert_eq!(hours(utc(2026, 11, 1, 12, 0)), 25);
    assert_eq!(hours(utc(2026, 6, 1, 12, 0)), 24);
}

#[test]
fn timeline_positions_snap_and_stay_in_range() {
    let service = ZoneService::default();
    let day = day_span(&service.get("Asia/Colombo").unwrap(), utc(2026, 7, 1, 12, 0));
    assert_eq!(day.at_fraction(0.0), day.start);
    assert_eq!(day.at_fraction(-3.0), day.start);
    assert_eq!(day.at_fraction(0.5), day.start + TimeDelta::hours(12));
    assert_eq!(day.at_fraction(0.503), day.start + TimeDelta::hours(12));
    assert!(day.contains(day.at_fraction(1.0)));
    assert!((day.fraction(day.at_fraction(0.25)) - 0.25).abs() < 1e-9);
}

#[test]
fn date_boundary_appears_where_the_date_changes() {
    let service = ZoneService::default();
    let day = day_span(&service.get("UTC").unwrap(), utc(2026, 7, 1, 12, 0));
    let tokyo = service.get("Asia/Tokyo").unwrap();
    let found = date_boundaries(&tokyo, day);
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].0, utc(2026, 7, 1, 15, 0));
    assert_eq!(found[0].1.to_string(), "2026-07-02");
    assert!(date_boundaries(&service.get("UTC").unwrap(), day).is_empty());
}

#[test]
fn reference_zone_is_listed_once() {
    let service = ZoneService::default();
    let config = config(&["Europe/London"]);
    assert_eq!(locations(&config, &service, "Europe/London").len(), 1);
    let with_reference = locations(&config, &service, "Asia/Colombo");
    assert_eq!(with_reference.len(), 2);
    assert_eq!(with_reference[0].name, "Colombo");
}

#[test]
fn schedule_text_is_readable() {
    let (_, list) = plan(&["Asia/Colombo", "America/Toronto"]);
    assert_eq!(
        schedule_text(&list, utc(2026, 7, 1, 10, 0), TimeFormat::H24),
        "Meeting time\n\
         Colombo: 15:30, Wed 1 Jul (UTC+05:30) — Working hours\n\
         Toronto: 06:00, Wed 1 Jul (UTC−04:00) — Inconvenient — night"
    );
}
