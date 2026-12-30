//! Everything the shell decides without asking Windows. All of it is unit-tested.
pub mod agents;
pub mod bubble;
pub mod calc;
pub mod charts;
pub mod codes;
pub mod config;
pub mod date;
pub mod dds;
pub mod edit;
pub mod feeds;
pub mod google;
pub mod google_tasks;
pub mod hours;
pub mod i18n;
pub mod ics;
pub mod jumps;
pub mod layout;
pub mod look;
pub mod looks;
pub mod mail;
pub mod markdown;
pub mod msi;
pub mod quickadd;
pub mod release;
pub mod removal;
pub mod search;
pub mod shutdown;
pub mod signs;
pub mod slides;
pub mod startup;
pub mod stash;
pub mod store;
pub mod table;
pub mod tasks;
pub mod toast;
pub mod tray_menu;
pub mod usage;
pub mod zip;

pub use smooth_shapes::{color, geom, rect, Rect};

/// The one place the product name lives.
pub const APP: &str = "Smooth";
