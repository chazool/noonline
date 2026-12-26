//! Noonline: world clocks and a meeting planner in the macOS menu bar.

mod app;
#[cfg(feature = "dev-tools")]
mod devtools;
mod platform;
mod ui;

use objc2::MainThreadMarker;
use objc2::runtime::ProtocolObject;
use objc2_app_kit::{NSApplication, NSApplicationActivationPolicy};

fn main() {
    platform::logging::start();
    let mtm = MainThreadMarker::new().expect("main runs on the main thread");
    let application = NSApplication::sharedApplication(mtm);
    // No Dock icon, even when started outside the bundle.
    application.setActivationPolicy(NSApplicationActivationPolicy::Accessory);
    let delegate = app::Delegate::new(mtm);
    application.setDelegate(Some(ProtocolObject::from_ref(&*delegate)));
    application.run();
}
