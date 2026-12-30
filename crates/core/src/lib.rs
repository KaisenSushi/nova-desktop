//! Everything the shell decides without asking Windows. All of it is unit-tested.
pub mod agents;
pub mod bubble;
pub mod calc;
pub mod codes;
pub mod config;
pub mod date;
pub mod edit;
pub mod feeds;
pub mod i18n;
pub mod ics;
pub mod ink;
pub mod layout;
pub mod learned;
pub mod looks;
pub mod pages;
pub mod quickadd;
pub mod release;
pub mod reopen;
pub mod removal;
pub mod search;
pub mod stash;
pub mod store;
pub mod tasks;
pub mod tile;
pub mod toast;
pub mod tray_menu;

pub use smooth_shapes::{color, geom, icons, rect, Rect};

/// The one place the product name lives.
pub const APP: &str = "Nova Desktop";
