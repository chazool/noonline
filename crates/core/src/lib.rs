//! Everything Noonline knows about time, independent of AppKit.
//!
//! The app crate turns these values into views; nothing here touches the
//! screen, so all of it can be tested with fixed instants.

#![forbid(unsafe_code)]

pub mod clock;
pub mod config;
pub mod format;
pub mod places;
pub mod planner;
pub mod store;
pub mod ticker;
mod tzif;
pub mod zone;
