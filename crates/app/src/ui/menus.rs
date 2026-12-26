//! The main menu, quick actions and per-clock menus.

use std::rc::Rc;

use objc2::rc::Retained;
use objc2::runtime::Sel;
use objc2::{MainThreadMarker, MainThreadOnly, sel};
use objc2_app_kit::{
    NSApplication, NSControlStateValueOff, NSControlStateValueOn, NSEventModifierFlags, NSMenu, NSMenuItem,
};

use super::widgets::s;
use crate::app::App;
use crate::platform::action::on_choose;

fn item(title: &str, key: &str, mtm: MainThreadMarker, action: impl Fn() + 'static) -> Retained<NSMenuItem> {
    let item = standard_item(title, None, key, mtm);
    on_choose(&item, action);
    item
}

/// An item handled by whichever view has the keyboard focus.
fn standard_item(title: &str, action: Option<Sel>, key: &str, mtm: MainThreadMarker) -> Retained<NSMenuItem> {
    // SAFETY: the selectors used below are standard AppKit actions.
    unsafe {
        NSMenuItem::initWithTitle_action_keyEquivalent(NSMenuItem::alloc(mtm), &s(title), action, &s(key))
    }
}

fn submenu(title: &str, items: &[Retained<NSMenuItem>], mtm: MainThreadMarker) -> Retained<NSMenuItem> {
    let parent = standard_item(title, None, "", mtm);
    parent.setSubmenu(Some(&menu(title, items, mtm)));
    parent
}

fn menu(title: &str, items: &[Retained<NSMenuItem>], mtm: MainThreadMarker) -> Retained<NSMenu> {
    let menu = NSMenu::initWithTitle(NSMenu::alloc(mtm), &s(title));
    for item in items {
        menu.addItem(item);
    }
    menu
}

/// Builds an item whose action receives the app.
fn app_item(app: &Rc<App>, title: &str, key: &str, action: fn(&Rc<App>)) -> Retained<NSMenuItem> {
    let handle = app.clone();
    item(title, key, app.mtm, move || action(&handle))
}

/// Never visible for an app without a Dock icon, but it supplies the keyboard
/// shortcuts for windows and text fields.
pub fn install_main_menu(app: &Rc<App>) {
    let mtm = app.mtm;
    let main = menu(
        "",
        &[
            submenu(
                "Noonline",
                &[
                    app_item(app, "Settings…", ",", App::show_settings),
                    app_item(app, "Quit Noonline", "q", |a| a.quit()),
                ],
                mtm,
            ),
            submenu(
                "File",
                &[
                    app_item(app, "Add Clock…", "n", App::show_add_clock),
                    standard_item("Close", Some(sel!(performClose:)), "w", mtm),
                ],
                mtm,
            ),
            submenu(
                "Edit",
                &[
                    standard_item("Undo", Some(sel!(undo:)), "z", mtm),
                    standard_item("Redo", Some(sel!(redo:)), "Z", mtm),
                    standard_item("Cut", Some(sel!(cut:)), "x", mtm),
                    standard_item("Copy", Some(sel!(copy:)), "c", mtm),
                    standard_item("Paste", Some(sel!(paste:)), "v", mtm),
                    standard_item("Select All", Some(sel!(selectAll:)), "a", mtm),
                ],
                mtm,
            ),
        ],
        mtm,
    );
    NSApplication::sharedApplication(mtm).setMainMenu(Some(&main));
}

pub fn quick_actions(app: &Rc<App>) -> Retained<NSMenu> {
    let mtm = app.mtm;
    menu(
        "Quick Actions",
        &[
            app_item(app, "Copy Current Time", "", |a| a.copy_current_time()),
            app_item(app, "Copy All Clocks", "", |a| a.copy_all_clocks()),
            app_item(app, "Copy Meeting Times", "", |a| a.copy_schedule()),
            NSMenuItem::separatorItem(mtm),
            app_item(app, "Reset Planner to Now", "", |a| a.plan(None)),
            NSMenuItem::separatorItem(mtm),
            app_item(app, "Add Clock…", "n", App::show_add_clock),
            app_item(app, "Settings…", ",", App::show_settings),
            NSMenuItem::separatorItem(mtm),
            app_item(app, "Quit Noonline", "q", |a| a.quit()),
        ],
        mtm,
    )
}

pub fn clock_actions(app: &Rc<App>, id: u32) -> Option<Retained<NSMenu>> {
    let mtm = app.mtm;
    let config = app.config();
    let clock = config.clock(id)?;
    let position = config.ordered_clocks().position(|c| c.id == id)?;
    let on = |title: &str, action: fn(&Rc<App>, u32)| {
        let app = app.clone();
        item(title, "", mtm, move || action(&app, id))
    };
    let checked = |item: Retained<NSMenuItem>, checked| {
        item.setState(if checked { NSControlStateValueOn } else { NSControlStateValueOff });
        item
    };
    let to = |title: &str, target: Option<usize>, key: char| {
        let item = match target {
            Some(target) => {
                let app = app.clone();
                item(title, "", mtm, move || {
                    app.update(|c| c.move_to(id, target));
                })
            }
            // No action leaves the item disabled.
            None => standard_item(title, None, "", mtm),
        };
        item.setKeyEquivalent(&s(&key.to_string()));
        item.setKeyEquivalentModifierMask(NSEventModifierFlags::Option);
        item
    };
    // Movement stays within the pinned or unpinned group.
    let same_group = |p: Option<usize>| {
        p.filter(|p| config.ordered_clocks().nth(*p).is_some_and(|c| c.pinned == clock.pinned))
    };
    Some(menu(
        "",
        &[
            on("Copy Time", |a, id| a.copy_clock(id)),
            on("Edit…", App::show_edit_clock),
            NSMenuItem::separatorItem(mtm),
            checked(on("Show in Menu Bar", toggle_menu_bar), clock.in_menu_bar),
            checked(on("Pin to Top", toggle_pin), clock.pinned),
            to("Move Up", same_group(position.checked_sub(1)), '\u{F700}'),
            to("Move Down", same_group(Some(position + 1)), '\u{F701}'),
            NSMenuItem::separatorItem(mtm),
            on("Remove", remove_clock),
        ],
        mtm,
    ))
}

fn toggle_menu_bar(app: &Rc<App>, id: u32) {
    app.update(|c| {
        if let Some(clock) = c.clock_mut(id) {
            clock.in_menu_bar = !clock.in_menu_bar;
        }
    });
}

pub fn toggle_pin(app: &Rc<App>, id: u32) {
    app.update(|c| {
        if let Some(clock) = c.clock_mut(id) {
            clock.pinned = !clock.pinned;
        }
    });
}

pub fn remove_clock(app: &Rc<App>, id: u32) {
    let config = app.config();
    let Some(clock) = config.clock(id) else { return };
    let message = "Its name and working hours will be lost.";
    if app.dialogs(|d| d.confirm(&format!("Remove “{}”?", clock.name), message, "Remove")) {
        app.update(|c| c.remove(id));
    }
}
