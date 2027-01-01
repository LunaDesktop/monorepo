//! Luna Text — shaping, bidi and line wrapping for libLuna.
//!
//! This is our own text layer: **not** a fork of `cosmic-text` and **not** our own
//! HarfBuzz (that would take years of work), but a thin, controlled stack:
//!
//! - [`FontFace`] — in-memory font face (harfrust reads bytes without `fontdb`),
//! - [`shape`](FontFace::shape) — shaping with harfrust (ligatures, kerning, Arabic
//!   forms), in font units converted to pixels,
//! - [`layout`] — itemization (bidi + script), wrapping (`unicode-linebreak`)
//!   and visual order (UBA L2) line by line.
//!
//! Rasterization does **not** belong to this crate: libLuna renders glyphs with its own
//! FreeType with hinting, by `glyph_id` (not by character).
//!
//! Luna Text is our own, thin text layer: font faces, harfrust shaping, bidi
//! itemisation, line wrapping and visual ordering. Rasterisation stays in
//! libLuna's FreeType backend.

pub mod font;
pub mod layout;

pub use font::{FontBytes, FontFace, Glyph, VerticalMetrics};
pub use layout::{layout, shape_line, shape_line_primary_only, shape_line_refs, Line, Paragraph};

/// Measured text size in logical pixels.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct TextSize {
    pub width: f64,
    pub height: f64,
}

impl TextSize {
    pub const fn new(width: f64, height: f64) -> Self {
        Self { width, height }
    }
}

/// Layout/metrics contract consumed by widgets and the scene graph.
///
/// Implementations provide shaping-based measurements; rasterization and
/// backend details stay outside this contract.
pub trait TextLayout {
    fn measure(&self, text: &str, size: f64, weight: u16) -> TextSize;
    fn measure_style(&self, text: &str, size: f64, weight: u16, italic: bool) -> TextSize;
}

/// Conversion from font units to pixels.
fn scale(units: i32, units_per_em: i32, px: f32) -> f32 {
    if units_per_em <= 0 {
        return 0.0;
    }
    units as f32 * px / units_per_em as f32
}

#[cfg(test)]
mod tests {
    use super::*;

    struct FixedLayout;

    impl TextLayout for FixedLayout {
        fn measure(&self, text: &str, size: f64, weight: u16) -> TextSize {
            self.measure_style(text, size, weight, false)
        }

        fn measure_style(&self, text: &str, _size: f64, weight: u16, italic: bool) -> TextSize {
            let factor = if weight >= 600 { 1.2 } else { 1.0 };
            let skew = if italic { 1.1 } else { 1.0 };
            TextSize::new(text.chars().count() as f64 * factor * skew, 14.0)
        }
    }

    #[test]
    fn text_size_and_trait_measurements() {
        let layout = FixedLayout;
        let normal = layout.measure("Ala", 14.0, 400);
        assert_eq!(normal, TextSize::new(3.0, 14.0));
        let bold = layout.measure_style("Ala", 14.0, 700, true);
        assert!(bold.width > normal.width);
        assert_eq!(bold.height, 14.0);
    }
}
