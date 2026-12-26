//! Edit one clock's name, label, placement and working hours.

use std::rc::{Rc, Weak};

use noonline_core::config::{Clock, short_label};
use noonline_core::places;
use objc2::rc::Retained;
use objc2_app_kit::*;

use super::hours_editor::HoursEditor;
use super::widgets::*;
use super::window::{self, CloseObserver};
use crate::app::App;
use crate::platform::action::on_action;

pub struct EditClock {
    app: Weak<App>,
    id: u32,
    window: Retained<NSWindow>,
    _observer: Retained<CloseObserver>,
    pub name: Retained<NSTextField>,
    pub short_label: Retained<NSTextField>,
    in_menu_bar: Retained<NSButton>,
    pinned: Retained<NSButton>,
    pub custom_hours: Retained<NSButton>,
    hours: HoursEditor,
    #[cfg(feature = "dev-tools")]
    pub save: Retained<NSButton>,
}

impl EditClock {
    pub fn new(app: &Rc<App>, id: u32) -> Option<Rc<EditClock>> {
        let config = app.config();
        let clock = config.clock(id)?.clone();
        let format = config.settings.time_format;
        let hours_now = config.hours_for(&clock);
        Some(Rc::new_cyclic(|this| Self::build(app, this, clock, hours_now, format)))
    }

    fn build(
        app: &Rc<App>,
        this: &Weak<EditClock>,
        clock: Clock,
        hours_now: noonline_core::config::WorkingHours,
        format: noonline_core::config::TimeFormat,
    ) -> EditClock {
        let mtm = app.mtm;
        let on = |action: fn(&EditClock)| {
            let this = this.clone();
            move || {
                if let Some(this) = this.upgrade() {
                    action(&this);
                }
            }
        };
        let field = |value: &str, width: f64, description: &str| {
            let field = NSTextField::textFieldWithString(&s(value), mtm);
            field.setAccessibilityLabel(Some(&s(description)));
            fix_width(&field, width);
            field
        };
        let name = field(&clock.name, 240.0, "Name");
        let label_field = field(&clock.short_label, 100.0, "Short label");
        let in_menu_bar = checkbox("Show in menu bar", mtm);
        set_checked(&in_menu_bar, clock.in_menu_bar);
        let pinned = checkbox("Pin to top", mtm);
        set_checked(&pinned, clock.pinned);
        let custom_hours = checkbox("Use different hours for this clock", mtm);
        set_checked(&custom_hours, clock.working_hours.is_some());
        on_action(&custom_hours, on(|w| w.hours.set_enabled(is_checked(&w.custom_hours))));
        let hours = HoursEditor::new(mtm);
        hours.set(hours_now, format);
        hours.set_enabled(clock.working_hours.is_some());

        let country = clock.country.as_deref().and_then(places::country_name);
        let zone = match country {
            Some(country) => format!("{} ({country})", clock.zone),
            None => clock.zone.clone(),
        };
        let form = form(
            &[
                ("Time zone:", &label(&zone, mtm)),
                ("Name:", &name),
                ("Short label:", &label_field),
                ("Display:", &column(&[&in_menu_bar, &pinned], 6.0, mtm)),
                ("Working hours:", &column(&[&custom_hours, &hours.view], GAP, mtm)),
            ],
            mtm,
        );
        let cancel = button("Cancel", mtm, on(EditClock::close));
        cancel.setKeyEquivalent(&s("\u{1b}"));
        let save = button("Save", mtm, on(EditClock::save));
        save.setKeyEquivalent(&s("\r"));
        let buttons = row(&[&spacer(mtm), &cancel, &save], mtm);
        let content = column(&[&form, &buttons], 20.0, mtm);
        content.setAlignment(NSLayoutAttribute::Trailing);
        let window = window::new(&format!("Edit {}", clock.name), &content, mtm);
        let observer = {
            let app = app.clone();
            window::on_close(&window, move || app.window_closed())
        };
        EditClock {
            app: Rc::downgrade(app),
            id: clock.id,
            window,
            _observer: observer,
            name,
            short_label: label_field,
            in_menu_bar,
            pinned,
            custom_hours,
            hours,
            #[cfg(feature = "dev-tools")]
            save,
        }
    }

    pub fn show(&self, app: &Rc<App>) {
        window::present(&self.window, app);
        self.window.makeFirstResponder(Some(&self.name));
    }

    pub fn close(&self) {
        self.window.close();
    }

    pub fn window(&self) -> &NSWindow {
        &self.window
    }

    fn save(&self) {
        let Some(app) = self.app.upgrade() else { return };
        let name = self.name.stringValue().to_string().trim().to_owned();
        let mut label = self.short_label.stringValue().to_string().trim().to_owned();
        if label.is_empty() {
            label = short_label(&name);
        }
        let saved = app.update(|c| {
            if let Some(clock) = c.clock_mut(self.id) {
                clock.name = name;
                clock.short_label = label;
                clock.in_menu_bar = is_checked(&self.in_menu_bar);
                clock.pinned = is_checked(&self.pinned);
                clock.working_hours = is_checked(&self.custom_hours).then(|| self.hours.get());
            }
        });
        // After a rejected change the window stays open to be corrected.
        if saved {
            self.close();
        }
    }
}
