//! Lets controls and menu items call Rust closures.

use std::ffi::c_void;

use objc2::ffi::{OBJC_ASSOCIATION_RETAIN_NONATOMIC, objc_setAssociatedObject};
use objc2::rc::Retained;
use objc2::runtime::{AnyObject, NSObject};
use objc2::{DefinedClass, DowncastTarget, MainThreadMarker, MainThreadOnly, define_class, msg_send, sel};
use objc2_app_kit::{NSControl, NSMenuItem};

type Action = dyn Fn(Option<&AnyObject>);

pub struct Ivars(Box<Action>);

define_class!(
    // SAFETY: NSObject has no subclassing requirements and `Drop` is not
    // implemented.
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "NoonlineActionTarget"]
    #[ivars = Ivars]
    struct ActionTarget;

    impl ActionTarget {
        // SAFETY: the signature matches a target-action method.
        #[unsafe(method(invoke:))]
        fn invoke(&self, sender: Option<&AnyObject>) {
            (self.ivars().0)(sender);
        }
    }
);

fn target(
    owner: &AnyObject,
    mtm: MainThreadMarker,
    action: impl Fn(Option<&AnyObject>) + 'static,
) -> Retained<ActionTarget> {
    static KEY: u8 = 0;
    let this = ActionTarget::alloc(mtm).set_ivars(Ivars(Box::new(action)));
    // SAFETY: NSObject's `init` takes no arguments.
    let this: Retained<ActionTarget> = unsafe { msg_send![super(this), init] };
    // Controls do not retain their target, so tie its lifetime to the owner.
    // SAFETY: both objects are alive, the key is a unique static address, and
    // the runtime retains the value until the owner is deallocated.
    unsafe {
        objc_setAssociatedObject(
            (owner as *const AnyObject).cast_mut(),
            (&raw const KEY).cast::<c_void>(),
            Retained::as_ptr(&this).cast::<AnyObject>().cast_mut(),
            OBJC_ASSOCIATION_RETAIN_NONATOMIC,
        );
    }
    this
}

/// Runs `action` when the control is used. Replaces any earlier action.
pub fn on_action(control: &NSControl, action: impl Fn() + 'static) {
    connect(control, move |_| action());
}

/// Like [`on_action`], passing the control along. Capturing it in the closure
/// instead would keep it alive forever.
pub fn on_use<T: DowncastTarget + AsRef<NSControl>>(control: &Retained<T>, action: impl Fn(&T) + 'static) {
    connect((**control).as_ref(), move |sender| {
        if let Some(control) = sender.and_then(|s| s.downcast_ref::<T>()) {
            // The action may rebuild the view that contains the control.
            let control = control.retain();
            action(&control);
        }
    });
}

fn connect(control: &NSControl, action: impl Fn(Option<&AnyObject>) + 'static) {
    let target = target(control.as_ref(), control.mtm(), action);
    // SAFETY: `invoke:` exists on the target and takes one object.
    unsafe {
        control.setTarget(Some(&target));
        control.setAction(Some(sel!(invoke:)));
    }
}

/// Runs `action` when the menu item is chosen.
pub fn on_choose(item: &NSMenuItem, action: impl Fn() + 'static) {
    let target = target(item.as_ref(), item.mtm(), move |_| action());
    // SAFETY: `invoke:` exists on the target and takes one object.
    unsafe {
        item.setTarget(Some(&target));
        item.setAction(Some(sel!(invoke:)));
    }
}
