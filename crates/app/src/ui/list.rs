//! A single-column table driven by a Rust trait, with keyboard, context menu
//! and drag-to-reorder support.

use std::cell::OnceCell;
use std::rc::{Rc, Weak};

use objc2::rc::Retained;
use objc2::runtime::{NSObjectProtocol, ProtocolObject};
use objc2::{DefinedClass, MainThreadMarker, MainThreadOnly, define_class, msg_send, sel};
use objc2_app_kit::*;
use objc2_foundation::{NSArray, NSIndexSet, NSInteger, NSPoint, NSSize, NSString, ns_string};

use super::widgets::s;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Key {
    Activate,
    Delete,
    Copy,
    MoveUp,
    MoveDown,
}

pub trait ListModel {
    fn count(&self) -> usize;
    fn view(&self, row: usize) -> Option<Retained<NSView>>;
    /// Enter or double-click, and other shortcuts. Returns whether it was used.
    fn key(&self, row: usize, key: Key) -> bool;
    fn menu(&self, _row: usize) -> Option<Retained<NSMenu>> {
        None
    }
    fn can_reorder(&self) -> bool {
        false
    }
    /// Moves a row so that it ends up before the row now at `before`.
    fn reorder(&self, _row: usize, _before: usize) {}
}

/// Private pasteboard type, so rows cannot be dropped into other apps.
fn row_type() -> &'static NSString {
    ns_string!("app.noonline.row")
}

define_class!(
    // SAFETY: NSTableView allows subclassing, the overridden methods defer to
    // `super` for anything not handled, and `Drop` is not implemented.
    #[unsafe(super(NSTableView))]
    #[thread_kind = MainThreadOnly]
    #[name = "NoonlineTable"]
    #[ivars = OnceCell<Weak<dyn ListModel>>]
    pub struct Table;

    impl Table {
        #[unsafe(method(keyDown:))]
        fn key_down(&self, event: &NSEvent) {
            let option = event.modifierFlags().contains(NSEventModifierFlags::Option);
            let characters = event.charactersIgnoringModifiers().map(|c| c.to_string());
            let key = match characters.as_deref() {
                Some("\r" | "\u{3}") => Some(Key::Activate),
                Some("\u{7f}" | "\u{F728}") => Some(Key::Delete),
                Some("\u{F700}") if option => Some(Key::MoveUp),
                Some("\u{F701}") if option => Some(Key::MoveDown),
                _ => None,
            };
            if !key.is_some_and(|k| self.send(k)) {
                // SAFETY: forwarding the event unchanged.
                let _: () = unsafe { msg_send![super(self), keyDown: event] };
            }
        }

        #[unsafe(method(copy:))]
        fn copy_row(&self, _sender: Option<&objc2::runtime::AnyObject>) {
            self.send(Key::Copy);
        }

        #[unsafe(method(activateRow:))]
        fn activate_row(&self, _sender: Option<&objc2::runtime::AnyObject>) {
            if self.clickedRow() >= 0 {
                self.send(Key::Activate);
            }
        }

        #[unsafe(method_id(menuForEvent:))]
        fn menu_for_event(&self, event: &NSEvent) -> Option<Retained<NSMenu>> {
            self.menu_at(event)
        }
    }

    // SAFETY: NSObjectProtocol has no requirements.
    unsafe impl NSObjectProtocol for Table {}

    // SAFETY: the signatures match the protocol.
    unsafe impl NSTableViewDataSource for Table {
        #[unsafe(method(numberOfRowsInTableView:))]
        fn number_of_rows(&self, _: &NSTableView) -> NSInteger {
            self.model().map_or(0, |m| m.count() as NSInteger)
        }

        #[unsafe(method_id(tableView:pasteboardWriterForRow:))]
        fn pasteboard_writer(
            &self,
            _: &NSTableView,
            row: NSInteger,
        ) -> Option<Retained<ProtocolObject<dyn NSPasteboardWriting>>> {
            self.drag_item(row)
        }

        #[unsafe(method(tableView:validateDrop:proposedRow:proposedDropOperation:))]
        fn validate_drop(
            &self,
            _: &NSTableView,
            info: &ProtocolObject<dyn NSDraggingInfo>,
            _: NSInteger,
            operation: NSTableViewDropOperation,
        ) -> NSDragOperation {
            if operation == NSTableViewDropOperation::Above && self.dragged_row(info).is_some() {
                NSDragOperation::Move
            } else {
                NSDragOperation::None
            }
        }

        #[unsafe(method(tableView:acceptDrop:row:dropOperation:))]
        fn accept_drop(
            &self,
            _: &NSTableView,
            info: &ProtocolObject<dyn NSDraggingInfo>,
            before: NSInteger,
            _: NSTableViewDropOperation,
        ) -> bool {
            self.drop_before(info, before)
        }
    }

    // SAFETY: NSControlTextEditingDelegate has no required methods.
    unsafe impl NSControlTextEditingDelegate for Table {}

    // SAFETY: the signatures match the protocol.
    unsafe impl NSTableViewDelegate for Table {
        #[unsafe(method_id(tableView:viewForTableColumn:row:))]
        fn view_for_row(
            &self,
            _: &NSTableView,
            _: Option<&NSTableColumn>,
            row: NSInteger,
        ) -> Option<Retained<NSView>> {
            self.view_at(row)
        }
    }
);

impl Table {
    pub fn new(description: &str, row_height: f64, mtm: MainThreadMarker) -> Retained<Self> {
        let this = Self::alloc(mtm).set_ivars(OnceCell::new());
        // SAFETY: `init` is inherited from NSView.
        let this: Retained<Self> = unsafe { msg_send![super(this), init] };
        let column = NSTableColumn::initWithIdentifier(NSTableColumn::alloc(mtm), &s("main"));
        this.addTableColumn(&column);
        this.setColumnAutoresizingStyle(NSTableViewColumnAutoresizingStyle::LastColumnOnlyAutoresizingStyle);
        this.setHeaderView(None);
        this.setStyle(NSTableViewStyle::Inset);
        this.setBackgroundColor(&NSColor::clearColor());
        this.setRowHeight(row_height);
        this.setIntercellSpacing(NSSize::new(0.0, 0.0));
        this.setAccessibilityLabel(Some(&s(description)));
        this.registerForDraggedTypes(&NSArray::from_slice(&[row_type()]));
        this.setDraggingSourceOperationMask_forLocal(NSDragOperation::Move, true);
        // SAFETY: the table is its own data source and delegate. Both
        // references are weak, so there is no cycle, and `activateRow:` is
        // defined above.
        unsafe {
            this.setDataSource(Some(ProtocolObject::from_ref(&*this)));
            this.setDelegate(Some(ProtocolObject::from_ref(&*this)));
            this.setTarget(Some(&this));
            this.setDoubleAction(Some(sel!(activateRow:)));
        }
        this
    }

    /// The model usually owns the table, so the table only refers back to it.
    pub fn connect(&self, model: Weak<dyn ListModel>) {
        let _ = self.ivars().set(model);
        self.reloadData();
    }

    fn model(&self) -> Option<Rc<dyn ListModel>> {
        self.ivars().get()?.upgrade()
    }

    pub fn selected(&self) -> Option<usize> {
        usize::try_from(self.selectedRow()).ok()
    }

    pub fn select(&self, row: usize) {
        self.selectRowIndexes_byExtendingSelection(&NSIndexSet::indexSetWithIndex(row), false);
        self.scrollRowToVisible(row as NSInteger);
    }

    pub fn send(&self, key: Key) -> bool {
        match (self.selected(), self.model()) {
            (Some(row), Some(model)) => model.key(row, key),
            _ => false,
        }
    }

    // `define_class!` bodies cannot return early, so the fallible work of the
    // methods above happens here.

    fn view_at(&self, row: NSInteger) -> Option<Retained<NSView>> {
        self.model()?.view(usize::try_from(row).ok()?)
    }

    fn menu_at(&self, event: &NSEvent) -> Option<Retained<NSMenu>> {
        let point = self.convertPoint_fromView(event.locationInWindow(), None);
        let row = usize::try_from(self.rowAtPoint(point)).ok()?;
        self.select(row);
        self.model()?.menu(row)
    }

    fn drag_item(&self, row: NSInteger) -> Option<Retained<ProtocolObject<dyn NSPasteboardWriting>>> {
        if !self.model()?.can_reorder() {
            return None;
        }
        let item = NSPasteboardItem::new();
        item.setString_forType(&s(&row.to_string()), row_type());
        Some(ProtocolObject::from_retained(item))
    }

    fn drop_before(&self, info: &ProtocolObject<dyn NSDraggingInfo>, before: NSInteger) -> bool {
        let (Some(row), Ok(before), Some(model)) =
            (self.dragged_row(info), usize::try_from(before), self.model())
        else {
            return false;
        };
        model.reorder(row, before);
        true
    }

    fn dragged_row(&self, info: &ProtocolObject<dyn NSDraggingInfo>) -> Option<usize> {
        // Only rows from this very table can be reordered in it.
        let source = info.draggingSource()?;
        if !std::ptr::addr_eq(Retained::as_ptr(&source), self) {
            return None;
        }
        info.draggingPasteboard().stringForType(row_type())?.to_string().parse().ok()
    }
}

/// Where to anchor a menu opened from the keyboard or a button.
pub fn pop_up(menu: &NSMenu, view: &NSView) {
    let below = NSPoint::new(0.0, view.bounds().size.height + 4.0);
    menu.popUpMenuPositioningItem_atLocation_inView(None, below, Some(view));
}
