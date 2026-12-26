//! Checks and screenshots that need a running app. Built only with the
//! `dev-tools` feature.
//!
//! `--self-test` drives the real controls and exits with a status code.
//! `--soak` opens and closes every window repeatedly and prints memory use.
//! `--screenshots <directory>` renders each window to a PNG file.
//! Both refuse to run without `NOONLINE_CONFIG_DIR`, to protect real settings.

use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::ptr::NonNull;
use std::rc::Rc;
use std::time::Duration;

use block2::RcBlock;
use chrono::{TimeDelta, Utc};
use noonline_core::config::{Config, Theme, TimeFormat, WorkingHours};
use noonline_core::places;
use objc2::rc::Retained;
use objc2_app_kit::*;
use objc2_core_graphics::{CGDisplayIsAsleep, CGMainDisplayID};
use objc2_foundation::{
    NSDictionary, NSNotification, NSNotificationCenter, NSNotificationName, NSOperationQueue, NSString,
    NSSystemClockDidChangeNotification, NSSystemTimeZoneDidChangeNotification,
};

use crate::app::App;
use crate::platform::timer::OneShot;
use crate::ui::clock_list;
use crate::ui::list::{Key, ListModel};
use crate::ui::popover::Tab;
use crate::ui::status_item::Pace;
use crate::ui::widgets::{s, scroll_offset, set_checked, set_scroll_offset};

type Step = Box<dyn Fn(&Rc<App>)>;

pub fn start(app: &Rc<App>) {
    let arguments: Vec<String> = std::env::args().collect();
    let steps = match arguments.get(1).map(String::as_str) {
        Some("--self-test") => self_test(),
        Some("--soak") => soak(),
        Some("--scenario") => scenario(arguments.get(2).expect("a scenario name")),
        Some("--popover-memory") => popover_memory(),
        Some("--screenshots") => screenshots(arguments.get(2).expect("a directory").into()),
        _ => return,
    };
    assert!(
        std::env::var_os("NOONLINE_CONFIG_DIR").is_some(),
        "set NOONLINE_CONFIG_DIR to a scratch directory"
    );
    run(app.clone(), Rc::new(steps), 0);
}

/// Runs one step at a time, giving AppKit time to lay out and animate between.
fn run(app: Rc<App>, steps: Rc<Vec<Step>>, index: usize) {
    let Some(step) = steps.get(index) else {
        if std::env::args().nth(1).as_deref() == Some("--scenario") {
            // Stay open for the benchmark script to observe.
            println!("menu bar item {}", if is_on_screen(&app) { "on screen" } else { "hidden by macOS" });
            println!("ready");
            return;
        }
        println!("all {} steps finished", steps.len());
        std::process::exit(0);
    };
    step(&app);
    let timer = Rc::new(OneShot::default());
    let keep = timer.clone();
    timer.set(Some(Duration::from_millis(350)), move || {
        let _ = &keep;
        run(app.clone(), steps.clone(), index + 1);
    });
}

fn sample(app: &Rc<App>) {
    app.update(|c| {
        *c = Config::defaults("Asia/Colombo");
        c.clocks.clear();
        for (zone, in_menu_bar) in [
            ("Asia/Colombo", true),
            ("America/Toronto", true),
            ("Asia/Dubai", true),
            ("Europe/London", false),
            ("Asia/Tokyo", false),
        ] {
            c.add(places::for_zone(zone), in_menu_bar);
        }
        c.clocks[0].pinned = true;
    });
}

fn step(name: &'static str, check: impl Fn(&Rc<App>) + 'static) -> Step {
    Box::new(move |app| {
        check(app);
        println!("ok  {name}");
    })
}

/// A nil sender goes through the same target and action as a real click.
fn click(control: &NSControl) {
    // SAFETY: a nil sender is allowed.
    unsafe { control.performClick(None) };
}

fn choose(popup: &NSPopUpButton, index: isize) {
    popup.selectItemAtIndex(index);
    // SAFETY: sends the control's own action to its own target.
    unsafe { popup.sendAction_to(popup.action(), popup.target().as_deref()) };
}

fn clipboard() -> String {
    // SAFETY: reading an AppKit constant.
    let kind = unsafe { NSPasteboardTypeString };
    crate::platform::pasteboard().stringForType(kind).map(|t| t.to_string()).unwrap_or_default()
}

fn pause() -> Step {
    Box::new(|_| {})
}

fn post_workspace(name: &NSNotificationName) {
    let center = NSWorkspace::sharedWorkspace().notificationCenter();
    // SAFETY: the app's observers ignore the notification's object.
    unsafe { center.postNotificationName_object(name, None) };
}

/// What a view draws, as bytes.
fn pixels(view: &NSView) -> (usize, Vec<u8>) {
    if let Some(window) = view.window() {
        window.layoutIfNeeded();
    }
    let bounds = view.bounds();
    let image = view.bitmapImageRepForCachingDisplayInRect(bounds).unwrap();
    view.cacheDisplayInRect_toBitmapImageRep(bounds, &image);
    let length = (image.bytesPerRow() * image.pixelsHigh()) as usize;
    // SAFETY: the bitmap owns this many bytes and outlives the copy.
    let bytes = unsafe { std::slice::from_raw_parts(image.bitmapData(), length) }.to_vec();
    (image.pixelsWide() as usize, bytes)
}

fn compare(native: &(usize, Vec<u8>), ours: &(usize, Vec<u8>), text: &str) {
    assert_eq!(native.0, ours.0, "same width: {text}");
    assert!(native.1.iter().any(|b| *b > 100), "something was drawn: {text}");
    let differences = native.1.iter().zip(&ours.1).map(|(a, b)| a.abs_diff(*b));
    let (mut worst, mut visible) = (0, 0);
    for difference in differences {
        worst = worst.max(difference);
        visible += usize::from(difference > 24);
    }
    println!("    worst difference {worst}/255, {visible} of {} values over 24: {text}", native.1.len());
    assert_eq!(visible, 0, "looks different: {text}");
}

fn self_test() -> Vec<Step> {
    let first: Rc<RefCell<String>> = Rc::default();
    let painted: Rc<std::cell::Cell<u32>> = Rc::default();
    let started: Rc<std::cell::Cell<u32>> = Rc::default();
    let place: Rc<std::cell::Cell<(Option<u32>, f64, f64)>> = Rc::default();
    let saved = |name: &str| {
        std::fs::read_to_string(crate::platform::paths::configuration().join("config.json"))
            .unwrap()
            .contains(name)
    };
    vec![
        step("seconds are on before macOS has given the item its place", |app| {
            // As at every launch with seconds on: the status bar's window has
            // no height yet, and where AppKit would put a title is not final.
            let button = app.status_item().button(app.mtm).unwrap();
            if button.window().is_some_and(|w| w.frame().size.height > 0.0) {
                println!("    note: the item already had its place, so this did not test a launch");
            }
            sample(app);
            app.update(|c| c.settings.show_seconds = true);
        }),
        pause(),
        pause(),
        pause(),
        pause(),
        step("and the ticking text ends up where a title would be", |app| {
            let item = app.status_item();
            assert!(item.is_ticking());
            let button = item.button(app.mtm).unwrap();
            let ours = pixels(&button);
            let text = item.shown();
            item.update(Some(text.clone()), Pace::Slow);
            compare(&pixels(&button), &ours, &text);
        }),
        step("sample configuration appears in the menu bar", |app| {
            sample(app);
            let title = app.status_title();
            assert!(title.starts_with("🇱🇰 Colombo ") && title.contains(" | 🇨🇦 Toronto "), "{title}");
        }),
        step("popover opens, and with it the main menu", |app| {
            let application = NSApplication::sharedApplication(app.mtm);
            assert!(application.mainMenu().is_none(), "no main menu before a window needs it");
            app.toggle_popover();
            let menu = application.mainMenu().expect("shortcuts work in windows");
            assert_eq!(menu.numberOfItems(), 3);
        }),
        step("popover is visible with one row per clock", |app| {
            assert!(app.popover().is_shown());
            assert_eq!(app.popover().clocks.count(), 5);
        }),
        step("rows reorder, but not above a pinned clock", |app| {
            let popover = app.popover();
            let list = &popover.clocks;
            let names =
                |app: &Rc<App>| app.config().ordered_clocks().map(|c| c.name.clone()).collect::<Vec<_>>();
            list.reorder(3, 1);
            assert_eq!(names(app), ["Colombo", "London", "Toronto", "Dubai", "Tokyo"]);
            list.reorder(1, 5);
            assert_eq!(names(app), ["Colombo", "Toronto", "Dubai", "Tokyo", "London"]);
            list.reorder(4, 0);
            assert_eq!(names(app)[0], "Colombo");
            list.table().select(4);
            assert!(list.table().send(Key::MoveUp));
            assert!(list.table().selected().is_some(), "selection follows a move");
        }),
        step("clock menu has every action", |app| {
            let menu = app.popover().clocks.menu(1).unwrap();
            let titles: Vec<String> = menu.itemArray().iter().map(|i| i.title().to_string()).collect();
            for title in
                ["Copy Time", "Edit…", "Show in Menu Bar", "Pin to Top", "Move Up", "Move Down", "Remove"]
            {
                assert!(titles.iter().any(|t| t == title), "{title}");
            }
        }),
        step("planner opens and follows the current time", |app| {
            app.popover().select(app, Tab::Planner);
            assert!(app.is_following_now());
        }),
        step("timeline drag and keyboard steps move the plan", |app| {
            let popover = app.popover();
            let timeline = &popover.planner(app).timeline;
            timeline.move_to_fraction(0.5);
            let noon = app.planned_time();
            assert_eq!(
                app.zones.get_or_utc(&app.reference_zone()).to_local(noon).format("%H:%M").to_string(),
                "12:00"
            );
            timeline.step(15);
            assert_eq!(app.planned_time() - noon, TimeDelta::minutes(15));
            timeline.step(-60);
            assert_eq!(app.planned_time() - noon, TimeDelta::minutes(-45));
        }),
        step("meeting times are copied", |app| {
            app.copy_schedule();
            let text = clipboard();
            assert!(text.starts_with("Meeting time\n") && text.contains("Tokyo: "), "{text}");
            assert_eq!(text.lines().count(), 1 + 5);
        }),
        step("Now returns to the current time", |app| {
            click(&app.popover().planner(app).now);
            assert!(app.is_following_now());
        }),
        step("copying all clocks gives one line each", |app| {
            app.copy_all_clocks();
            assert_eq!(clipboard().lines().count(), 5);
            app.copy_current_time();
            assert!(clipboard().contains("UTC"));
        }),
        step("settings open", |app| app.show_settings()),
        step("time format and seconds apply at once", |app| {
            let settings = app.open_windows().0.unwrap();
            choose(&settings.time_format, 1);
            assert_eq!(app.config().settings.time_format, TimeFormat::H12);
            assert!(app.status_title().contains('M'));
            click(&settings.seconds);
            assert!(app.config().settings.show_seconds);
            assert_eq!(app.status_title().split(" | ").next().unwrap().matches(':').count(), 2);
        }),
        step("settings window frees itself when closed", |app| {
            click(&app.open_windows().0.unwrap().seconds);
            choose(&app.open_windows().0.unwrap().time_format, 0);
            app.open_windows().0.unwrap().window().close();
        }),
        step("adding a clock by search", |app| {
            assert!(app.open_windows().0.is_none());
            app.show_add_clock();
            let window = app.open_windows().1.unwrap();
            window.field.setStringValue(&s("zzzz"));
            window.search();
            assert!(!window.add.isEnabled());
            window.field.setStringValue(&s("san fran"));
            window.search();
            click(&window.add);
            assert_eq!(app.config().clocks.last().unwrap().name, "San Francisco");
        }),
        step("editing a clock, with custom working hours", move |app| {
            let id = app.config().clocks.last().unwrap().id;
            app.show_edit_clock(id);
            let window = app.open_windows().2.unwrap();
            window.name.setStringValue(&s("  West Coast  "));
            window.short_label.setStringValue(&s(""));
            click(&window.custom_hours);
            click(&window.save);
            let config = app.config();
            let clock = config.clock(id).unwrap();
            assert_eq!((clock.name.as_str(), clock.short_label.as_str()), ("West Coast", "WC"));
            assert_eq!(clock.working_hours, Some(WorkingHours::default()));
            assert!(saved("West Coast"));
        }),
        step("removing every clock shows the symbol", |app| {
            app.update(|c| c.clocks.clear());
            assert_eq!(app.status_title(), "");
            assert_eq!(app.popover().clocks.count(), 0);
        }),
        step("seconds tick by themselves", {
            let (first, started) = (first.clone(), started.clone());
            move |app| {
                sample(app);
                app.update(|c| c.settings.show_seconds = true);
                first.replace(app.status_title());
                started.set(app.status_item().times_started());
            }
        }),
        pause(),
        pause(),
        pause(),
        step("the menu bar moved on without any event", {
            let first = first.clone();
            move |app| assert_ne!(*first.borrow(), app.status_title())
        }),
        step("and without measuring the text again", {
            let started = started.clone();
            move |app| assert_eq!(app.status_item().times_started(), started.get())
        }),
        step("ticking text looks exactly like an ordinary title", |app| {
            let item = app.status_item();
            assert!(item.is_ticking());
            let button = item.button(app.mtm).unwrap();
            let texts = [
                "🇱🇰 Colombo 12:34:56 | 🇨🇦 Toronto 02:04:56 | Área 51 — 11:11:11",
                "🇱🇰 Colombo 12:34:57 | 🇨🇦 Toronto 02:04:57 | Área 51 — 11:11:12",
                "🇱🇰 Colombo 20:08:00 | 🇨🇦 Toronto 19:38:00 | Área 51 — 04:44:44",
                "NY Wed 1 Jul 3:30:09 PM UTC−04:00 · 東京 4:30:09 AM UTC+09:00",
            ];
            // SAFETY: reading AppKit string constants.
            let looks = unsafe {
                [
                    (NSAppearanceNameVibrantDark, false),
                    (NSAppearanceNameVibrantLight, false),
                    (NSAppearanceNameVibrantDark, true),
                    (NSAppearanceNameVibrantLight, true),
                ]
            };
            let native = looks.map(|(name, pressed)| {
                button.setAppearance(NSAppearance::appearanceNamed(name).as_deref());
                texts.map(|t| {
                    item.update(Some(t.into()), Pace::Slow);
                    button.highlight(pressed);
                    pixels(&button)
                })
            });
            button.highlight(false);
            // From here on the ticking text stays in use, so that this covers
            // all three ways it changes: new colours, new digits, new text.
            for ((name, pressed), native) in looks.iter().zip(&native) {
                button.setAppearance(NSAppearance::appearanceNamed(name).as_deref());
                for (text, native) in texts.iter().zip(native) {
                    item.update(Some((*text).into()), Pace::Ticking(1));
                    button.highlight(*pressed);
                    compare(native, &pixels(&button), text);
                    button.highlight(false);
                    assert_eq!(button.accessibilityTitle().unwrap().to_string(), *text, "VoiceOver text");
                }
            }
            button.setAppearance(None);
        }),
        step("the same kind of appearance draws nothing again", {
            let painted = painted.clone();
            move |app| {
                let item = app.status_item();
                let button = item.button(app.mtm).unwrap();
                // SAFETY: reading AppKit string constants.
                let (dark, light) = unsafe {
                    (
                        [NSAppearanceNameDarkAqua, NSAppearanceNameVibrantDark],
                        [NSAppearanceNameAqua, NSAppearanceNameVibrantLight],
                    )
                };
                let is_dark = button.effectiveAppearance().name().to_string().contains("Dark");
                let (same, other) = if is_dark { (dark, light) } else { (light, dark) };
                let before = item.times_painted();
                assert!(before > 0);
                // What macOS does around each snapshot it takes of the item.
                for name in same {
                    button.setAppearance(NSAppearance::appearanceNamed(name).as_deref());
                }
                button.setAppearance(None);
                assert_eq!(item.times_painted(), before);
                button.setAppearance(NSAppearance::appearanceNamed(other[0]).as_deref());
                assert_eq!(item.times_painted(), before + 1, "new colours need new images");
                button.setAppearance(None);
                // Back to the real clocks, and a real snapshot: macOS takes
                // one after the button is displayed.
                app.set_can_draw_ticks(true);
                painted.set(item.times_painted());
                NSView::setNeedsDisplay(&button, true);
            }
        }),
        pause(),
        pause(),
        step("nor does a snapshot taken by macOS", {
            let painted = painted.clone();
            move |app| assert_eq!(app.status_item().times_painted(), painted.get())
        }),
        step("with a second display the ordinary title is used", |app| {
            app.set_can_draw_ticks(false);
            assert!(!app.status_item().is_ticking());
            let title = app.status_item().button(app.mtm).unwrap().title().to_string();
            assert_eq!(title, app.status_title());
            app.set_can_draw_ticks(true);
            assert!(app.status_item().is_ticking());
            let button = app.status_item().button(app.mtm).unwrap();
            assert!(button.accessibilityTitle().is_some_and(|t| t.to_string().contains("Colombo")));
        }),
        // Posted through the real notification centres, so this covers the
        // subscriptions as well as the handling.
        step("display sleep notification", |_| {
            // SAFETY: reading an AppKit constant.
            post_workspace(unsafe { NSWorkspaceScreensDidSleepNotification });
        }),
        step("nothing is redrawn while asleep", {
            let first = first.clone();
            move |app| {
                first.replace(app.status_title());
            }
        }),
        pause(),
        pause(),
        pause(),
        pause(),
        step("wake notification", {
            let first = first.clone();
            move |app| {
                assert_eq!(*first.borrow(), app.status_title());
                // SAFETY: reading an AppKit constant.
                post_workspace(unsafe { NSWorkspaceDidWakeNotification });
            }
        }),
        step("clocks are right again after waking", {
            let first = first.clone();
            move |app| assert_ne!(*first.borrow(), app.status_title())
        }),
        step("system clock and time zone notifications", |app| {
            // SAFETY: reading Foundation constants.
            for name in unsafe { [NSSystemClockDidChangeNotification, NSSystemTimeZoneDidChangeNotification] }
            {
                // SAFETY: neither notification carries an object.
                unsafe { NSNotificationCenter::defaultCenter().postNotificationName_object(name, None) };
            }
            app.update(|c| c.settings.show_seconds = false);
            assert!(!app.status_item().is_ticking());
        }),
        step("the popover is used: a clock chosen, both lists scrolled", {
            let place = place.clone();
            move |app| {
                add_more_clocks(app);
                if !app.popover().is_shown() {
                    app.toggle_popover();
                }
                let popover = app.popover();
                popover.select(app, Tab::Clocks);
                popover.clocks.table().select(12);
                set_scroll_offset(&popover.clocks.view, 3.5 * clock_list::ROW_HEIGHT);
                popover.select(app, Tab::Planner);
                set_scroll_offset(&popover.planner(app).scroll, 96.0);
                place.set((
                    popover.clocks.selected_id(),
                    scroll_offset(&popover.clocks.view),
                    scroll_offset(&popover.planner(app).scroll),
                ));
            }
        }),
        step("closing it", |app| app.popover().close()),
        pause(),
        step("a closed popover is kept for a moment", |app| assert!(app.has_popover())),
        Box::new(|_| std::thread::sleep(Duration::from_secs(10))),
        pause(),
        step("then freed, and opens again on the same tab", |app| {
            assert!(!app.has_popover());
            app.toggle_popover();
            assert_eq!(app.tab.get(), Tab::Planner);
            assert!(!app.popover().planner(app).view.isHidden());
        }),
        step("with the same clock chosen and both lists where they were", {
            let place = place.clone();
            move |app| {
                let (selected, clocks_offset, planner_offset) = place.get();
                assert!(
                    selected.is_some() && clocks_offset > 100.0 && planner_offset == 96.0,
                    "{:?}",
                    place.get()
                );
                let popover = app.popover();
                assert_eq!(scroll_offset(&popover.planner(app).scroll), planner_offset);
                popover.select(app, Tab::Clocks);
                assert_eq!(popover.clocks.selected_id(), selected);
                assert_eq!(scroll_offset(&popover.clocks.view), clocks_offset);
                popover.close();
            }
        }),
        // Closing takes half a second, and the ten seconds count from its end.
        pause(),
        pause(),
        Box::new(|_| std::thread::sleep(Duration::from_secs(10))),
        pause(),
        // The usual case: the list is put back before it has been laid out.
        Box::new(|app| {
            assert!(!app.has_popover());
            app.toggle_popover();
        }),
        step("and the same again when the clock list is shown first", move |app| {
            let (selected, clocks_offset, _) = place.get();
            let popover = app.popover();
            assert!(popover.is_shown() && app.tab.get() == Tab::Clocks);
            assert_eq!(popover.clocks.selected_id(), selected);
            assert_eq!(scroll_offset(&popover.clocks.view), clocks_offset);
        }),
        step("every control has a name for VoiceOver", |app| {
            let none: [&str; 0] = [];
            let popover = app.popover();
            assert_eq!(unnamed_controls(Some(popover.root.clone().into_super())), none, "clocks");
            popover.select(app, Tab::Planner);
            assert_eq!(unnamed_controls(Some(popover.root.clone().into_super())), none, "planner");
            app.show_settings();
            let settings = app.open_windows().0.unwrap();
            for tab in 0..4 {
                settings.tabs.setSelectedTabViewItemIndex(tab);
                assert_eq!(unnamed_controls(settings.window().contentView()), none, "settings tab {tab}");
            }
            settings.window().close();
        }),
    ]
}

/// With the five sample clocks, these make twenty.
const MORE_ZONES: [&str; 15] = [
    "America/New_York",
    "Europe/Paris",
    "Australia/Sydney",
    "Asia/Kolkata",
    "America/Sao_Paulo",
    "Africa/Cairo",
    "Asia/Singapore",
    "America/Los_Angeles",
    "Europe/Berlin",
    "Asia/Seoul",
    "Africa/Nairobi",
    "America/Denver",
    "Asia/Karachi",
    "Pacific/Auckland",
    "Europe/Madrid",
];

/// Prints where the parts of the menu bar item are: for looking into how
/// macOS displays it, which no test can see.
fn print_geometry(app: &Rc<App>) {
    let Some(button) = app.status_item().button(app.mtm) else { return };
    let f = |r: objc2_foundation::NSRect| {
        format!("({:.1}, {:.1}, {:.1} x {:.1})", r.origin.x, r.origin.y, r.size.width, r.size.height)
    };
    println!("--- thickness {:.1}", NSStatusBar::systemStatusBar().thickness());
    if let Some(screen) = NSScreen::mainScreen(app.mtm) {
        println!("screen {} visible {}", f(screen.frame()), f(screen.visibleFrame()));
    }
    if let Some(window) = button.window() {
        println!(
            "window {} scale {} on a screen {}",
            f(window.frame()),
            window.backingScaleFactor(),
            window.screen().is_some()
        );
    }
    println!(
        "button frame {} bounds {} flipped {} in window {}",
        f(button.frame()),
        f(button.bounds()),
        button.isFlipped(),
        f(button.convertRect_toView(button.bounds(), None))
    );
    if let Some(cell) = button.cell() {
        println!("title rect now {}", f(cell.titleRectForBounds(button.bounds())));
    }
    for view in button.subviews() {
        println!(
            "subview {} frame {} bounds {} flipped {} in window {}",
            view.class().name().to_string_lossy(),
            f(view.frame()),
            f(view.bounds()),
            view.isFlipped(),
            f(view.convertRect_toView(view.bounds(), None))
        );
        let Some(layer) = view.layer() else { continue };
        // SAFETY: reading the layers that the view made.
        let sublayers = unsafe { layer.sublayers() };
        for sub in sublayers.iter().flat_map(|all| all.iter()).take(2) {
            println!("  sublayer frame {}", f(sub.frame()));
        }
        let mut next = Some(layer);
        while let Some(layer) = next {
            println!(
                "  layer {} frame {} bounds {} flipped {}",
                layer.class().name().to_string_lossy(),
                f(layer.frame()),
                f(layer.bounds()),
                layer.isGeometryFlipped()
            );
            next = layer.superlayer();
        }
    }
}

/// Compares the menu bar text with the system clock every few seconds, for
/// `scripts/soak.py`. Nothing is checked while the Mac sleeps, so a gap between
/// two checks is a sleep, and the next check shows what the app did on waking.
///
/// The app stops its timer while the display is dark, so an old text is
/// `paused` then, and `WRONG` only when the display is on.
fn watch(app: Rc<App>, is_second_look: bool) {
    let now = Utc::now();
    let shown = app.status_title();
    let at = |seconds| {
        noonline_core::format::menu_bar(&app.config(), &app.zones, now - TimeDelta::seconds(seconds))
    };
    // Still showing the second before is fine: this may run just ahead of the app's own timer.
    let is_right = [0, 1].into_iter().any(|back| at(back).unwrap_or_default() == shown);
    // Asked of Core Graphics and not of the app, whose own idea of it is part of what is checked.
    let is_dark = CGDisplayIsAsleep(CGMainDisplayID());
    // A check can come in the moment of waking, before the app hears of it,
    // so a wrong text gets a second look before it counts.
    let is_settled = is_right || is_second_look || is_dark;
    if is_settled {
        let place = match (is_dark, is_on_screen(&app)) {
            (true, _) => "display off",
            (false, true) => "on screen",
            (false, false) => "hidden by macOS",
        };
        let result = match (is_right, is_dark) {
            (true, _) => "ok",
            (false, true) => "paused",
            (false, false) => "WRONG",
        };
        println!("check {} {place} {result}", now.timestamp());
        if !is_right && !is_dark {
            println!("  shown {shown:?}, expected {:?}", at(0));
        }
    }
    let wait = if is_settled { 20.0 } else { 2.0 };
    let timer = Rc::new(OneShot::default());
    let keep = timer.clone();
    timer.set(Some(Duration::from_secs_f64(wait)), move || {
        let _ = &keep;
        watch(app.clone(), !is_settled);
    });
}

/// Prints a line whenever somebody uses the copy: a popover, window or menu
/// of it opens. A long run sits in a real menu bar, and its memory and energy
/// mean something else after a click.
fn report_use() {
    let center = NSNotificationCenter::defaultCenter();
    // SAFETY: reading AppKit string constants.
    let names = unsafe {
        [NSPopoverDidShowNotification, NSWindowDidBecomeKeyNotification, NSMenuDidBeginTrackingNotification]
    };
    for name in names {
        let block = RcBlock::new(|_: NonNull<NSNotification>| println!("used {}", Utc::now().timestamp()));
        // SAFETY: the block is not `Send`, but the main queue guarantees that
        // it only runs on the main thread, where it was created.
        let token = unsafe {
            center.addObserverForName_object_queue_usingBlock(
                Some(name),
                None,
                Some(&NSOperationQueue::mainQueue()),
                &block,
            )
        };
        // The subscription lasts as long as the copy.
        std::mem::forget(token);
    }
}

/// Lists the controls under `view` that VoiceOver would have no words for: no
/// label, no title and no text of their own. Scroll areas, tab views and boxes
/// are left out: they hold or decorate controls and are not controls themselves.
fn unnamed_controls(view: Option<Retained<NSView>>) -> Vec<String> {
    let mut found = Vec::new();
    if let Some(view) = view {
        add_unnamed_controls(&view, &mut found);
    }
    found
}

fn add_unnamed_controls(view: &NSView, found: &mut Vec<String>) {
    if view.isHidden() {
        return;
    }
    let class = view.class().name().to_string_lossy().into_owned();
    let is_structure = ["NSScrollView", "NSScroller", "NSTabView", "NSBox"].contains(&class.as_str());
    let is_text = view.downcast_ref::<NSTextField>().is_some_and(|field| !field.isEditable());
    let is_image = view.downcast_ref::<NSImageView>().is_some();
    let text = |text: Option<Retained<NSString>>| text.is_some_and(|t| !t.to_string().trim().is_empty());
    if view.isAccessibilityElement() && !is_structure && !is_text && !is_image {
        let has_name = text(view.accessibilityLabel())
            || text(view.accessibilityTitle())
            || view.downcast_ref::<NSButton>().is_some_and(|button| text(Some(button.title())))
            || view.downcast_ref::<NSTextField>().is_some_and(|field| text(field.placeholderString()));
        if !has_name {
            found.push(class);
        }
    }
    for child in view.subviews() {
        add_unnamed_controls(&child, found);
    }
}

/// Adds the app to the login items and removes it again. Only from inside an
/// app bundle, and only if it is not a login item already: removing it would
/// undo the user's own choice.
fn login_item_round_trip() {
    use crate::platform::login_item::{self, Status};
    let status = || match login_item::status() {
        Status::Off => "off",
        Status::On => "on",
        Status::NeedsApproval => "needs approval",
    };
    println!("login item at first: {}", status());
    if status() != "off" {
        println!("left alone");
        return;
    }
    println!("adding: {:?}; then: {}", login_item::set_enabled(true), status());
    println!("removing: {:?}; then: {}", login_item::set_enabled(false), status());
}

/// macOS gives an item that finds no room in the menu bar a place off every
/// screen. The app runs on as usual, but nothing of it is displayed.
fn is_on_screen(app: &Rc<App>) -> bool {
    let window = app.status_item().button(app.mtm).and_then(|button| button.window());
    window.is_some_and(|window| window.screen().is_some())
}

fn add_more_clocks(app: &Rc<App>) {
    app.update(|c| {
        for zone in MORE_ZONES {
            c.add(places::for_zone(zone), false);
        }
    });
}

/// Leaves the app in a given state for `scripts/bench.py`.
fn scenario(name: &str) -> Vec<Step> {
    if name == "login-item" {
        return vec![Box::new(|_| login_item_round_trip())];
    }
    if name == "geometry" {
        // With the settings as they are, from the first moment after launch.
        let mut steps: Vec<Step> = vec![Box::new(print_geometry)];
        steps.extend((0..6).map(|_| pause()));
        steps.push(Box::new(print_geometry));
        steps.push(Box::new(|app| {
            let item = app.status_item();
            let button = item.button(app.mtm).unwrap();
            if item.is_ticking() {
                let ours = pixels(&button);
                let text = item.shown();
                item.update(Some(text.clone()), Pace::Slow);
                compare(&pixels(&button), &ours, &text);
                println!("the ticking text is where an ordinary title would be");
            }
            println!("the text was measured {} time(s)", item.times_started());
        }));
        return steps;
    }
    if name == "watch" {
        // With the settings as they are: `scripts/soak.py` chooses them.
        return vec![Box::new(|app| {
            report_use();
            watch(app.clone(), false);
        })];
    }
    let open: Step = Box::new(|app| {
        if !app.popover().is_shown() {
            app.toggle_popover();
        }
    });
    let close: fn() -> Step = || Box::new(|app| app.popover().close());
    // The popover takes longer to close than the time between two steps.
    let cycle = |rounds: usize| {
        (0..rounds).flat_map(move |_| {
            let open: Step = Box::new(|app| {
                assert!(!app.popover().is_shown(), "still closing");
                app.toggle_popover();
                assert!(app.popover().is_shown());
            });
            [open, close(), pause()]
        })
    };
    let mut steps: Vec<Step> = vec![step("sample", sample), pause()];
    match name {
        "popover" => steps.push(open),
        "planner" => {
            steps.extend([open, Box::new(|app: &Rc<App>| app.popover().select(app, Tab::Planner)) as Step])
        }
        "planner20" => steps.extend([
            Box::new(add_more_clocks) as Step,
            open,
            Box::new(|app: &Rc<App>| app.popover().select(app, Tab::Planner)),
        ]),
        "settings" => steps.push(Box::new(|app| app.show_settings())),
        "add" => steps.push(Box::new(|app| app.show_add_clock())),
        "all" => steps.push(Box::new(|app| {
            app.show_settings();
            app.show_add_clock();
            app.show_edit_clock(app.config().clocks[0].id);
            app.toggle_popover();
        })),
        "closed" => steps.extend([open, pause(), close()]),
        "used" => steps = popover_memory(),
        "recreate" => {
            let timed_open = |kind: &'static str| -> Step {
                Box::new(move |app| {
                    let start = std::time::Instant::now();
                    app.toggle_popover();
                    println!("{kind} popover opened in {:.1} ms", start.elapsed().as_secs_f64() * 1000.0);
                })
            };
            for round in 1..=30 {
                steps.extend([timed_open("new"), close(), pause(), timed_open("kept"), close(), pause()]);
                steps.push(Box::new(move |app| {
                    app.free_popover();
                    print_memory(&format!("popover built and freed {round} times"));
                }));
            }
        }
        // "cycle100", "cycle1000": the popover opened and closed that often.
        _ => match name.strip_prefix("cycle").and_then(|rounds| rounds.parse().ok()) {
            Some(rounds) => steps.extend(cycle(rounds)),
            None => panic!("unknown scenario {name}"),
        },
    }
    steps
}

/// Everyday use: the popover and planner, opened and closed.
fn popover_memory() -> Vec<Step> {
    let mut steps = vec![step("sample", sample)];
    for _ in 0..5 {
        steps.push(Box::new(|app| app.toggle_popover()));
        steps.push(Box::new(|app| app.popover().select(app, Tab::Planner)));
        steps.push(Box::new(|app| {
            app.popover().select(app, Tab::Clocks);
            app.popover().close();
        }));
    }
    steps.push(Box::new(|_| print_memory("popover just closed")));
    // Longer than a closed popover is kept.
    steps.extend((0..45).map(|_| pause()));
    steps.push(Box::new(|_| print_memory("15 seconds later")));
    steps
}

fn soak() -> Vec<Step> {
    let mut steps = vec![step("sample", |app| {
        sample(app);
        print_memory("at start");
    })];
    for round in 1..=24 {
        steps.push(Box::new(|app| {
            app.show_settings();
            app.show_add_clock();
            app.show_edit_clock(app.config().clocks[0].id);
            app.toggle_popover();
        }));
        steps.push(Box::new(|app| {
            app.popover().select(app, Tab::Planner);
            app.popover().select(app, Tab::Clocks);
            let (settings, add, edit) = app.open_windows();
            settings.unwrap().window().close();
            add.unwrap().close();
            edit.unwrap().close();
            app.popover().close();
        }));
        steps.push(Box::new(move |app| {
            let (settings, add, edit) = app.open_windows();
            assert!(settings.is_none() && add.is_none() && edit.is_none(), "closed windows are freed");
            if round % 6 == 0 {
                print_memory(&format!("after {round} rounds"));
            }
        }));
    }
    steps
}

fn print_memory(when: &str) {
    let id = std::process::id().to_string();
    let output = std::process::Command::new("footprint").args(["-p", &id]).output().unwrap();
    let text = String::from_utf8_lossy(&output.stdout).into_owned();
    let line = text.lines().find_map(|l| l.split_once("Footprint: ")).map_or("unknown", |(_, m)| m);
    println!("{when}: {}", line.split(" (").next().unwrap_or(line));
}

fn screenshots(directory: PathBuf) -> Vec<Step> {
    std::fs::create_dir_all(&directory).unwrap();
    let mut steps: Vec<Step> = Vec::new();
    for theme in [Theme::Light, Theme::Dark] {
        let suffix = if theme == Theme::Light { "light" } else { "dark" };
        let to = |name: &str| directory.join(format!("{name}-{suffix}.png"));
        steps.push(Box::new(move |app| {
            sample(app);
            app.update(|c| c.settings.theme = theme);
            app.plan(None);
        }));
        // Activation right after launch can close a popover, so open it later.
        steps.push(Box::new(|app| {
            if !app.popover().is_shown() {
                app.toggle_popover();
            }
            app.popover().select(app, Tab::Clocks);
        }));
        let path = to("clocks");
        steps.push(Box::new(move |app| {
            assert!(app.popover().is_shown());
            save(&app.popover().root, &path);
        }));
        steps.push(Box::new(|app| {
            app.popover().select(app, Tab::Planner);
            // A weekday afternoon that has an overlap to show.
            let monday = Utc::now() + TimeDelta::days(7);
            let days = i64::from(chrono::Datelike::weekday(&monday).num_days_from_monday());
            app.plan(Some(monday - TimeDelta::days(days)));
            app.popover().planner(app).timeline.move_to_fraction(0.8125);
        }));
        let path = to("planner");
        steps.push(Box::new(move |app| {
            assert!(app.popover().is_shown());
            save(&app.popover().root, &path);
        }));
        for (index, name) in ["general", "menu-bar", "clocks", "configuration"].into_iter().enumerate() {
            steps.push(Box::new(move |app| {
                app.show_settings();
                app.open_windows().0.unwrap().tabs.setSelectedTabViewItemIndex(index as isize);
            }));
            let path = to(&format!("settings-{name}"));
            steps.push(Box::new(move |app| save_window(app.open_windows().0.unwrap().window(), &path)));
        }
        steps.push(Box::new(|app| {
            app.show_add_clock();
            let window = app.open_windows().1.unwrap();
            window.field.setStringValue(&s("san"));
            window.search();
        }));
        let path = to("add-clock");
        steps.push(Box::new(move |app| save_window(app.open_windows().1.unwrap().window(), &path)));
        steps.push(Box::new(|app| {
            let id = app.config().clocks[2].id;
            app.show_edit_clock(id);
            let window = app.open_windows().2.unwrap();
            set_checked(&window.custom_hours, false);
        }));
        let path = to("edit-clock");
        steps.push(Box::new(move |app| save_window(app.open_windows().2.unwrap().window(), &path)));
        steps.push(Box::new(|app| {
            let (settings, add, edit) = app.open_windows();
            settings.unwrap().window().close();
            add.unwrap().close();
            edit.unwrap().close();
        }));
    }
    steps
}

/// Includes the title bar, which belongs to the frame view.
fn save_window(window: &NSWindow, path: &Path) {
    // SAFETY: walking up the view tree without changing it.
    let frame = window.contentView().and_then(|v| unsafe { v.superview() });
    if let Some(frame) = frame {
        save(&frame, path);
    }
}

fn save(view: &NSView, path: &Path) {
    let bounds = view.bounds();
    let image = view.bitmapImageRepForCachingDisplayInRect(bounds).expect("a bitmap");
    let context = NSGraphicsContext::graphicsContextWithBitmapImageRep(&image).expect("a context");
    // Popovers and windows draw their background outside the view tree.
    NSGraphicsContext::saveGraphicsState_class();
    NSGraphicsContext::setCurrentContext(Some(&context));
    view.effectiveAppearance().performAsCurrentDrawingAppearance(&block2::StackBlock::new(move || {
        NSColor::windowBackgroundColor().setFill();
        NSBezierPath::fillRect(bounds);
    }));
    NSGraphicsContext::restoreGraphicsState_class();
    view.cacheDisplayInRect_toBitmapImageRep(bounds, &image);
    // SAFETY: an empty property dictionary is valid for PNG.
    let data =
        unsafe { image.representationUsingType_properties(NSBitmapImageFileType::PNG, &NSDictionary::new()) };
    let written =
        data.is_some_and(|d| d.writeToFile_atomically(&NSString::from_str(&path.to_string_lossy()), true));
    assert!(written, "{}", path.display());
    println!("saved {}", path.display());
}
