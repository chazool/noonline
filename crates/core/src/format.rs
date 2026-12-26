//! Text for clocks. Pure functions so every format can be tested.

use chrono::{DateTime, NaiveDate, NaiveDateTime, Timelike, Utc};

use crate::clock::Reading;
use crate::config::{Clock, Config, LabelStyle, TimeFormat};
use crate::zone::ZoneService;

pub fn time(local: NaiveDateTime, format: TimeFormat, seconds: bool) -> String {
    let (h, m, s) = (local.hour(), local.minute(), local.second());
    let seconds = if seconds { format!(":{s:02}") } else { String::new() };
    match format {
        TimeFormat::H24 => format!("{h:02}:{m:02}{seconds}"),
        TimeFormat::H12 => {
            let (pm, hour) = local.hour12();
            format!("{hour}:{m:02}{seconds} {}", if pm { "PM" } else { "AM" })
        }
    }
}

/// `Fri 25 Dec`
pub fn date(date: NaiveDate) -> String {
    date.format("%a %-d %b").to_string()
}

/// `Friday 25 December 2026`
pub fn long_date(date: NaiveDate) -> String {
    date.format("%A %-d %B %Y").to_string()
}

/// `UTC+05:30`, or `UTC` for zero.
pub fn utc_offset(seconds: i32) -> String {
    if seconds == 0 {
        return "UTC".into();
    }
    let sign = if seconds < 0 { '−' } else { '+' };
    let minutes = seconds.abs() / 60;
    format!("UTC{sign}{:02}:{:02}", minutes / 60, minutes % 60)
}

/// `+3h 30m`, `−5h`, or `Same time`.
pub fn difference(seconds: i32) -> String {
    let minutes = seconds.abs() / 60;
    let sign = if seconds < 0 { '−' } else { '+' };
    match (minutes / 60, minutes % 60) {
        (0, 0) => "Same time".into(),
        (0, m) => format!("{sign}{m}m"),
        (h, 0) => format!("{sign}{h}h"),
        (h, m) => format!("{sign}{h}h {m}m"),
    }
}

/// `Yesterday` / `Tomorrow` relative to home, or `None` for the same day.
pub fn day_shift(days: i64) -> Option<&'static str> {
    match days {
        0 => None,
        d if d < 0 => Some("Yesterday"),
        _ => Some("Tomorrow"),
    }
}

/// Emoji flag for an ISO 3166 code such as `LK`.
pub fn flag(country_code: &str) -> Option<String> {
    let code = country_code.as_bytes();
    if code.len() != 2 || !code.iter().all(u8::is_ascii_uppercase) {
        return None;
    }
    code.iter().map(|b| char::from_u32(0x1F1E6 + u32::from(b - b'A'))).collect()
}

/// The menu bar text, or `None` when no clock is chosen for the menu bar.
pub fn menu_bar(config: &Config, zones: &ZoneService, at: DateTime<Utc>) -> Option<String> {
    let parts: Vec<String> = config
        .ordered_clocks()
        .filter(|c| c.in_menu_bar)
        .map(|c| menu_bar_clock(c, config, zones, at))
        .collect();
    (!parts.is_empty()).then(|| parts.join(config.settings.separator.text()))
}

fn menu_bar_clock(clock: &Clock, config: &Config, zones: &ZoneService, at: DateTime<Utc>) -> String {
    let settings = &config.settings;
    let zone = zones.get_or_utc(&clock.zone);
    let local = zone.to_local(at);
    let mut parts = Vec::new();
    if settings.show_flags {
        parts.extend(clock.country.as_deref().and_then(flag));
    }
    match settings.label_style {
        LabelStyle::Name => parts.push(clock.name.clone()),
        LabelStyle::Short => parts.push(clock.short_label.clone()),
        LabelStyle::None => {}
    }
    if settings.show_date {
        parts.push(date(local.date()));
    }
    parts.push(time(local, settings.time_format, settings.show_seconds));
    if settings.show_offset {
        parts.push(utc_offset(zone.offset_at(at).seconds));
    }
    parts.join(" ")
}

/// One line for the clipboard: `Colombo: 15:30, Fri 25 Dec (UTC+05:30)`.
pub fn clipboard_line(clock: &Clock, reading: &Reading, format: TimeFormat) -> String {
    format!(
        "{}: {}, {} ({})",
        clock.name,
        time(reading.local, format, false),
        date(reading.local.date()),
        utc_offset(reading.offset_seconds)
    )
}
