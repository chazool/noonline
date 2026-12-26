//! Controls for a working-hours range and its days, plus date pickers that
//! show plain wall-clock values.

use std::rc::Rc;

use chrono::{DateTime, NaiveDateTime, NaiveTime, TimeDelta, Timelike};
use noonline_core::config::{TimeFormat, WorkingHours};
use objc2::MainThreadMarker;
use objc2::rc::Retained;
use objc2_app_kit::*;
use objc2_foundation::{NSDate, NSLocale, NSTimeZone};

use super::widgets::*;
use crate::platform::{action::on_action, force_hour_format};

/// A date picker in GMT. Noonline does its own zone conversion, so the picker
/// only ever holds the wall-clock time that is on screen.
pub fn wall_clock_picker(
    elements: NSDatePickerElementFlags,
    description: &str,
    mtm: MainThreadMarker,
) -> Retained<NSDatePicker> {
    let picker = NSDatePicker::new(mtm);
    picker.setDatePickerStyle(NSDatePickerStyle::TextFieldAndStepper);
    picker.setDatePickerElements(elements);
    picker.setTimeZone(Some(&NSTimeZone::timeZoneForSecondsFromGMT(0)));
    picker.setAccessibilityLabel(Some(&s(description)));
    picker
}

pub fn set_wall_clock(picker: &NSDatePicker, local: NaiveDateTime) {
    let local = local.with_second(0).and_then(|l| l.with_nanosecond(0)).unwrap_or(local);
    // Setting an equal value would still cancel half-typed input.
    if wall_clock(picker) != Some(local) {
        let seconds = local.and_utc().timestamp() as f64;
        picker.setDateValue(&NSDate::dateWithTimeIntervalSince1970(seconds));
    }
}

pub fn wall_clock(picker: &NSDatePicker) -> Option<NaiveDateTime> {
    let seconds = picker.dateValue().timeIntervalSince1970().floor();
    DateTime::from_timestamp(seconds as i64, 0).map(|d| d.naive_utc())
}

/// Makes a time-only picker follow the app's 12/24-hour choice. A picker takes
/// its hour style from its locale, unless System Settings forces one; see
/// [`force_hour_format`].
pub fn set_hour_format(picker: &NSDatePicker, format: TimeFormat) {
    force_hour_format(format);
    let locale = match format {
        TimeFormat::H12 => "en_US",
        TimeFormat::H24 => "en_GB",
    };
    picker.setLocale(Some(&NSLocale::localeWithLocaleIdentifier(&s(locale))));
}

pub struct HoursEditor {
    pub view: Retained<NSStackView>,
    start: Retained<NSDatePicker>,
    end: Retained<NSDatePicker>,
    days: Retained<NSSegmentedControl>,
}

impl HoursEditor {
    pub fn new(mtm: MainThreadMarker) -> HoursEditor {
        let time = NSDatePickerElementFlags::HourMinute;
        let start = wall_clock_picker(time, "Working hours start", mtm);
        let end = wall_clock_picker(time, "Working hours end", mtm);
        let days = segmented(&["M", "T", "W", "T", "F", "S", "S"], NSSegmentSwitchTracking::SelectAny, mtm);
        let names = ["Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday", "Sunday"];
        for (i, name) in names.iter().enumerate() {
            days.setToolTip_forSegment(Some(&s(name)), i as isize);
            days.setWidth_forSegment(28.0, i as isize);
        }
        days.setAccessibilityLabel(Some(&s("Working days, Monday to Sunday")));
        let times = row(&[&start, &label("to", mtm), &end], mtm);
        let view = column(&[&times, &days], GAP, mtm);
        HoursEditor { view, start, end, days }
    }

    pub fn set(&self, hours: WorkingHours, format: TimeFormat) {
        for (picker, minutes) in [(&self.start, hours.start), (&self.end, hours.end)] {
            set_hour_format(picker, format);
            let day = DateTime::UNIX_EPOCH.date_naive().and_time(NaiveTime::MIN);
            set_wall_clock(picker, day + TimeDelta::minutes(minutes.into()));
        }
        for (i, on) in hours.days.iter().enumerate() {
            self.days.setSelected_forSegment(*on, i as isize);
        }
    }

    pub fn get(&self) -> WorkingHours {
        let minutes = |picker| wall_clock(picker).map_or(0, |t| (t.hour() * 60 + t.minute()) as u16);
        WorkingHours {
            start: minutes(&self.start),
            end: minutes(&self.end),
            days: std::array::from_fn(|i| self.days.isSelectedForSegment(i as isize)),
        }
    }

    pub fn set_enabled(&self, enabled: bool) {
        self.start.setEnabled(enabled);
        self.end.setEnabled(enabled);
        self.days.setEnabled(enabled);
    }

    pub fn on_change(&self, action: impl Fn() + 'static) {
        let action = Rc::new(action);
        for control in [&**self.start as &NSControl, &**self.end, &**self.days] {
            let action = action.clone();
            on_action(control, move || action());
        }
    }
}
