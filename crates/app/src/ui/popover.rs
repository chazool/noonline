//! The window under the menu bar item: clocks and meeting planner.

use std::cell::{Cell, OnceCell};
use std::rc::Rc;

use chrono::{DateTime, Utc};
use objc2::MainThreadOnly;
use objc2::rc::Retained;
use objc2_app_kit::*;
use objc2_foundation::{NSRectEdge, NSSize};

use super::clock_list::{self, ClockList};
use super::list::pop_up;
use super::menus;
use super::planner::Planner;
use super::widgets::*;
use super::window::{self, CloseObserver};
use crate::app::App;
use crate::platform;
use crate::platform::action::{on_action, on_use};

const WIDTH: f64 = 460.0;
/// Rows visible before the list scrolls.
const VISIBLE_ROWS: usize = 8;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tab {
    Clocks,
    Planner,
}

/// What a popover shows that is not part of the settings. `App` keeps it
/// while no popover exists.
#[derive(Clone, Copy, Default)]
pub struct Place {
    selected: Option<u32>,
    clocks_offset: f64,
    planner_offset: f64,
}

pub struct Popover {
    popover: Retained<NSPopover>,
    pub root: Retained<NSStackView>,
    tabs: Retained<NSSegmentedControl>,
    pub clocks: Rc<ClockList>,
    clocks_height: Retained<NSLayoutConstraint>,
    empty: Retained<NSStackView>,
    /// Built when its tab is first chosen.
    planner: OnceCell<Planner>,
    /// Whether each list has been shown, and so put back where it was.
    clocks_shown: Cell<bool>,
    planner_shown: Cell<bool>,
    _observer: Retained<CloseObserver>,
}

impl Popover {
    pub fn new(app: &Rc<App>) -> Popover {
        let mtm = app.mtm;
        let tabs = segmented(&["Clocks", "Planner"], NSSegmentSwitchTracking::SelectOne, mtm);
        tabs.setSelectedSegment(0);
        tabs.setAccessibilityLabel(Some(&s("View")));
        for segment in 0..2 {
            tabs.setWidth_forSegment(84.0, segment);
        }
        {
            let app = app.clone();
            on_use(&tabs, move |tabs: &NSSegmentedControl| {
                let tab = if tabs.selectedSegment() == 1 { Tab::Planner } else { Tab::Clocks };
                app.popover().select(&app, tab);
            });
        }
        let add = icon_button("plus", "Add clock", mtm);
        {
            let app = app.clone();
            on_action(&add, move || app.show_add_clock());
        }
        let more = icon_button("ellipsis.circle", "Quick actions", mtm);
        {
            let app = app.clone();
            on_use(&more, move |button: &NSButton| pop_up(&menus::quick_actions(&app), button));
        }
        for button in [&add, &more] {
            fix_width(button, 24.0);
        }
        // Equal gravity areas keep the tabs centred between the two buttons.
        let header = NSStackView::new(mtm);
        header.addView_inGravity(&add, NSStackViewGravity::Leading);
        header.addView_inGravity(&tabs, NSStackViewGravity::Center);
        header.addView_inGravity(&more, NSStackViewGravity::Trailing);
        insets(&header, 0.0, MARGIN);
        fix_width(&header, WIDTH);
        fix_height(&header, 48.0);

        let clocks = ClockList::new(app);
        fix_width(&clocks.view, WIDTH);
        let clocks_height = clocks.view.heightAnchor().constraintEqualToConstant(100.0);
        clocks_height.setActive(true);

        let empty = {
            let app = app.clone();
            let text = label("No clocks yet", mtm);
            text.setTextColor(Some(&NSColor::secondaryLabelColor()));
            column(&[&text, &button("Add Clock…", mtm, move || app.show_add_clock())], 10.0, mtm)
        };
        empty.setAlignment(NSLayoutAttribute::CenterX);
        insets(&empty, 36.0, MARGIN);
        fix_width(&empty, WIDTH);

        let line = separator(mtm);
        fix_width(&line, WIDTH);
        let root = column(&[&header, &line, &clocks.view, &empty], 0.0, mtm);

        let controller = NSViewController::new(mtm);
        controller.setView(&root);
        let popover = NSPopover::init(NSPopover::alloc(mtm));
        popover.setBehavior(NSPopoverBehavior::Transient);
        popover.setContentViewController(Some(&controller));
        let observer = {
            let app = app.clone();
            window::on_popover_close(&popover, move || app.popover_closed())
        };

        let this = Popover {
            popover,
            root,
            tabs,
            clocks,
            clocks_height,
            empty,
            planner: OnceCell::new(),
            clocks_shown: Cell::new(false),
            planner_shown: Cell::new(false),
            _observer: observer,
        };
        if let Some(id) = app.place.get().selected {
            this.clocks.select_id(id);
        }
        this.select(app, app.tab.get());
        this
    }

    /// Where the user is, to return to in a later popover.
    pub fn place(&self, app: &App) -> Place {
        // A list that was never shown here is still where it was.
        let old = app.place.get();
        let offset = |shown: &Cell<bool>, scroll: Option<&NSScrollView>| {
            scroll.filter(|_| shown.get()).map(scroll_offset)
        };
        Place {
            selected: self.clocks.selected_id(),
            clocks_offset: offset(&self.clocks_shown, Some(&self.clocks.view)).unwrap_or(old.clocks_offset),
            planner_offset: offset(&self.planner_shown, self.planner.get().map(|p| &*p.scroll))
                .unwrap_or(old.planner_offset),
        }
    }

    /// Scrolls a list back to where it was, the first time it is shown. A
    /// hidden list has no size yet, so this cannot be done sooner.
    fn return_to_place(&self, app: &Rc<App>, tab: Tab) {
        let place = app.place.get();
        match tab {
            Tab::Clocks if !self.clocks_shown.replace(true) => {
                set_scroll_offset(&self.clocks.view, place.clocks_offset);
            }
            Tab::Planner if !self.planner_shown.replace(true) => {
                set_scroll_offset(&self.planner(app).scroll, place.planner_offset);
            }
            _ => {}
        }
    }

    pub fn is_shown(&self) -> bool {
        self.popover.isShown()
    }

    pub fn show(&self, app: &Rc<App>, button: &NSStatusBarButton) {
        self.popover.setAppearance(app.appearance().as_deref());
        self.update(app, Utc::now());
        app.need_main_menu();
        platform::activate(app.mtm);
        self.popover.showRelativeToRect_ofView_preferredEdge(button.bounds(), button, NSRectEdge::MinY);
        self.focus(app);
    }

    pub fn close(&self) {
        // SAFETY: a nil sender is allowed.
        unsafe { self.popover.performClose(None) };
    }

    pub fn select(&self, app: &Rc<App>, tab: Tab) {
        app.tab.set(tab);
        if tab == Tab::Planner {
            match self.planner.get() {
                Some(planner) => planner.reload(app),
                None => _ = self.planner(app),
            }
        }
        self.tabs.setSelectedSegment(if tab == Tab::Planner { 1 } else { 0 });
        self.update(app, Utc::now());
        self.layout(app);
        self.return_to_place(app, tab);
        self.focus(app);
    }

    pub fn planner(&self, app: &Rc<App>) -> &Planner {
        self.planner.get_or_init(|| {
            let planner = Planner::new(app, WIDTH);
            self.root.addArrangedSubview(&planner.view);
            planner
        })
    }

    /// Puts the keyboard where it is most useful for the current tab.
    fn focus(&self, app: &Rc<App>) {
        let view: &NSView = match app.tab.get() {
            Tab::Clocks => self.clocks.table(),
            Tab::Planner => &self.planner(app).timeline,
        };
        if let Some(window) = self.root.window() {
            window.makeKeyWindow();
            window.makeFirstResponder(Some(view));
        }
    }

    pub fn reload(&self, app: &Rc<App>) {
        self.popover.setAppearance(app.appearance().as_deref());
        self.clocks.reload(app);
        if app.tab.get() == Tab::Planner {
            self.planner(app).reload(app);
        }
        self.layout(app);
    }

    /// Only the visible tab does any work.
    pub fn update(&self, app: &Rc<App>, now: DateTime<Utc>) {
        match app.tab.get() {
            Tab::Clocks => self.clocks.update(app, now),
            Tab::Planner => self.planner(app).update(app, now),
        }
    }

    fn layout(&self, app: &Rc<App>) {
        let count = app.config().clocks.len();
        let clocks = app.tab.get() == Tab::Clocks;
        self.clocks.view.setHidden(!clocks || count == 0);
        self.empty.setHidden(!clocks || count > 0);
        if let Some(planner) = self.planner.get() {
            planner.view.setHidden(clocks);
        }
        // Inset tables add 10 points above and below their rows.
        let rows = count.min(VISIBLE_ROWS) as f64;
        self.clocks_height.setConstant(rows * clock_list::ROW_HEIGHT + 20.0);
        self.root.layoutSubtreeIfNeeded();
        self.popover.setContentSize(NSSize::new(WIDTH, self.root.fittingSize().height));
    }
}
