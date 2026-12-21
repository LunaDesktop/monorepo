//! # libluna
//!
//! **Facade** for the whole toolkit — a single entry point for applications. Instead of adding four
//! dependencies and keeping track of re-export paths, you only need:
//!
//! ```toml
//! [dependencies]
//! libluna = { path = "../libluna/crates/libluna" }   # or { git = "…" }
//! ```
//!
//! and in code:
//!
//! ```
//! use libluna::prelude::*;
//! ```
//!
//! ## Layers (also available under full names)
//! - [`core`] — geometry, color, events, theme tokens, appearance settings.
//! - [`render`] — scene graph and drawing backend (CPU).
//! - [`platform`] — Wayland windows, input, event loop.
//! - [`widgets`] — reusable immediate-mode widgets.
//!
//! Translations are intentionally **not** part of the toolkit: an application owns
//! its translation stack (`libluna-i18n` engine or `luna-i18n` runtime) and passes
//! already-translated strings into widgets and the scene.
//!
//! ## Quick start
//! See [`prelude`] and the examples:
//! - `examples/minimal.rs` — window, scene and input (`cargo run -p libluna --example minimal`),
//! - `examples/widgets.rs` — themed [`widgets::Button`] with [`widgets::PaintCtx`]
//!   (`cargo run -p libluna --example widgets`).

pub use libluna_core as core;
pub use libluna_platform as platform;
pub use libluna_render as render;
pub use libluna_widgets as widgets;

/// Most commonly used types — just `use libluna::prelude::*;`.
pub mod prelude {
    pub use crate::core::event::{ButtonState, Event, KeyEvent, Modifiers, PointerButton};
    pub use crate::core::{
        Accent, Color, Insets, Point, Rect, Size, Theme, ThemePreference, ThemeSettings,
    };
    pub use crate::platform::{run, AppConfig, Frame};
    pub use crate::render::{Scene, SoftwareRenderer, TextEngine, TextLayout, TextRun};
    pub use crate::widgets::{
        edge_scrollbar_viewport, paint_overlay_scrollbar, scrollbar_hover_at, AppearancePreview,
        AppearanceTile, ColorSwatches, IconTile, IconTileStyle, NavEntry, NavList, PageHeader,
        PaintCtx, Toolbar, ToolbarAction, ToolbarLayout, ToolbarState, ViewSwitcher,
    };
}
