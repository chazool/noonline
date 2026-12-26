//! System notifications that affect clocks.

use std::ptr::NonNull;
use std::rc::Rc;

use block2::RcBlock;
use noonline_core::ticker::Event;
use objc2::rc::Retained;
use objc2::runtime::{NSObjectProtocol, ProtocolObject};
use objc2_app_kit::{
    NSApplicationDidChangeScreenParametersNotification, NSWorkspace,
    NSWorkspaceAccessibilityDisplayOptionsDidChangeNotification, NSWorkspaceDidWakeNotification,
    NSWorkspaceScreensDidSleepNotification, NSWorkspaceScreensDidWakeNotification,
    NSWorkspaceWillSleepNotification,
};
use objc2_foundation::{
    NSNotification, NSNotificationCenter, NSNotificationName, NSOperationQueue,
    NSSystemClockDidChangeNotification, NSSystemTimeZoneDidChangeNotification,
};

type Token = Retained<ProtocolObject<dyn NSObjectProtocol>>;

/// Keeps the subscriptions; they last as long as the app.
pub struct Observers(#[allow(dead_code)] Vec<Token>);

pub fn observe(handler: impl Fn(Event) + 'static) -> Observers {
    let handler = Rc::new(handler);
    let system = NSNotificationCenter::defaultCenter();
    let workspace = NSWorkspace::sharedWorkspace().notificationCenter();
    // SAFETY: reading Foundation and AppKit string constants.
    let subscriptions = unsafe {
        [
            (&system, NSSystemClockDidChangeNotification, Event::ClockChanged),
            (&system, NSSystemTimeZoneDidChangeNotification, Event::ClockChanged),
            (&system, NSApplicationDidChangeScreenParametersNotification, Event::ClockChanged),
            (&workspace, NSWorkspaceAccessibilityDisplayOptionsDidChangeNotification, Event::ClockChanged),
            (&workspace, NSWorkspaceWillSleepNotification, Event::Sleep),
            (&workspace, NSWorkspaceScreensDidSleepNotification, Event::Sleep),
            (&workspace, NSWorkspaceDidWakeNotification, Event::Wake),
            (&workspace, NSWorkspaceScreensDidWakeNotification, Event::Wake),
        ]
    };
    Observers(
        subscriptions
            .into_iter()
            .map(|(center, name, event)| subscribe(center, name, event, handler.clone()))
            .collect(),
    )
}

fn subscribe(
    center: &NSNotificationCenter,
    name: &NSNotificationName,
    event: Event,
    handler: Rc<dyn Fn(Event)>,
) -> Token {
    let block = RcBlock::new(move |_: NonNull<NSNotification>| handler(event));
    // SAFETY: the block is not `Send`, but the main queue guarantees that it
    // only runs on the main thread, where it was created.
    unsafe {
        center.addObserverForName_object_queue_usingBlock(
            Some(name),
            None,
            Some(&NSOperationQueue::mainQueue()),
            &block,
        )
    }
}
