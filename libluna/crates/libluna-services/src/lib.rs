//! # libluna-services
//!
//! System services and environment helpers shared by Luna applications.
//!
//! The crate is deliberately free of UI, rendering, platform and translation
//! dependencies. It may depend on `libluna-core` for pure data types and
//! parsers, but it never owns widgets, windows, scenes or language policy.
//!
//! Modules:
//! - [`accounts`] — local accounts and profile pictures;
//! - [`os`] — system name from `/etc/os-release`;
//! - [`printers`] — CUPS operations (`lpstat`, `lpadmin`, `lp`);
//! - [`trusted`] — trusted root programs and safe `PATH`.

pub mod accounts;
pub mod os;
pub mod printers;
pub mod trusted;
