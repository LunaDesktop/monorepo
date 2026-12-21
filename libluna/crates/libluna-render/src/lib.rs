//! # libluna-render
//!
//! The libLuna drawing layer — the equivalent of Gsk in GTK.
//!
//! It consists of two independent pieces:
//!
//! - [`scene`] — **scene graph** ([`Scene`]): list of primitives (rectangles, rounded
//!   rectangles, borders, clip, text). The platform and widgets build the scene without
//!   touching pixels.
//! - [`SoftwareRenderer`] — **CPU** backend (tiny-skia + fontdue) that rasterizes
//!   the scene into an RGBA8888 buffer ready to be sent via `wl_shm`.
//! - [`svg`] — rasterization of SVG icons (`resvg`) to [`ImageData`] and export
//!   of the scene to SVG ([`scene_to_svg`]).
//!
//! Separating the scene from the backend allows adding a GPU backend later without changes
//! in widgets.

pub mod damage;
pub mod gbm;
mod glyph;
pub mod gpu;
pub mod imageops;
mod path_cache;
pub mod renderer;
pub mod scene;
pub mod shaped;
pub mod software;
pub mod svg;
pub mod text;
pub mod wallpaper;

pub use damage::{diff_bounds, diff_bounds_in, DamageRect};
pub use luna_text::{TextLayout, TextSize};
pub use renderer::Renderer;
pub mod glass;
pub use scene::{DmabufImage, DmabufPlane, DrawCommand, ImageData, Scene, TextRun};
pub use shaped::ShapedText;
pub use software::SoftwareRenderer;
pub use svg::{decode_svg, scene_to_svg};
pub use text::TextEngine;
