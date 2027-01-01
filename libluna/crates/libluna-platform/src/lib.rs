//! # libluna-platform
//!
//! libLuna's platform layer — the counterpart of GDK in GTK.
//!
//! Responsible for connecting to the Wayland compositor (Selene), creating windows via
//! `xdg-shell` with client-side decorations (CSD), `wl_shm` buffers, handling
//! input (`seat`, `xkbcommon`), and the event loop.
//!
//! The entry point is [`run`] with [`AppConfig`]: it opens a window and calls the
//! drawing closure on every refresh. When [`AppConfig::layer`] is set, instead of a
//! window, a **layer surface** (`wlr-layer-shell`) is created — that is how Luna's panel works.

pub(crate) mod global_menu;
pub mod window;

pub use window::{run, AppConfig, Frame, InputRegion, LayerConfig, WakeHandle};

/// Surface layers (`wlr-layer-shell`) — re-exported for consumer convenience.
pub use smithay_client_toolkit::shell::wlr_layer::{Anchor, Layer};
