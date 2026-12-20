//! **Shaped** text: shaping, bidi and wrapping via `luna-text`,
//! rasterization with our FreeType (by `glyph_id`, with hinting).
//!
//! [`crate::text::TextEngine`] draws character by character — enough for the interface,
//! but not for complex scripts: Arabic (letter joining), Devanagari
//! (character reordering), Thai (vowels before consonants) or CJK
//! (font fallback).
//!
//! This module does not change the `TextEngine` contract. It renders **the whole paragraph to
//! an image** (premultiplied RGBA), which the scene draws like any other texture —
//! thanks to this it works identically on CPU and GPU backends, without new commands
//! in the scene graph.
//!
//! Used where text is artistic and static (e.g. the lunar
//! easter egg thank-you scene in many scripts).

use std::cell::RefCell;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::Arc;

use libluna_core::style::weight;
use libluna_core::Color;
use luna_text::{layout, FontFace, Glyph};

use crate::glyph::{FtFace, GlyphRaster};
use crate::scene::ImageData;
use crate::text::{fc_match, REGULAR_CANDIDATES};

/// Additional families selected by fontconfig as fallback for complex scripts.
///
/// Each is only a candidate — `luna-text` picks the first one that covers
/// the whole run (no `.notdef`).
const FALLBACK_FAMILIES: &[&str] = &[
    "Noto Sans",
    "Noto Sans Arabic",
    "Noto Sans Hebrew",
    "Noto Sans Thai",
    "Noto Sans Devanagari",
    "Noto Sans CJK SC",
    "Noto Sans Symbols2",
    "Noto Sans",
    "DejaVu Sans",
    "Noto Color Emoji",
];

/// Text shaping engine: font chains per weight + FreeType faces.
pub struct ShapedText {
    /// Fallback chains, built lazily for each weight.
    chains: RefCell<HashMap<u16, Rc<Vec<FontFace>>>>,
    /// Open FreeType faces (key: file path).
    faces: RefCell<HashMap<PathBuf, FtFace>>,
}

impl Default for ShapedText {
    fn default() -> Self {
        Self::new()
    }
}

impl ShapedText {
    pub fn new() -> Self {
        Self {
            chains: RefCell::new(HashMap::new()),
            faces: RefCell::new(HashMap::new()),
        }
    }

    /// Font chain for a given weight (built once, then from cache).
    fn chain_for(&self, font_weight: u16) -> Rc<Vec<FontFace>> {
        let mut chains = self.chains.borrow_mut();
        if let Some(chain) = chains.get(&font_weight) {
            return Rc::clone(chain);
        }
        let chain = Rc::new(build_chain(font_weight));
        chains.insert(font_weight, Rc::clone(&chain));
        chain
    }

    /// Composes a paragraph centered in `max_width` and returns it as an RGBA image
    /// (premultiplied, ready for [`crate::Scene::image`]).
    ///
    /// Handles wrapping (including CJK, where there are no spaces), RTL scripts and
    /// per-character font selection. `None` = empty text or no fonts.
    pub fn render_centered(
        &mut self,
        text: &str,
        px: f32,
        font_weight: u16,
        color: Color,
        max_width: f32,
    ) -> Option<Arc<ImageData>> {
        if text.trim().is_empty() {
            return None;
        }
        let chain = self.chain_for(font_weight);
        if chain.is_empty() {
            return None;
        }
        let px = px.clamp(6.0, 120.0);
        let width = max_width.clamp(px * 2.0, 4096.0);
        let paragraph = layout(text, &chain, px, width);
        if paragraph.lines.is_empty() {
            return None;
        }

        let line_height = (px * 1.4).ceil();
        let height = line_height * paragraph.lines.len() as f32;

        // Margines na wystające fragmenty glifów (ujemne bearingi, kursywa).
        const PAD: i32 = 4;
        let w = width.ceil() as u32 + (PAD * 2) as u32;
        let h = height.ceil() as u32 + (PAD * 2) as u32;
        let mut rgba = vec![0u8; (w as usize) * (h as usize) * 4];
        let [r, g, b, a] = color.to_rgba8();

        for (index, line) in paragraph.lines.iter().enumerate() {
            let baseline = (index as f32 + 1.0) * line_height - (line_height - px) * 0.5;
            let mut pen_x = (width - line.width) / 2.0;
            for glyph in &line.glyphs {
                if let Some(raster) = self.raster(&chain, glyph, px) {
                    let gx = (pen_x + glyph.dx + raster.xmin as f32).round() as i32;
                    let gy = (baseline - glyph.dy - (raster.height as f32 + raster.ymin as f32))
                        .round() as i32;
                    if let Some(color_rgba) = &raster.rgba {
                        composite_rgba(
                            &mut rgba,
                            w as i32,
                            h as i32,
                            gx + PAD,
                            gy + PAD,
                            &raster,
                            color_rgba,
                            [r, g, b, a],
                        );
                    } else {
                        composite_mask(
                            &mut rgba,
                            w as i32,
                            h as i32,
                            gx + PAD,
                            gy + PAD,
                            &raster,
                            [r, g, b, a],
                        );
                    }
                }
                pen_x += glyph.advance;
            }
        }

        Some(Arc::new(ImageData::new(w, h, rgba).with_sparse(true)))
    }

    /// Rasterizes a glyph in the font selected by shaping (index = `glyph.face`).
    fn raster(&self, chain: &[FontFace], glyph: &Glyph, px: f32) -> Option<GlyphRaster> {
        let path = chain.get(glyph.face)?.path()?.to_path_buf();
        let mut faces = self.faces.borrow_mut();
        if !faces.contains_key(&path) {
            faces.insert(path.clone(), FtFace::open(&path)?);
        }
        faces.get_mut(&path)?.glyph_raster_by_id(glyph.id, px)
    }
}

/// Builds the chain: `sans-serif` at the given weight, then fallbacks for complex scripts.
fn build_chain(font_weight: u16) -> Vec<FontFace> {
    let mut out: Vec<FontFace> = Vec::new();

    // Fontconfig używa nazw grubości; mapujemy grubość libLuny (CSS-like).
    let weight_name = if font_weight >= weight::BOLD {
        "bold"
    } else if font_weight >= 600 {
        "demibold"
    } else if font_weight >= weight::MEDIUM {
        "medium"
    } else {
        "regular"
    };
    let family = format!("sans-serif:weight={weight_name}");
    if let Some(path) = fc_match(&family) {
        push_face(&mut out, path);
    }
    for family in FALLBACK_FAMILIES {
        if let Some(path) = fc_match(family) {
            push_face(&mut out, path);
        }
    }
    if out.is_empty() {
        for candidate in REGULAR_CANDIDATES {
            let path = Path::new(candidate);
            if path.exists() {
                push_face(&mut out, path.to_path_buf());
                break;
            }
        }
    }
    out
}

/// Adds a typeface if it is not already present (the same files come back from `fc-match`).
fn push_face(out: &mut Vec<FontFace>, path: PathBuf) {
    if out.iter().any(|face| face.path() == Some(path.as_path())) {
        return;
    }
    if let Some(face) = FontFace::from_file(&path) {
        out.push(face);
    }
}

/// File path selected by `fc-match` for the fontconfig pattern.

/// Applies a glyph coverage mask to a premultiplied buffer.
fn composite_mask(
    dst: &mut [u8],
    w: i32,
    h: i32,
    gx: i32,
    gy: i32,
    raster: &GlyphRaster,
    color: [u8; 4],
) {
    let gw = raster.width as i32;
    let gh = raster.height as i32;
    if gw <= 0 || gh <= 0 {
        return;
    }
    let base_a = color[3] as f32 / 255.0;
    for row in 0..gh {
        for col in 0..gw {
            let cov = raster.coverage[(row * gw + col) as usize] as f32 / 255.0;
            if cov <= 0.0 {
                continue;
            }
            let a = cov * base_a;
            blend(
                dst,
                w,
                h,
                gx + col,
                gy + row,
                color[0] as f32 / 255.0 * a,
                color[1] as f32 / 255.0 * a,
                color[2] as f32 / 255.0 * a,
                a,
            );
        }
    }
}

/// Applies a color glyph (premultiplied RGBA) to a premultiplied buffer.
fn composite_rgba(
    dst: &mut [u8],
    w: i32,
    h: i32,
    gx: i32,
    gy: i32,
    raster: &GlyphRaster,
    rgba: &[u8],
    color: [u8; 4],
) {
    let gw = raster.width as i32;
    let gh = raster.height as i32;
    if gw <= 0 || gh <= 0 {
        return;
    }
    let base_a = color[3] as f32 / 255.0;
    for row in 0..gh {
        for col in 0..gw {
            let src = ((row * gw + col) * 4) as usize;
            let a = rgba[src + 3] as f32 / 255.0 * base_a;
            if a <= 0.0 {
                continue;
            }
            blend(
                dst,
                w,
                h,
                gx + col,
                gy + row,
                rgba[src] as f32 / 255.0 * base_a,
                rgba[src + 1] as f32 / 255.0 * base_a,
                rgba[src + 2] as f32 / 255.0 * base_a,
                a,
            );
        }
    }
}

/// "Over" on premultiplied RGBA.
#[allow(clippy::too_many_arguments)]
fn blend(dst: &mut [u8], w: i32, h: i32, x: i32, y: i32, sr: f32, sg: f32, sb: f32, sa: f32) {
    if x < 0 || y < 0 || x >= w || y >= h || sa <= 0.0 {
        return;
    }
    let idx = ((y * w + x) * 4) as usize;
    let inv = 1.0 - sa;
    let r = sr + (dst[idx] as f32 / 255.0) * inv;
    let g = sg + (dst[idx + 1] as f32 / 255.0) * inv;
    let b = sb + (dst[idx + 2] as f32 / 255.0) * inv;
    let a = sa + (dst[idx + 3] as f32 / 255.0) * inv;
    dst[idx] = (r * 255.0).round().clamp(0.0, 255.0) as u8;
    dst[idx + 1] = (g * 255.0).round().clamp(0.0, 255.0) as u8;
    dst[idx + 2] = (b * 255.0).round().clamp(0.0, 255.0) as u8;
    dst[idx + 3] = (a * 255.0).round().clamp(0.0, 255.0) as u8;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shapes_latin_text() {
        let mut shaped = ShapedText::new();
        let image = shaped
            .render_centered("Dziękujemy!", 16.0, weight::NORMAL, Color::WHITE, 400.0)
            .expect("obraz tekstu");
        assert!(image.width > 10);
        assert!(image.height > 5);
        assert!(image.rgba.iter().any(|b| *b > 0), "coś się narysowało");
    }

    #[test]
    fn shapes_arabic_with_joining() {
        let mut shaped = ShapedText::new();
        let image = shaped
            .render_centered("شكرًا لكونك معنا", 18.0, weight::NORMAL, Color::WHITE, 400.0)
            .expect("obraz tekstu arabskiego");
        assert!(image.rgba.iter().any(|b| *b > 0));
    }

    #[test]
    fn wraps_into_several_lines() {
        let mut shaped = ShapedText::new();
        let text = "The quick brown fox jumps over the lazy dog";
        let narrow = shaped
            .render_centered(text, 16.0, weight::NORMAL, Color::WHITE, 120.0)
            .expect("zawinięty tekst");
        let mut wide = shaped;
        let single = wide
            .render_centered(text, 16.0, weight::NORMAL, Color::WHITE, 4000.0)
            .expect("jedna linia");
        assert!(
            narrow.height > single.height,
            "zwężenie powinno zwiększyć wysokość ({} vs {})",
            narrow.height,
            single.height
        );
    }

    #[test]
    fn colors_emoji() {
        let mut shaped = ShapedText::new();
        let Some(image) = shaped.render_centered("😀", 32.0, weight::NORMAL, Color::WHITE, 100.0)
        else {
            return;
        };
        assert!(
            image
                .rgba
                .chunks_exact(4)
                .any(|px| px[3] > 0 && (px[0] != px[1] || px[1] != px[2])),
            "ShapedText powinien złożyć kolorowe emoji"
        );
    }

    #[test]
    fn empty_text_is_none() {
        let mut shaped = ShapedText::new();
        assert!(shaped
            .render_centered("   ", 16.0, weight::NORMAL, Color::WHITE, 300.0)
            .is_none());
    }
}
