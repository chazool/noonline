//! Thin wrappers around macOS services. Most of the app's `unsafe` lives here.

pub mod action;
pub mod dialogs;
pub mod events;
pub mod logging;
pub mod login_item;
pub mod paths;
pub mod timer;

use noonline_core::config::TimeFormat;
use objc2::MainThreadMarker;
use objc2::rc::{Retained, autoreleasepool};
use objc2::runtime::AnyObject;
use objc2_app_kit::{NSApplication, NSPasteboard, NSPasteboardTypeString};
use objc2_foundation::{NSArgumentDomain, NSDictionary, NSNumber, NSString, NSTimeZone, NSUserDefaults};

/// Identifier of the system's current time zone.
pub fn home_zone() -> String {
    autoreleasepool(|_| {
        // Foundation caches the zone until it is told to look again.
        NSTimeZone::resetSystemTimeZone();
        NSTimeZone::systemTimeZone().name().to_string()
    })
}

/// The clipboard, or a private stand-in for developer builds so that tests do
/// not replace what the developer has copied.
pub fn pasteboard() -> Retained<NSPasteboard> {
    if cfg!(feature = "dev-tools") {
        NSPasteboard::pasteboardWithName(&NSString::from_str("app.noonline.test"))
    } else {
        NSPasteboard::generalPasteboard()
    }
}

pub fn copy(text: &str) {
    let pasteboard = pasteboard();
    pasteboard.clearContents();
    // SAFETY: reading an AppKit string constant.
    let kind = unsafe { NSPasteboardTypeString };
    if !pasteboard.setString_forType(&NSString::from_str(text), kind) {
        tracing::warn!("the clipboard did not accept text");
    }
}

/// Brings the app forward so that its window gets keyboard input. An app
/// without a Dock icon is not activated by opening a window.
pub fn activate(mtm: MainThreadMarker) {
    #[allow(deprecated)] // `activate()` needs macOS 14; the app supports 13.
    NSApplication::sharedApplication(mtm).activateIgnoringOtherApps(true);
}

/// Makes AppKit's time pickers use the hour style chosen in Noonline. The
/// "24-hour time" switch in System Settings otherwise wins over any locale.
/// The values live in memory for this process only and are never saved.
pub fn force_hour_format(format: TimeFormat) {
    let is_24_hour = format == TimeFormat::H24;
    let keys = [NSString::from_str("AppleICUForce24HourTime"), NSString::from_str("AppleICUForce12HourTime")];
    let values = [NSNumber::new_bool(is_24_hour), NSNumber::new_bool(!is_24_hour)];
    let values: [&AnyObject; 2] = [values[0].as_ref(), values[1].as_ref()];
    let domain = NSDictionary::from_slices(&[&*keys[0], &*keys[1]], &values);
    // SAFETY: both values are property-list types, as the method requires, and
    // the domain name is a Foundation constant.
    unsafe { NSUserDefaults::standardUserDefaults().setVolatileDomain_forName(&domain, NSArgumentDomain) };
}
