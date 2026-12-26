//! Meeting planning: working hours, overlaps and the 24-hour timeline.

use chrono::{DateTime, Datelike, Days, NaiveDate, NaiveDateTime, NaiveTime, TimeDelta, Timelike, Utc};

use crate::clock::{DAY_END_HOUR, DAY_START_HOUR};
use crate::config::{Clock, Config, TimeFormat, WorkingHours};
use crate::format;
use crate::zone::{Zone, ZoneService};

/// Local hours when a meeting would be inconvenient.
const SLEEP_START_HOUR: u32 = 22;
const SLEEP_END_HOUR: u32 = 7;
/// The planner moves in steps of this many minutes.
pub const STEP_MINUTES: i64 = 15;

/// A half-open span of time.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Span {
    pub start: DateTime<Utc>,
    pub end: DateTime<Utc>,
}

impl Span {
    pub fn contains(&self, at: DateTime<Utc>) -> bool {
        self.start <= at && at < self.end
    }

    /// Position of an instant, 0.0 at the start and 1.0 at the end.
    pub fn fraction(&self, at: DateTime<Utc>) -> f64 {
        (at - self.start).num_milliseconds() as f64 / (self.end - self.start).num_milliseconds() as f64
    }

    /// The instant at a position, rounded to the planner's step.
    pub fn at_fraction(&self, fraction: f64) -> DateTime<Utc> {
        let minutes = (self.end - self.start).num_minutes() as f64 * fraction.clamp(0.0, 1.0);
        let steps = (minutes / STEP_MINUTES as f64).round() as i64;
        let last = self.end - TimeDelta::minutes(STEP_MINUTES);
        (self.start + TimeDelta::minutes(steps * STEP_MINUTES)).min(last)
    }

    fn clip(self, to: Span) -> Option<Span> {
        let span = Span { start: self.start.max(to.start), end: self.end.min(to.end) };
        (span.start < span.end).then_some(span)
    }
}

/// How suitable a moment is for someone in a location.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Suitability {
    Working,
    /// Awake, but outside working hours.
    OffHours,
    /// Not a working day.
    DayOff,
    /// Between 22:00 and 07:00 and not working.
    Night,
}

impl Suitability {
    pub fn label(self) -> &'static str {
        match self {
            Self::Working => "Working hours",
            Self::OffHours => "Outside working hours",
            Self::DayOff => "Day off",
            Self::Night => "Inconvenient — night",
        }
    }
}

/// One location in the plan.
pub struct Location {
    pub name: String,
    pub country: Option<String>,
    pub zone: Zone,
    pub hours: WorkingHours,
}

impl Location {
    pub fn suitability(&self, at: DateTime<Utc>) -> Suitability {
        let around = Span { start: at, end: at + TimeDelta::seconds(1) };
        if !working_spans(&self.zone, self.hours, around).is_empty() {
            return Suitability::Working;
        }
        let local = self.zone.to_local(at);
        if !(SLEEP_END_HOUR..SLEEP_START_HOUR).contains(&local.hour()) {
            Suitability::Night
        } else if !self.hours.works_on(local.weekday()) {
            Suitability::DayOff
        } else {
            Suitability::OffHours
        }
    }
}

/// When the most locations are at work.
#[derive(Debug, PartialEq, Eq)]
pub struct Availability {
    pub spans: Vec<Span>,
    /// Locations working during `spans`.
    pub working: usize,
    pub total: usize,
}

impl Availability {
    pub fn is_full(&self) -> bool {
        self.total > 0 && self.working == self.total
    }
}

/// The midnight-to-midnight day containing `at`, in the reference zone. It is
/// 23 or 25 hours long when the clocks change.
pub fn day_span(reference: &Zone, at: DateTime<Utc>) -> Span {
    let date = reference.to_local(at).date();
    Span {
        start: reference.to_utc(date.and_time(NaiveTime::MIN)),
        end: reference.to_utc((date + Days::new(1)).and_time(NaiveTime::MIN)),
    }
}

/// Local dates that could affect a span, including shifts from the day before.
fn dates(zone: &Zone, span: Span) -> impl Iterator<Item = NaiveDate> {
    let last = zone.to_local(span.end).date();
    (zone.to_local(span.start).date() - Days::new(1)).iter_days().take_while(move |d| *d <= last)
}

/// Spans between two times of day, repeated for each local date.
fn daily_spans(
    zone: &Zone,
    within: Span,
    start: u32,
    end: u32,
    include: impl Fn(NaiveDate) -> bool,
) -> Vec<Span> {
    let at = |date: NaiveDate, minute: u32| -> NaiveDateTime {
        date.and_time(NaiveTime::MIN) + TimeDelta::minutes(minute.into())
    };
    dates(zone, within)
        .filter(|d| include(*d))
        .filter_map(|date| {
            let end_date = if end <= start { date + Days::new(1) } else { date };
            Span { start: zone.to_utc(at(date, start)), end: zone.to_utc(at(end_date, end)) }.clip(within)
        })
        .collect()
}

pub fn working_spans(zone: &Zone, hours: WorkingHours, within: Span) -> Vec<Span> {
    daily_spans(zone, within, hours.start.into(), hours.end.into(), |d| hours.works_on(d.weekday()))
}

pub fn daylight_spans(zone: &Zone, within: Span) -> Vec<Span> {
    daily_spans(zone, within, DAY_START_HOUR * 60, DAY_END_HOUR * 60, |_| true)
}

/// Local midnights strictly inside a span, with the date that begins.
pub fn date_boundaries(zone: &Zone, within: Span) -> Vec<(DateTime<Utc>, NaiveDate)> {
    dates(zone, within)
        .map(|d| (zone.to_utc(d.and_time(NaiveTime::MIN)), d))
        .filter(|(at, _)| within.start < *at && *at < within.end)
        .collect()
}

pub fn availability(locations: &[Location], within: Span) -> Availability {
    let working: Vec<Vec<Span>> = locations.iter().map(|l| working_spans(&l.zone, l.hours, within)).collect();
    let mut edges: Vec<DateTime<Utc>> = working.iter().flatten().flat_map(|s| [s.start, s.end]).collect();
    edges.sort();
    edges.dedup();

    let mut best = Availability { spans: Vec::new(), working: 0, total: locations.len() };
    for pair in edges.windows(2) {
        let span = Span { start: pair[0], end: pair[1] };
        let count = working.iter().filter(|s| s.iter().any(|s| s.contains(span.start))).count();
        if count == 0 || count < best.working {
            continue;
        }
        if count > best.working {
            best.working = count;
            best.spans.clear();
        }
        match best.spans.last_mut() {
            Some(last) if last.end == span.start => last.end = span.end,
            _ => best.spans.push(span),
        }
    }
    best
}

/// Every configured clock, preceded by the reference zone if none covers it.
pub fn locations(config: &Config, zones: &ZoneService, reference: &str) -> Vec<Location> {
    let location = |clock: &Clock| Location {
        name: clock.name.clone(),
        country: clock.country.clone(),
        zone: zones.get_or_utc(&clock.zone),
        hours: config.hours_for(clock),
    };
    let mut list: Vec<Location> = config.ordered_clocks().map(location).collect();
    if !config.clocks.iter().any(|c| c.zone == reference) {
        let place = crate::places::for_zone(reference);
        list.insert(
            0,
            Location {
                name: place.city,
                country: place.country_code.map(Into::into),
                zone: zones.get_or_utc(reference),
                hours: config.settings.working_hours,
            },
        );
    }
    list
}

/// Plain-text schedule for the clipboard.
pub fn schedule_text(locations: &[Location], at: DateTime<Utc>, time_format: TimeFormat) -> String {
    let mut lines = vec!["Meeting time".to_owned()];
    for location in locations {
        let local = location.zone.to_local(at);
        lines.push(format!(
            "{}: {}, {} ({}) — {}",
            location.name,
            format::time(local, time_format, false),
            format::date(local.date()),
            format::utc_offset(location.zone.offset_at(at).seconds),
            location.suitability(at).label(),
        ));
    }
    lines.join("\n")
}
