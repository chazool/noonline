//! The settings window.

use std::cell::OnceCell;
use std::rc::Rc;

use chrono::{DateTime, Utc};
use noonline_core::config::{LabelStyle, Separator, Settings, Theme, TimeFormat};
use noonline_core::format;
use objc2::MainThreadMarker;
use objc2::rc::Retained;
use objc2_app_kit::*;
use objc2_foundation::NSSize;

use super::clock_list::ClockList;
use super::hours_editor::HoursEditor;
use super::list::Key;
use super::widgets::*;
use super::window::{self, CloseObserver};
use crate::app::App;
use crate::platform::action::on_use;
use crate::platform::login_item::{self, Status};

const SIZE: NSSize = NSSize::new(540.0, 372.0);

pub struct SettingsWindow {
    window: Retained<NSWindow>,
    #[cfg(feature = "dev-tools")]
    pub tabs: Retained<NSTabViewController>,
    observer: OnceCell<Retained<CloseObserver>>,
    launch: Retained<NSButton>,
    launch_note: Retained<NSTextField>,
    theme: Retained<NSPopUpButton>,
    pub time_format: Retained<NSPopUpButton>,
    pub seconds: Retained<NSButton>,
    flags: Retained<NSButton>,
    hours: HoursEditor,
    label_style: Retained<NSPopUpButton>,
    separator: Retained<NSPopUpButton>,
    date: Retained<NSButton>,
    offset: Retained<NSButton>,
    preview: Retained<NSTextField>,
    clocks: Rc<ClockList>,
}

impl SettingsWindow {
    pub fn new(app: &Rc<App>) -> Rc<SettingsWindow> {
        let mtm = app.mtm;
        let toggle = |title: &str, set: fn(&mut Settings, bool)| {
            let app = app.clone();
            let control = checkbox(title, mtm);
            on_use(&control, move |control: &NSButton| {
                let on = is_checked(control);
                app.update(|c| set(&mut c.settings, on));
            });
            control
        };
        let choice = |titles: &[&str], description: &str, set: fn(&mut Settings, usize)| {
            let app = app.clone();
            let control = popup(titles.iter().copied(), description, mtm);
            on_use(&control, move |control: &NSPopUpButton| {
                if let Ok(index) = usize::try_from(control.indexOfSelectedItem()) {
                    app.update(|c| set(&mut c.settings, index));
                }
            });
            control
        };

        // General
        let launch = checkbox("Launch Noonline at login", mtm);
        {
            let app = app.clone();
            on_use(&launch, move |control: &NSButton| {
                if let Err(problem) = login_item::set_enabled(is_checked(control)) {
                    app.dialogs(|d| d.show_error("The login item could not be changed", &problem));
                }
                if matches!(login_item::status(), Status::NeedsApproval) {
                    login_item::open_system_settings();
                }
                app.show_settings();
            });
        }
        let launch_note = note("", 300.0, mtm);
        let theme = choice(&["System", "Light", "Dark"], "Appearance", |s, i| s.theme = Theme::ALL[i]);
        let time_format = choice(&["24-hour (15:30)", "12-hour (3:30 PM)"], "Time format", |s, i| {
            s.time_format = if i == 0 { TimeFormat::H24 } else { TimeFormat::H12 };
        });
        let seconds = toggle("Show seconds", |s, on| s.show_seconds = on);
        let flags = toggle("Show country flags", |s, on| s.show_flags = on);
        let hours = HoursEditor::new(mtm);
        let general = form(
            &[
                ("Startup:", &column(&[&launch, &launch_note], 4.0, mtm)),
                ("Appearance:", &theme),
                ("Time format:", &time_format),
                ("Clocks:", &column(&[&seconds, &flags], 6.0, mtm)),
                ("Working hours:", &hours.view),
            ],
            mtm,
        );

        // Menu bar
        let label_style = choice(&["City name", "Short label", "Time only"], "Clock label", |s, i| {
            s.label_style = LabelStyle::ALL[i];
        });
        let separator = choice(&["Bar  |", "Dot  ·", "Slash  /", "Space"], "Separator", |s, i| {
            s.separator = Separator::ALL[i];
        });
        let date = toggle("Show date", |s, on| s.show_date = on);
        let offset = toggle("Show UTC offset", |s, on| s.show_offset = on);
        let preview = note("", 360.0, mtm);
        preview.setFont(Some(&NSFont::monospacedDigitSystemFontOfSize_weight(13.0, 0.0)));
        preview.setTextColor(Some(&NSColor::labelColor()));
        let menu_bar = form(
            &[
                ("Label:", &label_style),
                ("Separator:", &separator),
                ("Details:", &column(&[&date, &offset], 6.0, mtm)),
                ("Preview:", &preview),
                (
                    "",
                    &note(
                        "Choose which clocks appear from each clock’s Actions menu. If the menu bar runs out of \
                         room, macOS hides the item: use short labels or fewer clocks, or open Noonline again \
                         from Applications to get back here.",
                        360.0,
                        mtm,
                    ),
                ),
            ],
            mtm,
        );

        // Clocks
        let clocks = ClockList::new(app);
        clocks.view.setBorderType(NSBorderType::LineBorder);
        fix_width(&clocks.view, SIZE.width - 40.0);
        fix_height(&clocks.view, SIZE.height - 100.0);
        let add = {
            let app = app.clone();
            button("Add Clock…", mtm, move || app.show_add_clock())
        };
        let on_selected = |title: &str, key: Key| {
            let list = Rc::downgrade(&clocks);
            button(title, mtm, move || {
                if let Some(list) = list.upgrade() {
                    list.table().send(key);
                }
            })
        };
        let edit = on_selected("Edit…", Key::Activate);
        let remove = on_selected("Remove…", Key::Delete);
        let hint = secondary("Drag to reorder", mtm);
        let actions = row(&[&add, &edit, &remove, &spacer(mtm), &hint], mtm);
        fix_width(&actions, SIZE.width - 40.0);
        let clocks_page = column(&[&clocks.view, &actions], 12.0, mtm);

        // Configuration
        let app_button = |title: &str, action: fn(&Rc<App>)| {
            let app = app.clone();
            button(title, mtm, move || action(&app))
        };
        let data = form(
            &[
                (
                    "Configuration:",
                    &column(
                        &[
                            &row(
                                &[
                                    &app_button("Import…", App::import_configuration),
                                    &app_button("Export…", |a| a.export_configuration()),
                                ],
                                mtm,
                            ),
                            &note(
                                "Move your clocks and settings to another Mac, or keep a copy.",
                                300.0,
                                mtm,
                            ),
                        ],
                        6.0,
                        mtm,
                    ),
                ),
                ("Reset:", &app_button("Restore Defaults…", App::restore_defaults)),
                (
                    "Privacy:",
                    &note(
                        "Noonline works offline. Your settings stay on this Mac, in ~/Library/Application Support/Noonline.",
                        300.0,
                        mtm,
                    ),
                ),
                ("Version:", &label(env!("CARGO_PKG_VERSION"), mtm)),
            ],
            mtm,
        );

        let tabs = NSTabViewController::new(mtm);
        tabs.setTabStyle(NSTabViewControllerTabStyle::Toolbar);
        for (title, icon, page) in [
            ("General", "gearshape", &*general as &NSView),
            ("Menu Bar", "menubar.rectangle", &menu_bar),
            ("Clocks", "clock", &clocks_page),
            ("Configuration", "doc.badge.gearshape", &data),
        ] {
            tabs.addTabViewItem(&page_item(title, icon, page, mtm));
        }
        let window = window::empty("Settings", mtm);
        window.setContentViewController(Some(&tabs));
        window.setToolbarStyle(NSWindowToolbarStyle::Preference);
        window.setContentSize(SIZE);

        let this = Rc::new(SettingsWindow {
            window,
            #[cfg(feature = "dev-tools")]
            tabs,
            observer: OnceCell::new(),
            launch,
            launch_note,
            theme,
            time_format,
            seconds,
            flags,
            hours,
            label_style,
            separator,
            date,
            offset,
            preview,
            clocks,
        });
        {
            let app = app.clone();
            let _ = this.observer.set(window::on_close(&this.window, move || app.window_closed()));
        }
        {
            let (app, weak) = (app.clone(), Rc::downgrade(&this));
            this.hours.on_change(move || {
                let Some(this) = weak.upgrade() else { return };
                let hours = this.hours.get();
                // Equal times are a normal moment while editing one of them.
                if hours.start != hours.end {
                    app.update(|c| c.settings.working_hours = hours);
                }
            });
        }
        this.reload(app);
        // Edit and Remove act on the selection, so start with one.
        if !app.config().clocks.is_empty() {
            this.clocks.table().select(0);
        }
        this
    }

    pub fn show(&self, app: &Rc<App>) {
        self.show_login_status();
        window::present(&self.window, app);
    }

    pub fn window(&self) -> &NSWindow {
        &self.window
    }

    /// Copies the configuration into the controls.
    pub fn reload(&self, app: &Rc<App>) {
        let config = app.config();
        let settings = &config.settings;
        crate::platform::dialogs::set_appearance(&self.window, app.appearance().as_deref());
        fn select<T: PartialEq>(popup: &NSPopUpButton, all: &[T], value: T) {
            if let Some(index) = all.iter().position(|v| *v == value) {
                popup.selectItemAtIndex(index as isize);
            }
        }
        select(&self.theme, &Theme::ALL, settings.theme);
        select(&self.time_format, &[TimeFormat::H24, TimeFormat::H12], settings.time_format);
        select(&self.label_style, &LabelStyle::ALL, settings.label_style);
        select(&self.separator, &Separator::ALL, settings.separator);
        set_checked(&self.seconds, settings.show_seconds);
        set_checked(&self.flags, settings.show_flags);
        set_checked(&self.date, settings.show_date);
        set_checked(&self.offset, settings.show_offset);
        self.hours.set(settings.working_hours, settings.time_format);
        self.clocks.reload(app);
        self.update(app, Utc::now());
    }

    pub fn update(&self, app: &Rc<App>, now: DateTime<Utc>) {
        let text = format::menu_bar(&app.config(), &app.zones, now);
        set_text(&self.preview, text.as_deref().unwrap_or("Only the Noonline symbol is shown."));
        self.clocks.update(app, now);
    }

    fn show_login_status(&self) {
        let status = login_item::status();
        set_checked(&self.launch, !matches!(status, Status::Off));
        let waiting = matches!(status, Status::NeedsApproval);
        self.launch_note.setHidden(!waiting);
        set_text(&self.launch_note, "Allow Noonline in System Settings › General › Login Items.");
    }
}

fn page_item(title: &str, icon: &str, content: &NSView, mtm: MainThreadMarker) -> Retained<NSTabViewItem> {
    let root = NSView::new(mtm);
    content.setTranslatesAutoresizingMaskIntoConstraints(false);
    root.addSubview(content);
    fix_width(&root, SIZE.width);
    fix_height(&root, SIZE.height);
    content.topAnchor().constraintEqualToAnchor_constant(&root.topAnchor(), 24.0).setActive(true);
    content.centerXAnchor().constraintEqualToAnchor(&root.centerXAnchor()).setActive(true);
    let controller = NSViewController::new(mtm);
    controller.setView(&root);
    controller.setTitle(Some(&s(title)));
    let item = NSTabViewItem::tabViewItemWithViewController(&controller);
    item.setLabel(&s(title));
    item.setImage(symbol(icon, title).as_deref());
    item
}
