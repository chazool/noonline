//! Search for a city, country or time zone and add it.

use std::cell::RefCell;
use std::rc::{Rc, Weak};

use chrono::Utc;
use noonline_core::format;
use noonline_core::places::{self, Place};
use objc2::rc::Retained;
use objc2::runtime::{NSObject, NSObjectProtocol, ProtocolObject, Sel};
use objc2::{DefinedClass, MainThreadMarker, MainThreadOnly, define_class, msg_send, sel};
use objc2_app_kit::*;
use objc2_foundation::NSNotification;

use super::list::{Key, ListModel, Table};
use super::widgets::*;
use super::window::{self, CloseObserver};
use crate::app::App;

const MAX_RESULTS: usize = 100;
const WIDTH: f64 = 420.0;

pub struct AddClock {
    app: Weak<App>,
    window: Retained<NSWindow>,
    _observer: Retained<CloseObserver>,
    pub field: Retained<NSSearchField>,
    table: Retained<Table>,
    none_found: Retained<NSTextField>,
    pub add: Retained<NSButton>,
    results: RefCell<Vec<&'static Place>>,
    _delegate: Retained<SearchDelegate>,
}

impl AddClock {
    pub fn new(app: &Rc<App>) -> Rc<AddClock> {
        let mtm = app.mtm;
        Rc::new_cyclic(|this: &Weak<AddClock>| {
            let on = |action: fn(&AddClock)| {
                let this = this.clone();
                move || {
                    if let Some(this) = this.upgrade() {
                        action(&this);
                    }
                }
            };
            let field = NSSearchField::new(mtm);
            field.setPlaceholderString(Some(&s("City, country or time zone")));
            field.setAccessibilityLabel(Some(&s("Search for a city, country or time zone")));
            fix_width(&field, WIDTH);
            let delegate = SearchDelegate::new(mtm, this.clone());
            // SAFETY: the delegate is kept in `_delegate` for as long as the
            // field exists.
            unsafe { field.setDelegate(Some(ProtocolObject::from_ref(&*delegate))) };

            let table = Table::new("Search results", 40.0, mtm);
            let model: Weak<dyn ListModel> = this.clone();
            table.connect(model);
            let list = scroll(&table, mtm);
            list.setBorderType(NSBorderType::LineBorder);
            fix_width(&list, WIDTH);
            fix_height(&list, 280.0);

            let none_found = secondary("No matching places", mtm);
            let cancel = button("Cancel", mtm, on(AddClock::close));
            cancel.setKeyEquivalent(&s("\u{1b}"));
            let add = button("Add Clock", mtm, on(AddClock::add_selected));
            add.setKeyEquivalent(&s("\r"));
            let buttons = row(&[&none_found, &spacer(mtm), &cancel, &add], mtm);
            fix_width(&buttons, WIDTH);

            let window = window::new("Add Clock", &column(&[&field, &list, &buttons], 12.0, mtm), mtm);
            let observer = {
                let app = app.clone();
                window::on_close(&window, move || app.window_closed())
            };
            AddClock {
                app: Rc::downgrade(app),
                window,
                _observer: observer,
                field,
                table,
                none_found,
                add,
                results: RefCell::default(),
                _delegate: delegate,
            }
        })
    }

    pub fn show(&self, app: &Rc<App>) {
        self.search();
        window::present(&self.window, app);
        self.window.makeFirstResponder(Some(&self.field));
    }

    pub fn close(&self) {
        self.window.close();
    }

    pub fn window(&self) -> &NSWindow {
        &self.window
    }

    pub fn search(&self) {
        let results = places::search(&self.field.stringValue().to_string(), MAX_RESULTS);
        let found = !results.is_empty();
        self.results.replace(results);
        self.table.reloadData();
        if found {
            self.table.select(0);
        }
        self.none_found.setHidden(found);
        self.add.setEnabled(found);
    }

    fn move_selection(&self, by: isize) {
        let count = self.results.borrow().len();
        if let Some(row) = self.table.selected().unwrap_or(0).checked_add_signed(by).filter(|r| *r < count) {
            self.table.select(row);
        }
    }

    fn add_selected(&self) {
        let place = self.table.selected().and_then(|r| self.results.borrow().get(r).copied());
        let (Some(app), Some(place)) = (self.app.upgrade(), place) else { return };
        let mut added = None;
        app.update(|c| added = c.add(place.clone(), false));
        if added.is_none() {
            app.dialogs(|d| {
                d.show_error("The clock could not be added", "You have reached the limit of 100 clocks.")
            });
            return;
        }
        self.close();
    }
}

impl ListModel for AddClock {
    fn count(&self) -> usize {
        self.results.borrow().len()
    }

    fn view(&self, row_index: usize) -> Option<Retained<NSView>> {
        let app = self.app.upgrade()?;
        let place = *self.results.borrow().get(row_index)?;
        let mtm = app.mtm;
        let zone = app.zones.get_or_utc(place.zone);
        let now = Utc::now();
        let country = place.country().unwrap_or("Time zone");
        let names = column(
            &[&label(&place.city, mtm), &secondary(&format!("{country} · {}", place.zone), mtm)],
            1.0,
            mtm,
        );
        let time = format::time(zone.to_local(now), app.config().settings.time_format, false);
        let offset = format::utc_offset(zone.offset_at(now).seconds);
        let right = column(&[&label(&time, mtm), &secondary(&offset, mtm)], 1.0, mtm);
        right.setAlignment(NSLayoutAttribute::Trailing);
        let flag = label(place.country_code.and_then(format::flag).as_deref().unwrap_or("🌐"), mtm);
        flag.setAccessibilityElement(false);
        fix_width(&flag, 22.0);
        Some(Retained::into_super(row(&[&flag, &names, &spacer(mtm), &right], mtm)))
    }

    fn key(&self, _: usize, key: Key) -> bool {
        if key == Key::Activate {
            self.add_selected();
        }
        key == Key::Activate
    }
}

define_class!(
    // SAFETY: NSObject has no subclassing requirements and `Drop` is not
    // implemented.
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "NoonlineSearchDelegate"]
    #[ivars = Weak<AddClock>]
    struct SearchDelegate;

    // SAFETY: NSObjectProtocol has no requirements.
    unsafe impl NSObjectProtocol for SearchDelegate {}

    // SAFETY: the signatures match the protocol.
    unsafe impl NSControlTextEditingDelegate for SearchDelegate {
        #[unsafe(method(controlTextDidChange:))]
        fn text_did_change(&self, _: &NSNotification) {
            if let Some(window) = self.ivars().upgrade() {
                window.search();
            }
        }

        /// Arrow keys move through the results while typing continues.
        #[unsafe(method(control:textView:doCommandBySelector:))]
        fn do_command(&self, _: &NSControl, _: &NSTextView, command: Sel) -> bool {
            let by = match command {
                c if c == sel!(moveDown:) => 1,
                c if c == sel!(moveUp:) => -1,
                _ => 0,
            };
            if let Some(window) = self.ivars().upgrade() {
                window.move_selection(by);
            }
            by != 0
        }
    }

    // SAFETY: neither protocol has required methods.
    unsafe impl NSTextFieldDelegate for SearchDelegate {}
    // SAFETY: as above.
    unsafe impl NSSearchFieldDelegate for SearchDelegate {}
);

impl SearchDelegate {
    fn new(mtm: MainThreadMarker, window: Weak<AddClock>) -> Retained<Self> {
        let this = Self::alloc(mtm).set_ivars(window);
        // SAFETY: NSObject's `init` takes no arguments.
        unsafe { msg_send![super(this), init] }
    }
}
