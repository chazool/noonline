//! Shared set-up for the app's small windows.

use std::rc::Rc;

use objc2::rc::Retained;
use objc2::runtime::{NSObject, NSObjectProtocol, ProtocolObject};
use objc2::{DefinedClass, MainThreadMarker, MainThreadOnly, define_class, msg_send};
use objc2_app_kit::{
    NSBackingStoreType, NSPopover, NSPopoverDelegate, NSStackView, NSView, NSWindow, NSWindowDelegate,
    NSWindowStyleMask,
};
use objc2_foundation::NSNotification;

use super::widgets::{fill, rect, s};
use crate::app::App;
use crate::platform;
use crate::platform::dialogs::set_appearance;

pub fn new(title: &str, content: &NSStackView, mtm: MainThreadMarker) -> Retained<NSWindow> {
    let window = empty(title, mtm);
    let root = NSView::new(mtm);
    fill(&root, content, 20.0);
    window.setContentView(Some(&root));
    window
}

pub fn empty(title: &str, mtm: MainThreadMarker) -> Retained<NSWindow> {
    // SAFETY: a standard titled window; `setReleasedWhenClosed` below keeps
    // ownership with `Retained`.
    let window = unsafe {
        NSWindow::initWithContentRect_styleMask_backing_defer(
            NSWindow::alloc(mtm),
            rect(0.0, 0.0, 420.0, 200.0),
            NSWindowStyleMask::Titled | NSWindowStyleMask::Closable,
            NSBackingStoreType::Buffered,
            true,
        )
    };
    // SAFETY: turning this off prevents AppKit from releasing a window that
    // Rust still owns.
    unsafe { window.setReleasedWhenClosed(false) };
    window.setTitle(&s(title));
    window
}

pub fn present(window: &NSWindow, app: &Rc<App>) {
    set_appearance(window, app.appearance().as_deref());
    if !window.isVisible() {
        window.center();
    }
    app.need_main_menu();
    platform::activate(app.mtm);
    window.makeKeyAndOrderFront(None);
}

define_class!(
    // SAFETY: NSObject has no subclassing requirements and `Drop` is not
    // implemented.
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "NoonlineCloseObserver"]
    #[ivars = Box<dyn Fn()>]
    pub struct CloseObserver;

    // SAFETY: NSObjectProtocol has no requirements.
    unsafe impl NSObjectProtocol for CloseObserver {}

    // SAFETY: the signature matches the protocol.
    unsafe impl NSWindowDelegate for CloseObserver {
        #[unsafe(method(windowWillClose:))]
        fn window_will_close(&self, _: &NSNotification) {
            (self.ivars())();
        }
    }

    // SAFETY: the signature matches the protocol.
    unsafe impl NSPopoverDelegate for CloseObserver {
        #[unsafe(method(popoverDidClose:))]
        fn popover_did_close(&self, _: &NSNotification) {
            (self.ivars())();
        }
    }
);

/// Calls back when the window closes. The caller keeps the observer, because
/// windows do not retain their delegate.
pub fn on_close(window: &NSWindow, action: impl Fn() + 'static) -> Retained<CloseObserver> {
    let this = CloseObserver::new(window.mtm(), action);
    window.setDelegate(Some(ProtocolObject::from_ref(&*this)));
    this
}

/// Like [`on_close`], for a popover.
pub fn on_popover_close(popover: &NSPopover, action: impl Fn() + 'static) -> Retained<CloseObserver> {
    let this = CloseObserver::new(popover.mtm(), action);
    popover.setDelegate(Some(ProtocolObject::from_ref(&*this)));
    this
}

impl CloseObserver {
    fn new(mtm: MainThreadMarker, action: impl Fn() + 'static) -> Retained<Self> {
        let this = Self::alloc(mtm).set_ivars(Box::new(action));
        // SAFETY: NSObject's `init` takes no arguments.
        unsafe { msg_send![super(this), init] }
    }
}
