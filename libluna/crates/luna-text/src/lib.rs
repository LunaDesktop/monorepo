//! Luna Text — shaping, bidi i zawijanie linii dla libLuny.
//!
//! To nasza własna warstwa tekstowa: **nie** fork `cosmic-text` i **nie** własny
//! HarfBuzz (to lata pracy), tylko wąski, kontrolowany przez nas stos:
//!
//! - [`FontFace`] — krój w pamięci (harfrust czyta bajty bez `fontdb`),
//! - [`shape`](FontFace::shape) — shaping harfrustem (ligatury, kerning, arabskie
//!   formy), w jednostkach fontu przeliczonych na piksele,
//! - [`layout`] — itemizacja (bidi + skrypt), zawijanie (`unicode-linebreak`)
//!   i porządek wizualny (UBA L2) linia po linii.
//!
//! Rasteryzacja **nie** należy do tej paczki: libLuna renderuje glify własnym
//! FreeType'em z hintingiem, po `glyph_id` (a nie po znaku).
//!
//! Luna Text is our own, thin text layer: font faces, harfrust shaping, bidi
//! itemisation, line wrapping and visual ordering. Rasterisation stays in
//! libLuna's FreeType backend.

pub mod font;
pub mod layout;

pub use font::{FontFace, Glyph, VerticalMetrics};
pub use layout::{layout, shape_line, shape_line_refs, Line, Paragraph};

/// Konwersja jednostek fontu na piksele.
fn scale(units: i32, units_per_em: i32, px: f32) -> f32 {
    if units_per_em <= 0 {
        return 0.0;
    }
    units as f32 * px / units_per_em as f32
}
