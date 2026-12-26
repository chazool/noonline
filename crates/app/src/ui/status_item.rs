//! The menu bar item.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use objc2::rc::Retained;
use objc2::{MainThreadMarker, MainThreadOnly};
use objc2_app_kit::*;

use super::ticking_text::TickingText;
use super::widgets::{s, symbol};
use crate::app::App;
use crate::platform::action::on_action;

pub struct StatusItem {
    item: Retained<NSStatusItem>,
    shown: RefCell<Option<Option<String>>>,
    /// Present while seconds are drawn without going through the title.
    ticking: RefCell<Option<Retained<TickingText>>>,
    /// What the ticking text was placed for.
    placed: Cell<Option<Placement>>,
    minute: Cell<i64>,
    /// How often the ticking text has been measured and built, for tests.
    #[cfg(feature = "dev-tools")]
    started: Cell<u32>,
}

/// Where AppKit puts a title in the button, and what was seen to decide it.
/// The ticking text is drawn at that place, and has to move when it changes.
#[derive(Clone, Copy, PartialEq)]
struct Placement {
    title_top: f64,
    frame: Frame,
}

/// The button's size and the height of the status bar's window, which is the
/// menu bar's.
#[derive(Clone, Copy, PartialEq)]
struct Frame {
    width: f64,
    height: f64,
    bar_height: f64,
}

/// How the text will change.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Pace {
    /// Once a minute or less: an ordinary title.
    Slow,
    /// Every second. Carries the current minute.
    Ticking(i64),
}

impl StatusItem {
    pub fn new(mtm: MainThreadMarker) -> Self {
        let item = NSStatusBar::systemStatusBar().statusItemWithLength(NSVariableStatusItemLength);
        item.setAutosaveName(Some(&s("Noonline")));
        if let Some(button) = item.button(mtm) {
            // Fixed-width digits stop the menu bar shifting every minute.
            // SAFETY: reading an AppKit constant.
            let weight = unsafe { NSFontWeightRegular };
            button.setFont(Some(&NSFont::monospacedDigitSystemFontOfSize_weight(
                NSFont::systemFontSize(),
                weight,
            )));
            button.setToolTip(Some(&s("Noonline — world clocks")));
            button.sendActionOn(NSEventMask::LeftMouseUp | NSEventMask::RightMouseUp);
        }
        StatusItem {
            item,
            shown: RefCell::new(None),
            ticking: RefCell::new(None),
            placed: Cell::new(None),
            minute: Cell::new(0),
            #[cfg(feature = "dev-tools")]
            started: Cell::new(0),
        }
    }

    pub fn connect(&self, app: &Rc<App>) {
        let Some(button) = self.button(app.mtm) else { return };
        let app = app.clone();
        on_action(&button, move || {
            let event = NSApplication::sharedApplication(app.mtm).currentEvent();
            let wants_menu = event.is_some_and(|e| {
                e.r#type() == NSEventType::RightMouseUp
                    || e.modifierFlags().contains(NSEventModifierFlags::Control)
            });
            if wants_menu { app.show_status_menu() } else { app.toggle_popover() }
        });
    }

    pub fn button(&self, mtm: MainThreadMarker) -> Option<Retained<NSStatusBarButton>> {
        self.item.button(mtm)
    }

    /// Shows text, or the app's symbol when no clock is in the menu bar.
    pub fn update(&self, text: Option<String>, pace: Pace) {
        let is_ticking = self.ticking.borrow().is_some();
        let wants_ticking = pace != Pace::Slow && text.is_some();
        if self.shown.borrow().as_ref() == Some(&text) && is_ticking == wants_ticking {
            return;
        }
        let Some(mtm) = MainThreadMarker::new() else { return };
        if let Some(button) = self.button(mtm) {
            match (&text, pace) {
                (Some(text), Pace::Ticking(minute)) => self.tick(&button, text, minute),
                (Some(text), Pace::Slow) => {
                    self.stop_ticking(&button);
                    self.show_title(&button, text);
                }
                (None, _) => {
                    self.stop_ticking(&button);
                    button.setTitle(&s(""));
                    button.setImage(symbol("sun.horizon", "Noonline world clocks").as_deref());
                    button.setImagePosition(NSCellImagePosition::ImageOnly);
                }
            }
        }
        self.shown.replace(Some(text));
    }

    fn show_title(&self, button: &NSStatusBarButton, text: &str) {
        // Setting even an empty image makes AppKit measure the item again.
        if button.image().is_some() {
            button.setImage(None);
        }
        button.setImagePosition(NSCellImagePosition::NoImage);
        button.setTitle(&s(text));
    }

    /// `None` until macOS has given the item its place in the menu bar: until
    /// then the status bar's window has no height, and AppKit answers the
    /// question of where a title goes with a place that it will not use.
    fn frame(button: &NSStatusBarButton) -> Option<Frame> {
        let bar_height = button.window()?.frame().size.height;
        let size = button.bounds().size;
        (bar_height > 0.0).then_some(Frame { width: size.width, height: size.height, bar_height })
    }

    /// Where a title would sit in the button as it is now.
    fn placement(button: &NSStatusBarButton) -> Option<Placement> {
        let frame = Self::frame(button)?;
        let title = button.cell()?.titleRectForBounds(button.bounds());
        Some(Placement { title_top: title.origin.y, frame })
    }

    fn tick(&self, button: &NSStatusBarButton, text: &str, minute: i64) {
        let is_new_minute = self.minute.replace(minute) != minute;
        // The text was measured once, and is measured again when its place
        // has changed. Every tick looks at what is cheap to look at. Asking
        // AppKit where a title would go is a tenth of a tick's work, so that
        // is done once a minute.
        let is_in_place = self.placed.get().is_some_and(|placed| {
            if is_new_minute {
                Self::placement(button) == Some(placed)
            } else {
                Self::frame(button) == Some(placed.frame)
            }
        });
        let updated = is_in_place && self.ticking.borrow().as_ref().is_some_and(|t| t.update_digits(text));
        if !updated {
            self.start_ticking(button, text);
        } else if is_new_minute {
            // macOS shows its own snapshot of the item while Spaces change.
            // Displaying the button takes a new one; once a minute keeps the
            // time in it right.
            NSView::setNeedsDisplay(button, true);
        }
        // VoiceOver reads this in place of the emptied title.
        button.setAccessibilityTitle(Some(&s(text)));
    }

    /// Lets AppKit place an ordinary title, then draws the same text on top of
    /// the emptied button.
    fn start_ticking(&self, button: &NSStatusBarButton, text: &str) {
        self.stop_ticking(button);
        self.show_title(button, text);
        // Without a place in the menu bar the title stays an ordinary one,
        // which AppKit puts right when it displays it. The next tick tries again.
        if Self::frame(button).is_none() {
            return;
        }
        let (Some(cell), Some(font)) = (button.cell(), button.font()) else { return };
        let bounds = button.bounds();
        let title = cell.titleRectForBounds(bounds);
        let text_width = button.attributedTitle().size().width;
        let mut origin = title.origin;
        origin.x += (title.size.width - text_width) / 2.0;

        self.item.setLength(button.frame().size.width);
        button.setTitle(&s(""));
        let view = TickingText::new(button.mtm());
        view.setFrame(bounds);
        view.setAutoresizingMask(
            NSAutoresizingMaskOptions::ViewWidthSizable | NSAutoresizingMaskOptions::ViewHeightSizable,
        );
        button.addSubview(&view);
        view.set(text, origin, &font);
        self.ticking.replace(Some(view));
        // Taken with the emptied title, as every tick will take it.
        self.placed.set(Self::placement(button));
        #[cfg(feature = "dev-tools")]
        self.started.set(self.started.get() + 1);
    }

    fn stop_ticking(&self, button: &NSStatusBarButton) {
        self.placed.set(None);
        if let Some(view) = self.ticking.take() {
            view.removeFromSuperview();
            self.item.setLength(NSVariableStatusItemLength);
            button.setAccessibilityTitle(None);
        }
    }

    #[cfg(feature = "dev-tools")]
    pub fn shown(&self) -> String {
        self.shown.borrow().clone().flatten().unwrap_or_default()
    }

    /// How often the ticking text now in use has drawn all its images.
    #[cfg(feature = "dev-tools")]
    pub fn times_painted(&self) -> u32 {
        self.ticking.borrow().as_ref().map_or(0, |t| t.times_painted())
    }

    /// How often the ticking text has been measured and built since launch.
    #[cfg(feature = "dev-tools")]
    pub fn times_started(&self) -> u32 {
        self.started.get()
    }

    #[cfg(feature = "dev-tools")]
    pub fn is_ticking(&self) -> bool {
        self.ticking.borrow().is_some()
    }

    /// Opens a menu under the item. The menu is attached only while it is
    /// open, so ordinary clicks keep opening the popover.
    pub fn show_menu(&self, menu: &NSMenu, mtm: MainThreadMarker) {
        self.item.setMenu(Some(menu));
        if let Some(button) = self.button(mtm) {
            // SAFETY: a nil sender is allowed.
            unsafe { button.performClick(None) };
        }
        self.item.setMenu(None);
    }
}
