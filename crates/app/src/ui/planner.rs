//! Meeting planner: reference zone, date and time, and the timeline.

use std::cell::RefCell;
use std::rc::Rc;

use chrono::{DateTime, Utc};
use noonline_core::places;
use objc2::rc::Retained;
use objc2_app_kit::*;
use objc2_foundation::NSSize;

use super::hours_editor::{set_hour_format, set_wall_clock, wall_clock, wall_clock_picker};
use super::timeline::{AXIS_HEIGHT, Plan, ROW_HEIGHT, Timeline};
use super::widgets::*;
use crate::app::App;
use crate::platform::action::on_use;

/// Rows visible before the timeline scrolls.
const VISIBLE_ROWS: usize = 7;

pub struct Planner {
    pub view: Retained<NSStackView>,
    pub timeline: Retained<Timeline>,
    /// Two pickers, so that the date keeps the order of the user's region while
    /// the time follows the app's 12/24-hour setting.
    date: Retained<NSDatePicker>,
    time: Retained<NSDatePicker>,
    pub now: Retained<NSButton>,
    pub scroll: Retained<NSScrollView>,
    scroll_height: Retained<NSLayoutConstraint>,
    reference: Retained<NSPopUpButton>,
    /// Zones behind the entries of `reference`.
    zones: Rc<RefCell<Vec<String>>>,
    summary: Retained<NSTextField>,
    summary_icon: Retained<NSImageView>,
}

impl Planner {
    pub fn new(app: &Rc<App>, width: f64) -> Planner {
        let mtm = app.mtm;
        let inner = width - 2.0 * MARGIN;

        let zones: Rc<RefCell<Vec<String>>> = Rc::default();
        let reference = popup([], "Reference time zone", mtm);
        {
            let (app, zones) = (app.clone(), zones.clone());
            on_use(&reference, move |popup: &NSPopUpButton| {
                let index = usize::try_from(popup.indexOfSelectedItem()).ok();
                let zone = index.and_then(|i| zones.borrow().get(i).cloned());
                if let Some(zone) = zone {
                    app.set_reference_zone(&zone);
                }
            });
        }
        let date = wall_clock_picker(NSDatePickerElementFlags::YearMonthDay, "Meeting date", mtm);
        let time = wall_clock_picker(NSDatePickerElementFlags::HourMinute, "Meeting time", mtm);
        for picker in [&date, &time] {
            let app = app.clone();
            // Each picker holds the full date and time; it only edits its part.
            on_use(picker, move |picker: &NSDatePicker| {
                if let Some(local) = wall_clock(picker) {
                    let zone = app.zones.get_or_utc(&app.reference_zone());
                    app.plan(Some(zone.to_utc(local)));
                }
            });
        }
        let now = {
            let app = app.clone();
            button("Now", mtm, move || app.plan(None))
        };
        now.setToolTip(Some(&s("Reset to the current time")));
        let controls = row(&[&reference, &spacer(mtm), &date, &time, &now], mtm);
        fix_width(&controls, inner);
        reference.setContentCompressionResistancePriority_forOrientation(
            200.0,
            NSLayoutConstraintOrientation::Horizontal,
        );

        let timeline = {
            let app = app.clone();
            Timeline::new(mtm, move |at| app.plan(Some(at)))
        };
        timeline.setFrameSize(NSSize::new(width, AXIS_HEIGHT));
        let scroll = scroll(&timeline, mtm);
        fix_width(&scroll, width);
        let scroll_height = scroll.heightAnchor().constraintEqualToConstant(AXIS_HEIGHT);
        scroll_height.setActive(true);

        let summary_icon = NSImageView::new(mtm);
        let summary = secondary("", mtm);
        let availability = row(&[&summary_icon, &summary, &spacer(mtm)], mtm);
        fix_width(&availability, inner);
        let copy = {
            let app = app.clone();
            button("Copy Times", mtm, move || app.copy_schedule())
        };
        copy.setToolTip(Some(&s("Copy the meeting time in every location")));
        let footer = row(&[&legend(mtm), &spacer(mtm), &copy], mtm);
        fix_width(&footer, inner);

        let view = column(&[&controls, &scroll, &availability, &footer], 10.0, mtm);
        view.setAlignment(NSLayoutAttribute::CenterX);
        insets(&view, 12.0, 0.0);
        fix_width(&view, width);

        let planner = Planner {
            view,
            timeline,
            date,
            time,
            now,
            scroll,
            scroll_height,
            reference,
            zones,
            summary,
            summary_icon,
        };
        planner.reload(app);
        planner
    }

    /// Rebuilds the reference list after the configuration changed.
    pub fn reload(&self, app: &Rc<App>) {
        let config = app.config();
        set_hour_format(&self.time, config.settings.time_format);
        let home = app.home().id().to_owned();
        let mut zones = vec![home.clone()];
        let mut titles = vec![format!("{} (local)", places::for_zone(&home).city)];
        for clock in config.ordered_clocks() {
            if !zones.contains(&clock.zone) {
                zones.push(clock.zone.clone());
                titles.push(clock.name.clone());
            }
        }
        set_popup_titles(&self.reference, titles.iter().map(String::as_str));
        self.zones.replace(zones);
        self.update(app, Utc::now());
    }

    pub fn update(&self, app: &Rc<App>, now: DateTime<Utc>) {
        let reference = app.reference_zone();
        let position = self.zones.borrow().iter().position(|z| *z == reference);
        let Some(position) = position else {
            // The Mac moved to another zone while this view existed.
            if self.zones.borrow().first().map(String::as_str) != Some(app.home().id()) {
                self.reload(app);
            }
            return;
        };
        self.reference.selectItemAtIndex(position as isize);

        let at = if app.is_following_now() { now } else { app.planned_time() };
        let local = app.zones.get_or_utc(&reference).to_local(at);
        set_wall_clock(&self.date, local);
        set_wall_clock(&self.time, local);
        self.now.setEnabled(!app.is_following_now());

        let plan = Plan::new(app.config(), &app.zones, &reference, at, now);
        self.show_summary(&plan);
        let rows = plan.row_count();
        let height = |rows: usize| AXIS_HEIGHT + rows as f64 * ROW_HEIGHT;
        self.scroll_height.setConstant(height(rows.min(VISIBLE_ROWS)));
        self.timeline.setFrameSize(NSSize::new(self.timeline.frame().size.width, height(rows)));
        self.timeline.show(plan);
    }

    fn show_summary(&self, plan: &Plan) {
        let best = &plan.best;
        let spans: Vec<String> = best
            .spans
            .iter()
            .map(|s| format!("{}–{}", plan.reference_time(s.start), plan.reference_time(s.end)))
            .collect();
        let times = spans.join(", ");
        let (icon, color, text) = if best.is_full() {
            ("checkmark.circle.fill", NSColor::systemGreenColor(), format!("Everyone is working {times}"))
        } else if best.working > 1 {
            let text = format!("Best overlap: {} of {} working {times}", best.working, best.total);
            ("circle.lefthalf.filled", NSColor::systemOrangeColor(), text)
        } else {
            (
                "exclamationmark.circle",
                NSColor::secondaryLabelColor(),
                "Working hours do not overlap on this day".into(),
            )
        };
        self.summary_icon.setImage(symbol(icon, "").as_deref());
        self.summary_icon.setContentTintColor(Some(&color));
        set_text(&self.summary, &text);
        self.summary.setToolTip(Some(&s(&text)));
    }
}

fn legend(mtm: objc2::MainThreadMarker) -> Retained<NSStackView> {
    let entry = |color: &NSColor, alpha: f64, name: &str| {
        let swatch = NSBox::new(mtm);
        swatch.setBoxType(NSBoxType::Custom);
        swatch.setBorderWidth(0.0);
        swatch.setCornerRadius(2.0);
        swatch.setFillColor(&color.colorWithAlphaComponent(alpha));
        fix_width(&swatch, 10.0);
        fix_height(&swatch, 10.0);
        let entry = row(&[&swatch, &secondary(name, mtm)], mtm);
        entry.setSpacing(4.0);
        entry
    };
    let legend = row(
        &[
            &entry(&NSColor::controlAccentColor(), 1.0, "Working"),
            &entry(&NSColor::systemYellowColor(), 0.5, "Day"),
            &entry(&NSColor::systemIndigoColor(), 0.45, "Night"),
            &entry(&NSColor::systemGreenColor(), 0.3, "Best overlap"),
            &entry(&NSColor::systemRedColor(), 1.0, "Now"),
        ],
        mtm,
    );
    legend.setSpacing(12.0);
    legend
}
