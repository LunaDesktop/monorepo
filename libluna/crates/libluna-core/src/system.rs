//! System and Luna-environment helpers.
//!
//! These modules perform file, process or environment access and contain
//! environment policy. They are grouped here so they can later move to
//! `libluna-services` without touching primitive UI types.

pub mod accounts;
pub mod clock_state;
pub mod compositor;
pub mod config;
pub mod cursor;
pub mod desktop;
pub mod display;
pub mod egg;
pub mod equalizer;
pub mod fonts;
pub mod global_menu;
pub mod greeter;
pub mod holidays;
pub mod icons;
pub mod idle;
pub mod input;
pub mod lock;
pub mod printers;
pub mod region;
pub mod runtime;
pub mod shortcuts;
pub mod sound;
pub mod workspaces;
