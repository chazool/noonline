//! Native interface. Views read from [`App`](crate::app::App) and call its
//! methods; they hold no state of their own beyond what is on screen.

pub mod add_clock;
pub mod clock_list;
pub mod edit_clock;
pub mod hours_editor;
pub mod list;
pub mod menus;
pub mod planner;
pub mod popover;
pub mod settings;
pub mod status_item;
pub mod ticking_text;
pub mod timeline;
pub mod widgets;
pub mod window;
