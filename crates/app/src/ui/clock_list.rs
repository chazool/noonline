//! The list of clocks, used in the popover and in Settings.

use std::cell::RefCell;
use std::rc::{Rc, Weak};

use chrono::{DateTime, Utc};
use noonline_core::clock::Reading;
use noonline_core::config::{Clock, Settings};
use noonline_core::{format, places};
use objc2::MainThreadMarker;
use objc2::rc::Retained;
use objc2_app_kit::*;

use super::list::{Key, ListModel, Table, pop_up};
use super::menus;
use super::widgets::*;
use crate::app::App;
use crate::platform::action::on_use;

pub const ROW_HEIGHT: f64 = 56.0;

pub struct ClockList {
    app: Weak<App>,
    table: Retained<Table>,
    pub view: Retained<NSScrollView>,
    rows: RefCell<Vec<Row>>,
}

struct Row {
    id: u32,
    view: Retained<NSStackView>,
    details: Retained<NSTextField>,
    time: Retained<NSTextField>,
    difference: Retained<NSTextField>,
    sky: Retained<NSImageView>,
}

impl ClockList {
    pub fn new(app: &Rc<App>) -> Rc<ClockList> {
        let table = Table::new("Clocks", ROW_HEIGHT, app.mtm);
        let view = scroll(&table, app.mtm);
        let list = Rc::new(ClockList { app: Rc::downgrade(app), table, view, rows: RefCell::default() });
        list.rebuild(app);
        let model: Rc<dyn ListModel> = list.clone();
        list.table.connect(Rc::downgrade(&model));
        list
    }

    pub fn table(&self) -> &Table {
        &self.table
    }

    pub fn selected_id(&self) -> Option<u32> {
        self.rows.borrow().get(self.table.selected()?).map(|r| r.id)
    }

    pub fn select_id(&self, id: u32) {
        let row = self.rows.borrow().iter().position(|r| r.id == id);
        if let Some(row) = row {
            self.table.select(row);
        }
    }

    /// Recreates the rows after the configuration changed.
    pub fn reload(&self, app: &Rc<App>) {
        let selected = self.selected_id();
        self.rebuild(app);
        self.table.reloadData();
        if let Some(id) = selected {
            self.select_id(id);
        }
    }

    fn rebuild(&self, app: &Rc<App>) {
        let config = app.config();
        let now = Utc::now();
        let rows = config
            .ordered_clocks()
            .map(|clock| {
                let row = Row::new(app, clock, &config.settings);
                row.update(clock, &app.reading(clock, now), &config.settings);
                row
            })
            .collect();
        self.rows.replace(rows);
    }

    pub fn update(&self, app: &Rc<App>, now: DateTime<Utc>) {
        let config = app.config();
        for row in self.rows.borrow().iter() {
            if let Some(clock) = config.clock(row.id) {
                row.update(clock, &app.reading(clock, now), &config.settings);
            }
        }
    }

    fn id_at(&self, row: usize) -> Option<(Rc<App>, u32)> {
        Some((self.app.upgrade()?, self.rows.borrow().get(row)?.id))
    }
}

impl ListModel for ClockList {
    fn count(&self) -> usize {
        self.rows.borrow().len()
    }

    fn view(&self, row: usize) -> Option<Retained<NSView>> {
        self.rows.borrow().get(row).map(|r| Retained::into_super(r.view.clone()))
    }

    fn key(&self, row: usize, key: Key) -> bool {
        let Some((app, id)) = self.id_at(row) else { return false };
        match key {
            Key::Activate => app.show_edit_clock(id),
            Key::Delete => menus::remove_clock(&app, id),
            Key::Copy => app.copy_clock(id),
            Key::MoveUp => {
                app.update(|c| c.move_to(id, row.saturating_sub(1)));
            }
            Key::MoveDown => {
                app.update(|c| c.move_to(id, row + 1));
            }
        }
        true
    }

    fn menu(&self, row: usize) -> Option<Retained<NSMenu>> {
        let (app, id) = self.id_at(row)?;
        menus::clock_actions(&app, id)
    }

    fn can_reorder(&self) -> bool {
        true
    }

    fn reorder(&self, row: usize, before: usize) {
        if let Some((app, id)) = self.id_at(row) {
            // Removing the row first shifts later positions up by one.
            let position = if before > row { before - 1 } else { before };
            app.update(|c| c.move_to(id, position));
        }
    }
}

impl Row {
    fn new(app: &Rc<App>, clock: &Clock, settings: &Settings) -> Row {
        let mtm = app.mtm;
        let name = label(&clock.name, mtm);
        // SAFETY: reading AppKit constants.
        let (semibold, regular) = unsafe { (NSFontWeightSemibold, NSFontWeightRegular) };
        name.setFont(Some(&NSFont::systemFontOfSize_weight(13.0, semibold)));

        let title = row(&[&name], mtm);
        title.setSpacing(4.0);
        if clock.pinned {
            title.addArrangedSubview(&badge("pin.fill", "Pinned", mtm));
        }
        if clock.in_menu_bar {
            title.addArrangedSubview(&badge("menubar.rectangle", "Shown in menu bar", mtm));
        }
        let details = secondary("", mtm);
        let left = column(&[&title, &details], 2.0, mtm);

        let time = label("", mtm);
        time.setFont(Some(&NSFont::monospacedDigitSystemFontOfSize_weight(20.0, regular)));
        time.setContentCompressionResistancePriority_forOrientation(
            1000.0,
            NSLayoutConstraintOrientation::Horizontal,
        );
        let sky = NSImageView::new(mtm);
        let time_row = row(&[&sky, &time], mtm);
        time_row.setSpacing(6.0);
        // Keeps the time against the right edge when the line below is wider.
        time_row.setHuggingPriority_forOrientation(750.0, NSLayoutConstraintOrientation::Horizontal);
        let difference = secondary("", mtm);
        difference.setContentCompressionResistancePriority_forOrientation(
            1000.0,
            NSLayoutConstraintOrientation::Horizontal,
        );
        let right = column(&[&time_row, &difference], 0.0, mtm);
        right.setAlignment(NSLayoutAttribute::Trailing);

        let more = {
            let app = Rc::downgrade(app);
            let id = clock.id;
            let button = icon_button("ellipsis", &format!("Actions for {}", clock.name), mtm);
            let size = NSImageSymbolConfiguration::configurationWithPointSize_weight(15.0, semibold);
            button.setImage(button.image().and_then(|i| i.imageWithSymbolConfiguration(&size)).as_deref());
            on_use(&button, move |button: &NSButton| {
                if let Some(menu) = app.upgrade().and_then(|app| menus::clock_actions(&app, id)) {
                    pop_up(&menu, button);
                }
            });
            button
        };
        fix_width(&more, 20.0);

        let view = row(&[&left, &spacer(mtm), &right, &more], mtm);
        if settings.show_flags {
            let flag = label(clock.country.as_deref().and_then(format::flag).as_deref().unwrap_or("🌐"), mtm);
            flag.setFont(Some(&NSFont::systemFontOfSize(22.0)));
            // The country name is already spoken with the details.
            flag.setAccessibilityElement(false);
            fix_width(&flag, 30.0);
            view.insertArrangedSubview_atIndex(&flag, 0);
        }
        Row { id: clock.id, view, details, time, difference, sky }
    }

    fn update(&self, clock: &Clock, reading: &Reading, settings: &Settings) {
        let time = format::time(reading.local, settings.time_format, settings.show_seconds);
        let country = clock.country.as_deref().and_then(places::country_name);
        let place = country.unwrap_or(&clock.zone);
        let offset = format::utc_offset(reading.offset_seconds);
        set_text(&self.time, &time);
        set_text(&self.details, &format!("{} · {offset} · {place}", format::date(reading.local.date())));

        let mut difference = format::difference(reading.difference_seconds);
        if let Some(day) = format::day_shift(reading.day_shift) {
            difference = format!("{day} · {difference}");
        }
        set_text(&self.difference, &difference);

        let (name, description, color) = if reading.is_daytime {
            ("sun.max.fill", "Daytime", NSColor::systemOrangeColor())
        } else {
            ("moon.fill", "Night-time", NSColor::systemIndigoColor())
        };
        if self.sky.toolTip().is_none_or(|t| t.to_string() != description) {
            self.sky.setImage(symbol(name, description).as_deref());
            self.sky.setContentTintColor(Some(&color));
            self.sky.setToolTip(Some(&s(description)));
        }
        self.view.setAccessibilityLabel(Some(&s(&format!(
            "{}, {place}, {time}, {}, {difference}, {offset}, {description}",
            clock.name,
            format::long_date(reading.local.date()),
        ))));
    }
}

fn badge(name: &str, description: &str, mtm: MainThreadMarker) -> Retained<NSImageView> {
    let view = NSImageView::new(mtm);
    let config = NSImageSymbolConfiguration::configurationWithPointSize_weight(9.0, 0.0);
    let image = symbol(name, description).and_then(|i| i.imageWithSymbolConfiguration(&config));
    view.setImage(image.as_deref());
    view.setContentTintColor(Some(&NSColor::tertiaryLabelColor()));
    view.setToolTip(Some(&s(description)));
    view
}
