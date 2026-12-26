//! The interactive 24-hour timeline.

use std::cell::RefCell;

use chrono::{DateTime, NaiveDate, TimeDelta, Utc};
use noonline_core::config::Config;
use noonline_core::format;
use noonline_core::planner::{self, Availability, STEP_MINUTES, Span, Suitability};
use noonline_core::zone::{Zone, ZoneService};
use objc2::rc::Retained;
use objc2::runtime::AnyObject;
use objc2::{DefinedClass, MainThreadMarker, MainThreadOnly, define_class, msg_send};
use objc2_app_kit::*;
use objc2_foundation::{NSAttributedString, NSDictionary, NSPoint, NSRect};

use super::widgets::{MARGIN, rect, s};

pub const ROW_HEIGHT: f64 = 48.0;
pub const AXIS_HEIGHT: f64 = 22.0;
const STRIP_TOP: f64 = 22.0;
const STRIP_HEIGHT: f64 = 14.0;

pub struct Plan {
    pub day: Span,
    pub at: DateTime<Utc>,
    pub now: DateTime<Utc>,
    pub best: Availability,
    reference: Zone,
    config: std::rc::Rc<Config>,
    rows: Vec<Row>,
}

struct Row {
    title: String,
    detail: String,
    suitability: Suitability,
    daylight: Vec<Span>,
    working: Vec<Span>,
    dates: Vec<(DateTime<Utc>, NaiveDate)>,
}

impl Plan {
    pub fn new(
        config: std::rc::Rc<Config>,
        zones: &ZoneService,
        reference: &str,
        at: DateTime<Utc>,
        now: DateTime<Utc>,
    ) -> Plan {
        let locations = planner::locations(&config, zones, reference);
        let reference = zones.get_or_utc(reference);
        let day = planner::day_span(&reference, at);
        let rows = locations
            .iter()
            .map(|l| {
                let local = l.zone.to_local(at);
                let flag = l.country.as_deref().filter(|_| config.settings.show_flags).and_then(format::flag);
                Row {
                    title: flag.map_or(l.name.clone(), |f| format!("{f} {}", l.name)),
                    detail: format!(
                        "{}  {}",
                        format::date(local.date()),
                        format::time(local, config.settings.time_format, false)
                    ),
                    suitability: l.suitability(at),
                    daylight: planner::daylight_spans(&l.zone, day),
                    working: planner::working_spans(&l.zone, l.hours, day),
                    dates: planner::date_boundaries(&l.zone, day),
                }
            })
            .collect();
        let best = planner::availability(&locations, day);
        Plan { day, at, now, best, reference, config, rows }
    }

    pub fn row_count(&self) -> usize {
        self.rows.len()
    }

    /// Wall-clock text in the reference zone.
    pub fn reference_time(&self, at: DateTime<Utc>) -> String {
        format::time(self.reference.to_local(at), self.config.settings.time_format, false)
    }

    fn spoken_value(&self) -> String {
        let rows = self.rows.iter().map(|r| format!("{}, {}, {}", r.title, r.detail, r.suitability.label()));
        rows.collect::<Vec<_>>().join("; ")
    }
}

pub struct Ivars {
    plan: RefCell<Option<Plan>>,
    on_move: Box<dyn Fn(DateTime<Utc>)>,
}

define_class!(
    // SAFETY: NSView allows subclassing, overridden methods call `super` where
    // AppKit expects it, and `Drop` is not implemented.
    #[unsafe(super(NSView))]
    #[thread_kind = MainThreadOnly]
    #[name = "NoonlineTimeline"]
    #[ivars = Ivars]
    pub struct Timeline;

    impl Timeline {
        #[unsafe(method(isFlipped))]
        fn is_flipped(&self) -> bool {
            true
        }

        #[unsafe(method(acceptsFirstResponder))]
        fn accepts_first_responder(&self) -> bool {
            true
        }

        #[unsafe(method(focusRingMaskBounds))]
        fn focus_ring_mask_bounds(&self) -> NSRect {
            self.bounds()
        }

        #[unsafe(method(drawFocusRingMask))]
        fn draw_focus_ring_mask(&self) {
            NSBezierPath::fillRect(self.bounds());
        }

        #[unsafe(method(drawRect:))]
        fn draw_rect(&self, _dirty: NSRect) {
            if let Some(plan) = &*self.ivars().plan.borrow() {
                self.draw(plan);
            }
        }

        #[unsafe(method(mouseDown:))]
        fn mouse_down(&self, event: &NSEvent) {
            if let Some(window) = self.window() {
                window.makeFirstResponder(Some(self));
            }
            self.move_to_event(event);
        }

        #[unsafe(method(mouseDragged:))]
        fn mouse_dragged(&self, event: &NSEvent) {
            self.move_to_event(event);
        }

        #[unsafe(method(keyDown:))]
        fn key_down(&self, event: &NSEvent) {
            let step = if event.modifierFlags().contains(NSEventModifierFlags::Shift) { 60 } else { STEP_MINUTES };
            match event.charactersIgnoringModifiers().map(|c| c.to_string()).as_deref() {
                Some("\u{F702}") => self.step(-step),
                Some("\u{F703}") => self.step(step),
                // SAFETY: forwarding the event unchanged.
                _ => unsafe { msg_send![super(self), keyDown: event] },
            }
        }

        #[unsafe(method(accessibilityPerformIncrement))]
        fn accessibility_increment(&self) -> bool {
            self.step(STEP_MINUTES);
            true
        }

        #[unsafe(method(accessibilityPerformDecrement))]
        fn accessibility_decrement(&self) -> bool {
            self.step(-STEP_MINUTES);
            true
        }
    }
);

impl Timeline {
    pub fn new(mtm: MainThreadMarker, on_move: impl Fn(DateTime<Utc>) + 'static) -> Retained<Self> {
        let this = Self::alloc(mtm).set_ivars(Ivars { plan: RefCell::new(None), on_move: Box::new(on_move) });
        // SAFETY: `init` is inherited from NSView.
        let this: Retained<Self> = unsafe { msg_send![super(this), init] };
        this.setAccessibilityElement(true);
        // SAFETY: reading an AppKit constant.
        this.setAccessibilityRole(Some(unsafe { NSAccessibilitySliderRole }));
        this.setAccessibilityLabel(Some(&s("Meeting time")));
        this.setAccessibilityHelp(Some(&s(
            "Use the left and right arrow keys to move by 15 minutes, or hold Shift for an hour.",
        )));
        this
    }

    pub fn show(&self, plan: Plan) {
        let value = format!("{}. {}", plan.reference_time(plan.at), plan.spoken_value());
        // SAFETY: a slider's value may be any object VoiceOver can speak.
        unsafe { self.setAccessibilityValue(Some(&s(&value))) };
        self.ivars().plan.replace(Some(plan));
        self.setNeedsDisplay(true);
    }

    /// Moves the chosen time; the start of the next day is the limit.
    pub fn step(&self, minutes: i64) {
        let at = self.ivars().plan.borrow().as_ref().map(|plan| {
            // Land on round steps even when starting from the current time.
            let step = STEP_MINUTES * 60;
            let seconds = plan.at.timestamp();
            let aligned =
                if minutes > 0 { seconds.div_euclid(step) } else { -(-seconds).div_euclid(step) } * step;
            DateTime::from_timestamp(aligned, 0).unwrap_or(plan.at) + TimeDelta::minutes(minutes)
        });
        // The borrow has ended, so the callback may replace the plan.
        if let Some(at) = at {
            (self.ivars().on_move)(at);
        }
    }

    pub fn move_to_fraction(&self, fraction: f64) {
        let at = self.ivars().plan.borrow().as_ref().map(|p| p.day.at_fraction(fraction));
        if let Some(at) = at {
            (self.ivars().on_move)(at);
        }
    }

    fn move_to_event(&self, event: &NSEvent) {
        let point = self.convertPoint_fromView(event.locationInWindow(), None);
        self.move_to_fraction((point.x - MARGIN) / self.track_width());
    }

    fn track_width(&self) -> f64 {
        self.bounds().size.width - 2.0 * MARGIN
    }

    fn draw(&self, plan: &Plan) {
        let width = self.track_width();
        let height = AXIS_HEIGHT + plan.rows.len() as f64 * ROW_HEIGHT;
        let x = |at| MARGIN + plan.day.fraction(at) * width;
        let band = |span: &Span, y: f64, h: f64| rect(x(span.start), y, x(span.end) - x(span.start), h);

        // Overlap column behind everything else.
        if plan.best.working > 1 {
            for span in &plan.best.spans {
                fill_rect(band(span, AXIS_HEIGHT, height - AXIS_HEIGHT), &NSColor::systemGreenColor(), 0.16);
            }
        }

        let handle = self.handle_rect(plan, x(plan.at));
        let small = NSFont::monospacedDigitSystemFontOfSize_weight(10.0, 0.0);
        for hour in (0..=24).step_by(6) {
            let local = plan.reference.to_local(plan.day.start).date().and_time(chrono::NaiveTime::MIN);
            let at =
                if hour == 24 { plan.day.end } else { plan.reference.to_utc(local + TimeDelta::hours(hour)) };
            let text = text(&format!("{:02}", hour % 24), &small, &NSColor::secondaryLabelColor());
            let size = text.size();
            let left = x(at) - size.width / 2.0;
            let is_covered = left < handle.max().x + 2.0 && handle.min().x - 2.0 < left + size.width;
            if !is_covered {
                text.drawAtPoint(NSPoint::new(left, 4.0));
            }
        }

        for (i, row) in plan.rows.iter().enumerate() {
            let top = AXIS_HEIGHT + i as f64 * ROW_HEIGHT;
            self.draw_row_text(row, top, width);

            let y = top + STRIP_TOP;
            NSGraphicsContext::saveGraphicsState_class();
            let track = rect(MARGIN, y, width, STRIP_HEIGHT);
            NSBezierPath::bezierPathWithRoundedRect_xRadius_yRadius(track, 4.0, 4.0).addClip();
            // An opaque base keeps the overlap column from tinting the strip.
            fill_rect(track, &NSColor::textBackgroundColor(), 1.0);
            fill_rect(track, &NSColor::systemIndigoColor(), 0.45);
            for span in &row.daylight {
                let area = band(span, y, STRIP_HEIGHT);
                // Clear the night colour first so that the two do not mix.
                fill_rect(area, &NSColor::textBackgroundColor(), 1.0);
                fill_rect(area, &NSColor::systemYellowColor(), 0.5);
            }
            for span in &row.working {
                fill_rect(band(span, y + 4.0, STRIP_HEIGHT - 8.0), &NSColor::controlAccentColor(), 1.0);
            }
            NSGraphicsContext::restoreGraphicsState_class();

            for (at, date) in &row.dates {
                fill_rect(rect(x(*at) - 0.5, y - 2.0, 1.0, STRIP_HEIGHT + 4.0), &NSColor::labelColor(), 0.8);
                let text = text(
                    &format::date(*date),
                    &NSFont::systemFontOfSize(9.0),
                    &NSColor::secondaryLabelColor(),
                );
                // Keep the date readable next to either end.
                let left = (x(*at) + 3.0).min(MARGIN + width - text.size().width);
                text.drawAtPoint(NSPoint::new(left, y + STRIP_HEIGHT));
            }
        }

        // Markers cross the strips only, so they never cover text.
        for i in 0..plan.rows.len() {
            let y = AXIS_HEIGHT + i as f64 * ROW_HEIGHT + STRIP_TOP - 2.0;
            if plan.day.contains(plan.now) {
                fill_rect(
                    rect(x(plan.now) - 1.0, y, 2.0, STRIP_HEIGHT + 4.0),
                    &NSColor::systemRedColor(),
                    1.0,
                );
            }
            fill_rect(rect(x(plan.at) - 1.0, y, 2.0, STRIP_HEIGHT + 4.0), &NSColor::labelColor(), 1.0);
        }
        self.draw_handle(plan, handle);
    }

    fn draw_row_text(&self, row: &Row, top: f64, width: f64) {
        // SAFETY: reading an AppKit constant.
        let semibold = unsafe { NSFontWeightSemibold };
        let title =
            text(&row.title, &NSFont::systemFontOfSize_weight(12.0, semibold), &NSColor::labelColor());
        let detail = text(
            &row.detail,
            &NSFont::monospacedDigitSystemFontOfSize_weight(12.0, 0.0),
            &NSColor::labelColor(),
        );
        // The words carry the meaning; the colour only adds emphasis.
        let color = match row.suitability {
            Suitability::Working => NSColor::systemGreenColor(),
            Suitability::Night => NSColor::systemRedColor(),
            Suitability::OffHours | Suitability::DayOff => NSColor::secondaryLabelColor(),
        };
        let status = text(row.suitability.label(), &NSFont::systemFontOfSize(11.0), &color);
        let right = MARGIN + width;
        let detail_x = right - detail.size().width;
        let status_x = detail_x - status.size().width - 10.0;
        detail.drawAtPoint(NSPoint::new(detail_x, top + 4.0));
        status.drawAtPoint(NSPoint::new(status_x, top + 5.0));
        title.drawWithRect_options_context(
            rect(MARGIN, top + 4.0, (status_x - MARGIN - 8.0).max(0.0), 16.0),
            NSStringDrawingOptions::UsesLineFragmentOrigin | NSStringDrawingOptions::TruncatesLastVisibleLine,
            None,
        );
    }

    /// The chosen time in a pill above the strips.
    fn draw_handle(&self, plan: &Plan, area: NSRect) {
        NSColor::labelColor().setFill();
        NSBezierPath::bezierPathWithRoundedRect_xRadius_yRadius(area, 8.5, 8.5).fill();
        let time = handle_text(plan);
        let size = time.size();
        time.drawAtPoint(NSPoint::new(area.mid().x - size.width / 2.0, area.mid().y - size.height / 2.0));
    }

    fn handle_rect(&self, plan: &Plan, x: f64) -> NSRect {
        let width = handle_text(plan).size().width + 12.0;
        let left = (x - width / 2.0).clamp(0.0, (self.bounds().size.width - width).max(0.0));
        rect(left, 2.0, width, 17.0)
    }
}

fn handle_text(plan: &Plan) -> Retained<NSAttributedString> {
    // SAFETY: reading an AppKit constant.
    let semibold = unsafe { NSFontWeightSemibold };
    let font = NSFont::monospacedDigitSystemFontOfSize_weight(11.0, semibold);
    text(&plan.reference_time(plan.at), &font, &NSColor::textBackgroundColor())
}

fn fill_rect(area: NSRect, color: &NSColor, alpha: f64) {
    color.colorWithAlphaComponent(alpha).setFill();
    NSBezierPath::fillRect(area);
}

fn text(content: &str, font: &NSFont, color: &NSColor) -> Retained<NSAttributedString> {
    // SAFETY: reading AppKit string constants.
    let keys = unsafe { [NSFontAttributeName, NSForegroundColorAttributeName] };
    let values: [&AnyObject; 2] = [font.as_ref(), color.as_ref()];
    let attributes = NSDictionary::from_slices(&keys, &values);
    // SAFETY: each key is paired with the type AppKit documents for it.
    unsafe { NSAttributedString::new_with_attributes(&s(content), &attributes) }
}
