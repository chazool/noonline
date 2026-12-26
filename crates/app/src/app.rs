//! Application lifecycle and the one place where state changes.

use std::cell::{Cell, OnceCell, RefCell};
use std::rc::Rc;
use std::time::Duration;

use chrono::{DateTime, Utc};
use noonline_core::config::{Clock, Config, Theme};
use noonline_core::store::{self, Loaded, Store};
use noonline_core::ticker::{Event, Ticker};
use noonline_core::zone::{Zone, ZoneService};
use noonline_core::{clock::Reading, format, planner};
use objc2::rc::Retained;
use objc2::runtime::{NSObject, NSObjectProtocol};
use objc2::{DefinedClass, MainThreadMarker, MainThreadOnly, define_class, msg_send};
use objc2_app_kit::{
    NSAppearance, NSAppearanceNameAqua, NSAppearanceNameDarkAqua, NSApplication, NSApplicationDelegate,
    NSScreen, NSWorkspace,
};
use objc2_foundation::NSNotification;

use crate::platform::{self, dialogs::Dialogs, events::Observers, timer::OneShot};
use crate::ui::{
    add_clock::AddClock,
    edit_clock::EditClock,
    menus,
    popover::{Place, Popover, Tab},
    settings::SettingsWindow,
    status_item::{Pace, StatusItem},
};

/// Whether seconds can be drawn without AppKit. Other displays show a copy of
/// the item that only an ordinary title keeps up to date, and with increased
/// contrast macOS chooses other colours for the title.
fn can_draw_ticks(mtm: MainThreadMarker) -> bool {
    NSScreen::screens(mtm).len() == 1
        && !NSWorkspace::sharedWorkspace().accessibilityDisplayShouldIncreaseContrast()
}

/// How long a closed popover is kept in case it is opened again.
const POPOVER_LIFETIME: Duration = Duration::from_secs(10);

pub struct App {
    pub mtm: MainThreadMarker,
    pub zones: ZoneService,
    config: RefCell<Rc<Config>>,
    store: Store,
    home: RefCell<String>,
    /// Time chosen in the planner; `None` follows the current time.
    planned: Cell<Option<DateTime<Utc>>>,
    /// Reference zone chosen in the planner; `None` follows the home zone.
    reference: RefCell<Option<String>>,
    ticker: RefCell<Ticker>,
    timer: OneShot,
    cleanup: OneShot,
    observers: OnceCell<Observers>,
    status_item: StatusItem,
    popover: RefCell<Option<Rc<Popover>>>,
    popover_release: OneShot,
    /// The tab to open next, as the popover itself does not outlive its use.
    pub tab: Cell<Tab>,
    /// Likewise the selected clock and how far the lists are scrolled.
    pub place: Cell<Place>,
    can_draw_ticks: Cell<bool>,
    has_main_menu: Cell<bool>,
    settings: RefCell<Option<Rc<SettingsWindow>>>,
    add_clock: RefCell<Option<Rc<AddClock>>>,
    edit_clock: RefCell<Option<Rc<EditClock>>>,
}

impl App {
    fn start(mtm: MainThreadMarker) -> Rc<App> {
        let home = platform::home_zone();
        let store = Store::new(platform::paths::configuration());
        let loaded = store.load();
        let config = match &loaded {
            Loaded::Existing(config) => config.clone(),
            Loaded::Missing | Loaded::SetAside(_) => Config::defaults(&home),
        };
        let app = Rc::new(App {
            mtm,
            zones: ZoneService::default(),
            config: RefCell::new(Rc::new(config)),
            store,
            home: RefCell::new(home),
            planned: Cell::new(None),
            reference: RefCell::new(None),
            ticker: RefCell::default(),
            timer: OneShot::default(),
            cleanup: OneShot::default(),
            observers: OnceCell::new(),
            status_item: StatusItem::new(mtm),
            popover: RefCell::new(None),
            popover_release: OneShot::default(),
            tab: Cell::new(Tab::Clocks),
            place: Cell::default(),
            can_draw_ticks: Cell::new(can_draw_ticks(mtm)),
            has_main_menu: Cell::new(false),
            settings: RefCell::new(None),
            add_clock: RefCell::new(None),
            edit_clock: RefCell::new(None),
        });
        app.status_item.connect(&app);
        let handler = app.clone();
        let _ = app.observers.set(platform::events::observe(move |event| {
            if event == Event::ClockChanged {
                handler.can_draw_ticks.set(can_draw_ticks(mtm));
            }
            handler.handle(event);
        }));
        app.handle(Event::ViewChanged);
        if let Loaded::SetAside(kept) = loaded {
            let kept = match kept {
                Some(path) => format!("The old file was kept at {}.", path.display()),
                None => "The old file could not be moved and will be replaced.".into(),
            };
            app.dialogs(|d| {
                d.show_error(
                    "Your settings could not be read",
                    &format!("Noonline started with default settings. {kept}"),
                )
            });
        }
        tracing::info!(version = env!("CARGO_PKG_VERSION"), "started");
        app
    }

    // State

    pub fn config(&self) -> Rc<Config> {
        self.config.borrow().clone()
    }

    pub fn home(&self) -> Zone {
        self.zones.get_or_utc(&self.home.borrow())
    }

    pub fn reading(&self, clock: &Clock, at: DateTime<Utc>) -> Reading {
        Reading::new(&self.zones.get_or_utc(&clock.zone), &self.home(), at)
    }

    pub fn reference_zone(&self) -> String {
        self.reference.borrow().clone().unwrap_or_else(|| self.home().id().to_owned())
    }

    pub fn set_reference_zone(self: &Rc<Self>, zone: &str) {
        self.reference.replace(Some(zone.to_owned()));
        self.handle(Event::ViewChanged);
    }

    /// The time shown in the planner.
    pub fn planned_time(&self) -> DateTime<Utc> {
        self.planned.get().unwrap_or_else(Utc::now)
    }

    pub fn is_following_now(&self) -> bool {
        self.planned.get().is_none()
    }

    /// `None` returns to the current time.
    pub fn plan(self: &Rc<Self>, at: Option<DateTime<Utc>>) {
        self.planned.set(at);
        self.handle(Event::ViewChanged);
    }

    /// Applies a change if the result is valid, then saves and redraws.
    pub fn update(self: &Rc<Self>, change: impl FnOnce(&mut Config)) -> bool {
        let mut config = Config::clone(&self.config());
        change(&mut config);
        if let Err(problem) = config.validate() {
            self.dialogs(|d| d.show_error("That change could not be made", &problem.to_string()));
            return false;
        }
        if config == *self.config() {
            return true;
        }
        // A reference that belonged to a removed clock falls back to home.
        let reference = self.reference.borrow().clone();
        if reference.is_some_and(|r| !config.clocks.iter().any(|c| c.zone == r)) {
            self.reference.replace(None);
        }
        let saved = self.store.save(&config);
        self.config.replace(Rc::new(config));
        self.config_changed();
        if let Err(problem) = saved {
            tracing::error!("saving failed");
            self.dialogs(|d| d.show_error("Your settings could not be saved", &problem.to_string()));
        }
        true
    }

    // Time

    pub fn handle(self: &Rc<Self>, event: Event) {
        if matches!(event, Event::ClockChanged | Event::Wake) {
            // The zone may have changed while the Mac slept, and macOS may
            // have installed new zone rules.
            self.zones.reload();
            let home = platform::home_zone();
            if home != self.home.replace(home.clone()) {
                tracing::info!("system time zone changed");
            }
        }
        tracing::debug!(?event, "refresh");
        let response = self.ticker.borrow_mut().handle(event, Utc::now(), self.shows_seconds());
        if response.redraw {
            self.redraw();
        }
        let app = self.clone();
        self.timer.set(response.next_timer, move || app.handle(Event::Timer));
    }

    /// Seconds only matter while something on screen shows them.
    fn shows_seconds(&self) -> bool {
        let config = self.config();
        config.settings.show_seconds
            && (config.clocks.iter().any(|c| c.in_menu_bar)
                || self.shown_popover().is_some()
                || self.settings.borrow().is_some())
    }

    fn redraw(self: &Rc<Self>) {
        let now = Utc::now();
        let config = self.config();
        let pace = if config.settings.show_seconds && self.can_draw_ticks.get() {
            Pace::Ticking(now.timestamp().div_euclid(60))
        } else {
            Pace::Slow
        };
        self.status_item.update(format::menu_bar(&config, &self.zones, now), pace);
        if let Some(popover) = self.shown_popover() {
            popover.update(self, now);
        }
        let settings = self.settings.borrow().clone();
        if let Some(settings) = settings {
            settings.update(self, now);
        }
    }

    fn config_changed(self: &Rc<Self>) {
        let popover = self.popover.borrow().clone();
        if let Some(popover) = popover {
            popover.reload(self);
        }
        let settings = self.settings.borrow().clone();
        if let Some(settings) = settings {
            settings.reload(self);
        }
        self.handle(Event::ViewChanged);
    }

    // Windows

    /// The main menu is only good for keyboard shortcuts in windows, so it is
    /// not made until something with a window opens.
    pub fn need_main_menu(self: &Rc<Self>) {
        if !self.has_main_menu.replace(true) {
            menus::install_main_menu(self);
        }
    }

    pub fn popover(self: &Rc<Self>) -> Rc<Popover> {
        let existing = self.popover.borrow().clone();
        existing.unwrap_or_else(|| {
            let popover = Rc::new(Popover::new(self));
            self.popover.replace(Some(popover.clone()));
            popover
        })
    }

    fn shown_popover(&self) -> Option<Rc<Popover>> {
        self.popover.borrow().clone().filter(|p| p.is_shown())
    }

    /// Stops updates for the popover at once and frees it a little later, so
    /// that opening it again straight away finds it as it was.
    pub fn popover_closed(self: &Rc<Self>) {
        let app = self.clone();
        self.popover_release.set(Some(POPOVER_LIFETIME), move || {
            if app.shown_popover().is_none() {
                app.free_popover();
            }
        });
        // Not `ViewChanged`: the popover also closes when the display sleeps.
        self.handle(Event::Timer);
    }

    /// Frees the popover, remembering where the user was in it.
    pub fn free_popover(&self) {
        if let Some(popover) = self.popover.take() {
            self.place.set(popover.place(self));
        }
    }

    #[cfg(feature = "dev-tools")]
    pub fn has_popover(&self) -> bool {
        self.popover.borrow().is_some()
    }

    #[cfg(feature = "dev-tools")]
    pub fn status_item(&self) -> &StatusItem {
        &self.status_item
    }

    #[cfg(feature = "dev-tools")]
    pub fn set_can_draw_ticks(self: &Rc<Self>, can: bool) {
        self.can_draw_ticks.set(can);
        self.handle(Event::ViewChanged);
    }

    pub fn toggle_popover(self: &Rc<Self>) {
        let popover = self.popover();
        if popover.is_shown() {
            popover.close();
        } else if let Some(button) = self.status_item.button(self.mtm) {
            popover.show(self, &button);
            self.handle(Event::ViewChanged);
        }
    }

    pub fn show_status_menu(self: &Rc<Self>) {
        self.status_item.show_menu(&menus::quick_actions(self), self.mtm);
    }

    pub fn show_settings(self: &Rc<Self>) {
        let window = self.settings.borrow().clone();
        let window = window.unwrap_or_else(|| {
            let window = SettingsWindow::new(self);
            self.settings.replace(Some(window.clone()));
            window
        });
        window.show(self);
        self.handle(Event::ViewChanged);
    }

    /// Frees closed windows once AppKit has finished closing them.
    pub fn window_closed(self: &Rc<Self>) {
        let app = self.clone();
        self.cleanup.set(Some(Duration::ZERO), move || {
            app.settings.replace_with(|w| w.take().filter(|w| w.window().isVisible()));
            app.add_clock.replace_with(|w| w.take().filter(|w| w.window().isVisible()));
            app.edit_clock.replace_with(|w| w.take().filter(|w| w.window().isVisible()));
        });
    }

    pub fn show_add_clock(self: &Rc<Self>) {
        let window = AddClock::new(self);
        window.show(self);
        if let Some(old) = self.add_clock.replace(Some(window)) {
            old.close();
        }
    }

    pub fn show_edit_clock(self: &Rc<Self>, id: u32) {
        let Some(window) = EditClock::new(self, id) else { return };
        window.show(self);
        if let Some(old) = self.edit_clock.replace(Some(window)) {
            old.close();
        }
    }

    #[cfg(feature = "dev-tools")]
    #[allow(clippy::type_complexity)]
    pub fn open_windows(&self) -> (Option<Rc<SettingsWindow>>, Option<Rc<AddClock>>, Option<Rc<EditClock>>) {
        (self.settings.borrow().clone(), self.add_clock.borrow().clone(), self.edit_clock.borrow().clone())
    }

    #[cfg(feature = "dev-tools")]
    pub fn status_title(&self) -> String {
        self.status_item.shown()
    }

    pub fn appearance(&self) -> Option<Retained<NSAppearance>> {
        // SAFETY: reading AppKit string constants.
        let name = unsafe {
            match self.config().settings.theme {
                Theme::System => return None,
                Theme::Light => NSAppearanceNameAqua,
                Theme::Dark => NSAppearanceNameDarkAqua,
            }
        };
        NSAppearance::appearanceNamed(name)
    }

    pub fn dialogs<T>(self: &Rc<Self>, show: impl FnOnce(Dialogs) -> T) -> T {
        self.need_main_menu();
        let appearance = self.appearance();
        show(Dialogs { mtm: self.mtm, appearance: appearance.as_deref() })
    }

    // Quick actions

    pub fn copy_clock(&self, id: u32) {
        let config = self.config();
        if let Some(clock) = config.clock(id) {
            let reading = self.reading(clock, Utc::now());
            platform::copy(&format::clipboard_line(clock, &reading, config.settings.time_format));
        }
    }

    pub fn copy_current_time(&self) {
        let now = Utc::now();
        let home = self.home();
        let local = home.to_local(now);
        platform::copy(&format!(
            "{}, {} ({})",
            format::time(local, self.config().settings.time_format, false),
            format::date(local.date()),
            format::utc_offset(home.offset_at(now).seconds)
        ));
    }

    pub fn copy_all_clocks(&self) {
        let now = Utc::now();
        let config = self.config();
        let lines: Vec<String> = config
            .ordered_clocks()
            .map(|c| format::clipboard_line(c, &self.reading(c, now), config.settings.time_format))
            .collect();
        platform::copy(&lines.join("\n"));
    }

    pub fn copy_schedule(&self) {
        let config = self.config();
        let locations = planner::locations(&config, &self.zones, &self.reference_zone());
        platform::copy(&planner::schedule_text(&locations, self.planned_time(), config.settings.time_format));
    }

    // Configuration files

    pub fn import_configuration(self: &Rc<Self>) {
        let Some(path) = self.dialogs(|d| d.choose_file_to_open()) else { return };
        match store::read(&path) {
            Ok(imported) => {
                let message = format!(
                    "Your {} clocks and all settings will be replaced by the {} clocks and settings in the file.",
                    self.config().clocks.len(),
                    imported.clocks.len()
                );
                if self.dialogs(|d| d.confirm("Replace your configuration?", &message, "Replace")) {
                    self.update(|c| *c = imported);
                }
            }
            Err(problem) => {
                self.dialogs(|d| d.show_error("The file could not be imported", &problem.to_string()));
            }
        }
    }

    pub fn export_configuration(self: &Rc<Self>) {
        let Some(path) = self.dialogs(|d| d.choose_file_to_save("Noonline Configuration.json")) else {
            return;
        };
        if let Err(problem) = store::write(&path, &self.config()) {
            self.dialogs(|d| d.show_error("The configuration could not be exported", &problem.to_string()));
        }
    }

    pub fn restore_defaults(self: &Rc<Self>) {
        let message =
            "Your clocks and all settings will be replaced. Export them first if you may want them back.";
        if self.dialogs(|d| d.confirm("Restore default settings?", message, "Restore Defaults")) {
            let defaults = Config::defaults(&self.home.borrow());
            self.update(|c| *c = defaults);
        }
    }

    pub fn quit(&self) {
        NSApplication::sharedApplication(self.mtm).terminate(None);
    }
}

define_class!(
    // SAFETY: NSObject has no subclassing requirements and `Drop` is not
    // implemented.
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "NoonlineAppDelegate"]
    #[ivars = OnceCell<Rc<App>>]
    pub struct Delegate;

    // SAFETY: NSObjectProtocol has no requirements.
    unsafe impl NSObjectProtocol for Delegate {}

    // SAFETY: the signatures match the protocol.
    unsafe impl NSApplicationDelegate for Delegate {
        #[unsafe(method(applicationDidFinishLaunching:))]
        fn did_finish_launching(&self, _: &NSNotification) {
            let app = self.ivars().get_or_init(|| App::start(self.mtm()));
            #[cfg(feature = "dev-tools")]
            crate::devtools::start(app);
            let _ = app;
        }

        /// Opening the app again is the way back in when macOS has hidden the
        /// menu bar item for lack of space.
        #[unsafe(method(applicationShouldHandleReopen:hasVisibleWindows:))]
        fn should_handle_reopen(&self, _: &NSApplication, _: bool) -> bool {
            if let Some(app) = self.ivars().get() {
                app.show_settings();
            }
            false
        }
    }
);

impl Delegate {
    pub fn new(mtm: MainThreadMarker) -> Retained<Self> {
        let this = Self::alloc(mtm).set_ivars(OnceCell::new());
        // SAFETY: NSObject's `init` takes no arguments.
        unsafe { msg_send![super(this), init] }
    }
}
