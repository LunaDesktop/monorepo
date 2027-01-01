//! Text layout and shaping engine.
//!
//! Shapes text with `luna-text` (harfrust), holds shaping caches and selects
//! font faces for measurement and drawing. Glyph rasterization (FreeType with
//! hinting, `fontdue` fallback) and CPU blending live in the backend-internal
//! `glyph` module, so measurement does not depend on rasterizer internals.

use std::collections::{HashMap, VecDeque};
use std::path::Path;
use std::sync::{Arc, Mutex, OnceLock};

use libluna_core::style::weight;
use libluna_core::{Color, Size};

use luna_text::{TextLayout, TextSize};

use crate::glyph::{blend_color_glyph, blend_glyph, GlyphRasterizer};
pub use crate::glyph::{ClipRect, GlyphRaster};

/// Primary font paths, in order of preference (Adwaita Sans → DejaVu).
pub(crate) const REGULAR_CANDIDATES: &[&str] = &[
    "/usr/share/fonts/Adwaita/AdwaitaSans-Regular.ttf",
    "/usr/share/fonts/adwaita/AdwaitaSans-Regular.ttf",
    "/usr/share/fonts/dejavu/DejaVuSans.ttf",
    "/usr/share/fonts/TTF/DejaVuSans.ttf",
];

/// Bold font paths.
const BOLD_CANDIDATES: &[&str] = &[
    "/usr/share/fonts/Adwaita/AdwaitaSans-Bold.ttf",
    "/usr/share/fonts/adwaita/AdwaitaSans-Bold.ttf",
    "/usr/share/fonts/dejavu/DejaVuSans-Bold.ttf",
    "/usr/share/fonts/TTF/DejaVuSans-Bold.ttf",
];

/// Italic font paths (italic/oblique).
const ITALIC_CANDIDATES: &[&str] = &[
    "/usr/share/fonts/Adwaita/AdwaitaSans-Italic.ttf",
    "/usr/share/fonts/adwaita/AdwaitaSans-Italic.ttf",
    "/usr/share/fonts/dejavu/DejaVuSans-Oblique.ttf",
    "/usr/share/fonts/TTF/DejaVuSans-Oblique.ttf",
    "/usr/share/fonts/dejavu/DejaVuSans-Italic.ttf",
    "/usr/share/fonts/TTF/DejaVuSans-Italic.ttf",
];

/// Bold and italic font paths.
const BOLD_ITALIC_CANDIDATES: &[&str] = &[
    "/usr/share/fonts/Adwaita/AdwaitaSans-BoldItalic.ttf",
    "/usr/share/fonts/adwaita/AdwaitaSans-BoldItalic.ttf",
    "/usr/share/fonts/dejavu/DejaVuSans-BoldOblique.ttf",
    "/usr/share/fonts/TTF/DejaVuSans-BoldOblique.ttf",
    "/usr/share/fonts/dejavu/DejaVuSans-BoldItalic.ttf",
    "/usr/share/fonts/TTF/DejaVuSans-BoldItalic.ttf",
];

/// **Monospace** font paths (terminal, code editors).
const MONO_CANDIDATES: &[&str] = &[
    "/usr/share/fonts/Adwaita/AdwaitaMono-Regular.ttf",
    "/usr/share/fonts/adwaita/AdwaitaMono-Regular.ttf",
    "/usr/share/fonts/dejavu/DejaVuSansMono.ttf",
    "/usr/share/fonts/TTF/DejaVuSansMono.ttf",
    "/usr/share/fonts/noto/NotoSansMono-Regular.ttf",
    "/usr/share/fonts/truetype/dejavu/DejaVuSansMono.ttf",
];

/// Bold monospace font paths.
const MONO_BOLD_CANDIDATES: &[&str] = &[
    "/usr/share/fonts/Adwaita/AdwaitaMono-Bold.ttf",
    "/usr/share/fonts/adwaita/AdwaitaMono-Bold.ttf",
    "/usr/share/fonts/dejavu/DejaVuSansMono-Bold.ttf",
    "/usr/share/fonts/TTF/DejaVuSansMono-Bold.ttf",
    "/usr/share/fonts/noto/NotoSansMono-Bold.ttf",
    "/usr/share/fonts/truetype/dejavu/DejaVuSansMono-Bold.ttf",
];

/// Italic monospace font paths.
const MONO_ITALIC_CANDIDATES: &[&str] = &[
    "/usr/share/fonts/Adwaita/AdwaitaMono-Italic.ttf",
    "/usr/share/fonts/adwaita/AdwaitaMono-Italic.ttf",
    "/usr/share/fonts/dejavu/DejaVuSansMono-Oblique.ttf",
    "/usr/share/fonts/TTF/DejaVuSansMono-Oblique.ttf",
    "/usr/share/fonts/dejavu/DejaVuSansMono-Italic.ttf",
    "/usr/share/fonts/TTF/DejaVuSansMono-Italic.ttf",
    "/usr/share/fonts/noto/NotoSansMono-Italic.ttf",
];

/// Bold and italic monospace font paths.
const MONO_BOLD_ITALIC_CANDIDATES: &[&str] = &[
    "/usr/share/fonts/Adwaita/AdwaitaMono-BoldItalic.ttf",
    "/usr/share/fonts/adwaita/AdwaitaMono-BoldItalic.ttf",
    "/usr/share/fonts/dejavu/DejaVuSansMono-BoldOblique.ttf",
    "/usr/share/fonts/TTF/DejaVuSansMono-BoldOblique.ttf",
    "/usr/share/fonts/dejavu/DejaVuSansMono-BoldItalic.ttf",
    "/usr/share/fonts/TTF/DejaVuSansMono-BoldItalic.ttf",
    "/usr/share/fonts/noto/NotoSansMono-BoldItalic.ttf",
];

/// A typeface in the engine: shaping (`luna-text`) + rasterization (`GlyphRasterizer`).
///
/// Both use the same font bytes, so glyph indices from harfrust correspond to
/// what FreeType draws (including ligatures and Arabic forms).
struct Face {
    shape: luna_text::FontFace,
    raster: GlyphRasterizer,
    /// Stable precomputed FNV-1a identity (avoids hashing `PathBuf` per glyph on GPU).
    identity: u64,
}

impl Face {
    fn open(path: &Path) -> Option<Self> {
        let shape = luna_text::FontFace::from_file(path)?;
        let bytes = shape.bytes().clone();
        let raster = GlyphRasterizer::open_shared(bytes)?;
        let mut identity = 0xcbf2_9ce4_8422_2325u64;
        let mut feed = |slice: &[u8]| {
            for &byte in slice {
                identity ^= u64::from(byte);
                identity = identity.wrapping_mul(0x100000001b3);
            }
        };
        if let Some(p) = shape.path() {
            feed(p.to_string_lossy().as_bytes());
        }
        feed(&shape.bytes().len().to_le_bytes());
        Some(Self {
            shape,
            raster,
            identity,
        })
    }

    /// Whether glyphs are rendered by FreeType (i.e. with hinting).
    fn hinted(&self) -> bool {
        self.raster.hinted()
    }

    /// `(advance, ascent, descent)` in pixels.
    fn metrics(&self, ch: char, px: f32) -> (f32, f32, f32) {
        self.raster.metrics(ch, px)
    }

    fn raster(&self, ch: char, px: f32) -> Option<GlyphRaster> {
        self.raster.raster(ch, px)
    }

    /// Rasterizes a glyph by index from shaping (`luna-text`).
    fn raster_indexed(&self, glyph: u32, px: f32) -> Option<GlyphRaster> {
        self.raster.raster_indexed(glyph, px)
    }

    /// Shared raster for drawing: FreeType hits return a cheap `Arc` clone
    /// instead of copying the glyph bitmap on every frame.
    fn raster_indexed_arc(&self, glyph: u32, px: f32) -> Option<Arc<GlyphRaster>> {
        self.raster.raster_indexed_arc(glyph, px)
    }

    /// Whether the typeface has a glyph for the character (for fallback selection).
    fn has_glyph(&self, ch: char) -> bool {
        self.raster.has_glyph(ch)
    }

    /// Kerning of a character pair in pixels (0 = no pair).
    fn kern(&self, left: char, right: char, px: f32) -> f32 {
        self.raster.kern(left, right, px)
    }
}

#[derive(Clone)]
struct ShapedEntry {
    glyphs: Arc<Vec<luna_text::Glyph>>,
    size: Size,
}

/// Bounded shaping result cache (key: px, text, weight).
///
/// `measure` and `draw` ask for the same strings every frame; shaping
/// with harfrust is the most expensive text part, so we keep ready glyphs
/// together with their precomputed `(width, height)` measurement.
struct ShapeCache {
    slots: [HashMap<u32, HashMap<String, ShapedEntry>>; 4],
    order: VecDeque<(usize, u32, String)>,
    cap: usize,
}

impl ShapeCache {
    fn new(cap: usize) -> Self {
        Self {
            slots: std::array::from_fn(|_| HashMap::new()),
            order: VecDeque::new(),
            cap,
        }
    }

    fn get(&self, slot: usize, px_bits: u32, text: &str) -> Option<ShapedEntry> {
        self.slots[slot]
            .get(&px_bits)
            .and_then(|map| map.get(text))
            .cloned()
    }

    fn insert(&mut self, slot: usize, px_bits: u32, text: &str, entry: ShapedEntry) {
        // Bardzo długie napisy (edytor) zostawiamy bez cache, żeby nie trzymać
        // całych akapitów w pamięci.
        //
        // Skip very long strings (editor paragraphs) to bound memory.
        if self.cap == 0 || text.len() > 4096 {
            return;
        }
        if self.slots[slot]
            .get(&px_bits)
            .is_some_and(|map| map.contains_key(text))
        {
            return;
        }
        self.slots[slot]
            .entry(px_bits)
            .or_default()
            .insert(text.to_owned(), entry);
        self.order.push_back((slot, px_bits, text.to_owned()));
        while self.order.len() > self.cap {
            if let Some((slot, px_bits, key)) = self.order.pop_front() {
                if let Some(map) = self.slots[slot].get_mut(&px_bits) {
                    map.remove(&key);
                    if map.is_empty() {
                        self.slots[slot].remove(&px_bits);
                    }
                }
            }
        }
    }

    #[cfg(test)]
    fn len(&self) -> usize {
        self.order.len()
    }
}

/// Text engine: holds fonts and can measure and draw text.
pub struct TextEngine {
    regular: Option<Face>,
    bold: Option<Face>,
    italic: Option<Face>,
    bold_italic: Option<Face>,
    /// Fallback chain (CJK, symbols) — built on the first missing glyph.
    fallbacks: OnceLock<Vec<Face>>,
    /// Face order for shaping: 0 = regular, 1 = bold, 2 = italic, 3 = bold italic.
    /// Indices refer to `regular` (0), `bold` (1), `italic` (2), `bold_italic` (3),
    /// and `fallbacks` start at 4.
    orders: [OnceLock<Vec<usize>>; 4],
    /// Shaping result cache (text + px + weight + italic).
    shaping: Mutex<ShapeCache>,
}

impl TextEngine {
    /// Creates an engine from system fonts (may work without them).
    ///
    /// Order: `font.conf` → `LUNA_FONT` → built-in candidates. A font chosen in
    /// Settings therefore takes precedence, and a missing file does not break
    /// application startup.
    ///
    /// Order: `font.conf` → `LUNA_FONT` → built-in candidates. A font chosen in
    /// Settings therefore wins, and a missing file never breaks startup.
    pub fn system() -> Self {
        let configured = libluna_core::fonts::FontSettings::effective();
        let custom_regular = configured.regular.as_deref().and_then(load_font_path);
        let has_custom = custom_regular.is_some();
        let regular = custom_regular
            .or_else(|| load_from_env("LUNA_FONT"))
            .or_else(|| load_first(REGULAR_CANDIDATES));
        // With a custom regular font, never mix in the system bold face: fall
        // back to the regular face (font_for does that when bold is None).
        //
        // Przy własnej czcionce regularnej nie mieszamy systemowego bolda —
        // zostawiamy None, a `font_for` użyje wtedy odmiany regularnej.
        let bold = if has_custom {
            configured.bold.as_deref().and_then(load_font_path)
        } else {
            load_from_env("LUNA_FONT_BOLD").or_else(|| load_first(BOLD_CANDIDATES))
        };
        let italic = if has_custom {
            configured.italic.as_deref().and_then(load_font_path)
        } else {
            load_from_env("LUNA_FONT_ITALIC")
                .or_else(|| load_first(ITALIC_CANDIDATES))
                .or_else(|| fc_match_face("sans-serif:italic"))
        };
        let bold_italic = if has_custom {
            configured.bold_italic.as_deref().and_then(load_font_path)
        } else {
            load_from_env("LUNA_FONT_BOLD_ITALIC")
                .or_else(|| load_first(BOLD_ITALIC_CANDIDATES))
                .or_else(|| fc_match_face("sans-serif:bold:italic"))
        };
        Self {
            regular,
            bold,
            italic,
            bold_italic,
            fallbacks: OnceLock::new(),
            orders: std::array::from_fn(|_| OnceLock::new()),
            shaping: Mutex::new(ShapeCache::new(2048)),
        }
    }

    /// Engine with a **monospace** font (terminal, code editor).
    ///
    /// `font.conf` (`mono`/`mono_bold`) takes precedence, then
    /// `LUNA_FONT_MONO` / `LUNA_FONT_MONO_BOLD`.
    pub fn mono() -> Self {
        let configured = libluna_core::fonts::FontSettings::effective();
        let custom_regular = configured.mono.as_deref().and_then(load_font_path);
        let has_custom = custom_regular.is_some();
        let regular = custom_regular
            .or_else(|| load_from_env("LUNA_FONT_MONO"))
            .or_else(|| load_first(MONO_CANDIDATES));
        let bold = if has_custom {
            configured.mono_bold.as_deref().and_then(load_font_path)
        } else {
            load_from_env("LUNA_FONT_MONO_BOLD").or_else(|| load_first(MONO_BOLD_CANDIDATES))
        };
        let italic = if has_custom {
            configured.mono_italic.as_deref().and_then(load_font_path)
        } else {
            load_from_env("LUNA_FONT_MONO_ITALIC")
                .or_else(|| load_first(MONO_ITALIC_CANDIDATES))
                .or_else(|| fc_match_face("monospace:italic"))
        };
        let bold_italic = if has_custom {
            configured
                .mono_bold_italic
                .as_deref()
                .and_then(load_font_path)
        } else {
            load_from_env("LUNA_FONT_MONO_BOLD_ITALIC")
                .or_else(|| load_first(MONO_BOLD_ITALIC_CANDIDATES))
                .or_else(|| fc_match_face("monospace:bold:italic"))
        };
        Self {
            regular,
            bold,
            italic,
            bold_italic,
            fallbacks: OnceLock::new(),
            orders: std::array::from_fn(|_| OnceLock::new()),
            shaping: Mutex::new(ShapeCache::new(2048)),
        }
    }

    /// Engine without fonts (approximate metrics, no drawing) — for measuring layout trees
    /// that contain no labels. Cheap to create.
    pub fn none() -> Self {
        Self {
            regular: None,
            bold: None,
            italic: None,
            bold_italic: None,
            fallbacks: OnceLock::new(),
            orders: std::array::from_fn(|_| OnceLock::new()),
            shaping: Mutex::new(ShapeCache::new(2048)),
        }
    }

    /// Whether any font was loaded.
    pub fn has_font(&self) -> bool {
        self.regular.is_some()
    }

    /// Whether glyphs are rasterized by FreeType (with hinting) rather than `fontdue`.
    ///
    /// Diagnostics and tests: missing `libfreetype` yields `false` here.
    pub fn hinted(&self) -> bool {
        self.regular.as_ref().is_some_and(Face::hinted)
    }

    /// Whether a separate italic variant was loaded.
    pub fn has_italic(&self) -> bool {
        self.italic.is_some()
    }

    /// Stable identity of the face actually used for a shaping face index.
    ///
    /// Glyph caches keyed by this value cannot collide when different fallback
    /// fonts share the same index across styles or after `font.conf` changes.
    pub(crate) fn face_identity(&self, face: usize, weight: u16, italic: bool) -> u64 {
        self.resolve_face(face, weight, italic)
            .map_or(0, |f| f.identity)
    }

    /// Whether the selected face carries colour glyphs (emoji/COLR).
    pub(crate) fn face_is_color(&self, face: usize, weight: u16, italic: bool) -> bool {
        self.resolve_face(face, weight, italic)
            .is_some_and(|f| f.shape.is_color())
    }

    /// Resolves a `Glyph::face` index without eagerly loading fallback fonts when `face == 0`.
    fn resolve_face(&self, glyph_face: usize, weight: u16, italic: bool) -> Option<&Face> {
        if glyph_face == 0 {
            if let Some(primary) = self.primary_index(weight, italic) {
                return self.face_at(primary);
            }
        }
        let order = self.order(weight, italic);
        let index = *order.get(glyph_face)?;
        self.face_at(index)
    }

    fn font_for_style(&self, weight: u16, italic: bool) -> Option<&Face> {
        let bold = weight >= weight::BOLD;
        match (bold, italic) {
            (true, true) => self
                .bold_italic
                .as_ref()
                .or(self.italic.as_ref())
                .or(self.bold.as_ref())
                .or(self.regular.as_ref()),
            (true, false) => self.bold.as_ref().or(self.regular.as_ref()),
            (false, true) => self.italic.as_ref().or(self.regular.as_ref()),
            (false, false) => self.regular.as_ref(),
        }
    }

    /// Fallbacks loaded lazily (first missing glyph in the primary font).
    fn fallbacks(&self) -> &[Face] {
        self.fallbacks.get_or_init(build_fallbacks)
    }

    /// Face by `luna-text` index: 0 = regular, 1 = bold, 2 = italic,
    /// 3 = bold italic, 4.. = fallbacks.
    fn face_at(&self, index: usize) -> Option<&Face> {
        match index {
            0 => self.regular.as_ref(),
            1 => self.bold.as_ref(),
            2 => self.italic.as_ref(),
            3 => self.bold_italic.as_ref(),
            index => self.fallbacks().get(index - 4),
        }
    }

    fn style_slot(weight: u16, italic: bool) -> usize {
        usize::from(weight >= weight::BOLD) + usize::from(italic) * 2
    }

    /// Primary face index for the given weight and slant.
    fn primary_index(&self, weight: u16, italic: bool) -> Option<usize> {
        let bold = weight >= weight::BOLD;
        match (bold, italic) {
            (false, false) => self.regular.as_ref().map(|_| 0),
            (true, false) => {
                if self.bold.is_some() {
                    Some(1)
                } else {
                    self.regular.as_ref().map(|_| 0)
                }
            }
            (false, true) => {
                if self.italic.is_some() {
                    Some(2)
                } else {
                    self.regular.as_ref().map(|_| 0)
                }
            }
            (true, true) => {
                if self.bold_italic.is_some() {
                    Some(3)
                } else if self.italic.is_some() {
                    Some(2)
                } else if self.bold.is_some() {
                    Some(1)
                } else {
                    self.regular.as_ref().map(|_| 0)
                }
            }
        }
    }

    /// Face order for shaping, built once for each combination of
    /// weight and slant. The same indices are returned in `Glyph::face`.
    ///
    /// Face order for shaping, cached once per style; the same indices are
    /// returned in `Glyph::face`.
    fn order(&self, weight: u16, italic: bool) -> &[usize] {
        let slot = Self::style_slot(weight, italic);
        self.orders[slot].get_or_init(|| {
            let mut order = Vec::new();
            if let Some(primary) = self.primary_index(weight, italic) {
                order.push(primary);
            }
            order.extend((0..self.fallbacks().len()).map(|index| index + 4));
            order
        })
    }

    /// Shapes text (bidi, ligatures, GPOS kerning) and returns glyphs in physical
    /// pixels. `Glyph::face` indicates the face to rasterize.
    ///
    /// The result is cached — `measure` and `draw` ask for the same strings
    /// every frame.
    ///
    /// Shapes text and returns physical-pixel glyphs; results are cached.
    pub fn shape(&self, text: &str, px: f32, weight: u16) -> Vec<luna_text::Glyph> {
        self.shape_style(text, px, weight, false)
    }

    /// Like [`TextEngine::shape`], with italic variant selection.
    pub fn shape_style(
        &self,
        text: &str,
        px: f32,
        weight: u16,
        italic: bool,
    ) -> Vec<luna_text::Glyph> {
        self.shape_shared(text, px, weight, italic)
            .map(|glyphs| (*glyphs).clone())
            .unwrap_or_default()
    }

    /// Shaping from cache (shared `Arc`, without copying glyphs) — used by the GPU atlas.
    pub(crate) fn shape_shared_style(
        &self,
        text: &str,
        px: f32,
        weight: u16,
        italic: bool,
    ) -> Option<Arc<Vec<luna_text::Glyph>>> {
        self.shape_entry(text, px, weight, italic)
            .map(|entry| entry.glyphs)
    }

    /// Shaping + precomputed logical size from cache (true lazy fallbacks: primary-only
    /// fast path avoids `fc-match` and loading emoji/CJK fonts until a glyph is missing).
    fn shape_entry(&self, text: &str, px: f32, weight: u16, italic: bool) -> Option<ShapedEntry> {
        if text.is_empty() || px <= 0.0 {
            return None;
        }
        let slot = Self::style_slot(weight, italic);
        let px_bits = px.to_bits();
        if let Ok(cache) = self.shaping.lock() {
            if let Some(hit) = cache.get(slot, px_bits, text) {
                return Some(hit);
            }
        }

        // Fast path: try primary face alone so normal UI labels never initialize
        // `self.fallbacks()` (saves ~10–48 MiB font RAM and 5× `fc-match` spawns).
        let primary_shaped = self
            .primary_index(weight, italic)
            .and_then(|idx| self.face_at(idx))
            .and_then(|primary| {
                let glyphs = luna_text::shape_line_primary_only(text, &primary.shape, px)?;
                let advance: f32 = glyphs.iter().map(|g| g.advance).sum();
                let metrics = primary.shape.vertical_metrics(px);
                let size = Size::new(
                    f64::from(advance),
                    f64::from(metrics.ascent + metrics.descent),
                );
                Some(ShapedEntry {
                    glyphs: Arc::new(glyphs),
                    size,
                })
            });

        let entry = match primary_shaped {
            Some(entry) => entry,
            None => {
                let order = self.order(weight, italic);
                if order.is_empty() {
                    return None;
                }
                let chain: Vec<&luna_text::FontFace> = order
                    .iter()
                    .filter_map(|index| self.face_at(*index))
                    .map(|face| &face.shape)
                    .collect();
                if chain.is_empty() {
                    return None;
                }
                let glyphs = luna_text::shape_line_refs(text, &chain, px);
                let mut advance = 0.0f32;
                let mut max_ascent = 0.0f32;
                let mut max_descent = 0.0f32;
                let mut used_mask = 0u64;
                for glyph in &glyphs {
                    advance += glyph.advance;
                    let bit = if glyph.face < 64 {
                        1u64 << glyph.face
                    } else {
                        0
                    };
                    if bit != 0 && (used_mask & bit) != 0 {
                        continue;
                    }
                    used_mask |= bit;
                    if let Some(face) = order
                        .get(glyph.face)
                        .and_then(|index| self.face_at(*index))
                    {
                        let metrics = face.shape.vertical_metrics(px);
                        max_ascent = max_ascent.max(metrics.ascent);
                        max_descent = max_descent.max(metrics.descent);
                    }
                }
                ShapedEntry {
                    glyphs: Arc::new(glyphs),
                    size: Size::new(f64::from(advance), f64::from(max_ascent + max_descent)),
                }
            }
        };

        if let Ok(mut cache) = self.shaping.lock() {
            cache.insert(slot, px_bits, text, entry.clone());
        }
        Some(entry)
    }

    fn shape_shared(
        &self,
        text: &str,
        px: f32,
        weight: u16,
        italic: bool,
    ) -> Option<Arc<Vec<luna_text::Glyph>>> {
        self.shape_entry(text, px, weight, italic)
            .map(|entry| entry.glyphs)
    }

    #[cfg(test)]
    fn shape_cache_len(&self) -> usize {
        self.shaping.lock().map(|cache| cache.len()).unwrap_or(0)
    }

    /// Rasterizes the glyph indicated by shaping (`face` + `glyph`).
    ///
    /// The bitmap is computed at a size rounded to 0.5 px (fewer variants
    /// in the atlas); pen advances come from shaping, so they remain
    /// exact.
    pub fn glyph_indexed(
        &self,
        face: usize,
        glyph: u32,
        px: f32,
        weight: u16,
    ) -> Option<GlyphRaster> {
        self.glyph_indexed_style(face, glyph, px, weight, false)
    }

    /// Like [`TextEngine::glyph_indexed`], with italic variant selection.
    pub fn glyph_indexed_style(
        &self,
        face: usize,
        glyph: u32,
        px: f32,
        weight: u16,
        italic: bool,
    ) -> Option<GlyphRaster> {
        let face = self.resolve_face(face, weight, italic)?;
        let exact = px.max(1.0);
        let quantized = ((exact * 2.0).round() / 2.0).max(1.0);
        face.raster_indexed(glyph, quantized)
    }

    /// The typeface that actually has the glyph: primary or the first fallback.
    fn face_for(&self, ch: char, weight: u16, italic: bool) -> Option<&Face> {
        let primary = self.font_for_style(weight, italic)?;
        if primary.has_glyph(ch) {
            return Some(primary);
        }
        self.fallbacks()
            .iter()
            .find(|face| face.has_glyph(ch))
            .or(Some(primary))
    }

    /// Kerning of a character pair in physical pixels (0 = no pair or different typefaces).
    ///
    /// The GPU atlas draws glyphs individually, so this is the only way for pairs like
    /// "AV" or "To" not to drift relative to `measure`.
    pub fn kern(&self, left: char, right: char, px: f32, weight: u16) -> f32 {
        self.kern_style(left, right, px, weight, false)
    }

    /// Like [`TextEngine::kern`], with italic variant selection.
    pub fn kern_style(&self, left: char, right: char, px: f32, weight: u16, italic: bool) -> f32 {
        let (Some(first), Some(second)) = (
            self.face_for(left, weight, italic),
            self.face_for(right, weight, italic),
        ) else {
            return 0.0;
        };
        if std::ptr::eq(first, second) {
            first.kern(left, right, px)
        } else {
            0.0
        }
    }

    /// Width and height of the text in logical pixels.
    ///
    /// Width comes from the same shaping as drawing (ligatures,
    /// GPOS kerning), so layout and image do not drift apart. We compute height
    /// from typeface metrics to preserve the previous paragraph behavior.
    ///
    /// Width comes from the same shaping path as drawing; height stays based on
    /// face metrics so paragraph layout behaves as before.
    pub fn measure(&self, text: &str, size: f64, weight: u16) -> Size {
        self.measure_style(text, size, weight, false)
    }

    /// Like [`TextEngine::measure`], with italic variant selection.
    pub fn measure_style(&self, text: &str, size: f64, weight: u16, italic: bool) -> Size {
        if self.font_for_style(weight, italic).is_none() {
            // Tryb bez fontu: przybliżenie, żeby układ miał sens.
            return Size::new(text.chars().count() as f64 * size * 0.5, size * 1.2);
        }
        let px = size as f32;
        self.shape_entry(text, px, weight, italic)
            .map(|entry| entry.size)
            .unwrap_or(Size::new(0.0, 0.0))
    }

    /// Rasterizes a single glyph for the GPU atlas.
    ///
    /// The bitmap is computed at a size rounded to 0.5 px (fewer variants
    /// in the atlas), but `advance` comes from the **exact** `px` — otherwise long
    /// strings would drift relative to `measure`.
    pub fn glyph(&self, ch: char, px: f32, weight: u16) -> Option<GlyphRaster> {
        self.glyph_style(ch, px, weight, false)
    }

    /// Like [`TextEngine::glyph`], with italic variant selection.
    pub fn glyph_style(&self, ch: char, px: f32, weight: u16, italic: bool) -> Option<GlyphRaster> {
        let face = self.face_for(ch, weight, italic)?;
        let exact = px.max(1.0);
        let quantized = ((exact * 2.0).round() / 2.0).max(1.0);
        let mut glyph = face.raster(ch, quantized)?;
        glyph.advance = face.metrics(ch, exact).0;
        Some(glyph)
    }

    /// Draws text into a **premultiplied** RGBA8888 buffer (tiny-skia format).
    ///
    /// `origin` in physical pixels, `size` scaled by `scale`.
    /// `clip` restricts drawing to a rectangle (physical pixels) — used
    /// when `Scene::push_clip` is active.
    #[allow(clippy::too_many_arguments)]
    pub fn draw(
        &self,
        buf: &mut [u8],
        buf_w: usize,
        buf_h: usize,
        origin_x: f64,
        origin_y: f64,
        text: &str,
        size: f64,
        weight: u16,
        color: Color,
        scale: f64,
        clip: Option<ClipRect>,
    ) {
        self.draw_style(
            buf, buf_w, buf_h, origin_x, origin_y, text, size, weight, false, color, scale, clip,
        );
    }

    /// Like [`TextEngine::draw`], with italic variant selection.
    #[allow(clippy::too_many_arguments)]
    pub fn draw_style(
        &self,
        buf: &mut [u8],
        buf_w: usize,
        buf_h: usize,
        origin_x: f64,
        origin_y: f64,
        text: &str,
        size: f64,
        weight: u16,
        italic: bool,
        color: Color,
        scale: f64,
        clip: Option<ClipRect>,
    ) {
        if self.font_for_style(weight, italic).is_none() {
            return;
        }

        // Rozmiar glifu musi być pełnym pikselem fizycznym — obcięcie `as f32`
        // przy 125% dawało np. 13 × 1.25 = 16,25 → 16 px i rozmyte krawędzie.
        let px = (size * scale).round() as f32;
        if px <= 0.0 {
            return;
        }
        let Some(glyphs) = self.shape_shared(text, px, weight, italic) else {
            return;
        };

        let (r, g, b) = (color.r * color.a, color.g * color.a, color.b * color.a);
        let alpha = color.a;

        let mut pen_x = origin_x;
        let baseline_y = origin_y;
        for glyph in glyphs.iter() {
            let Some(face) = self.resolve_face(glyph.face, weight, italic) else {
                continue;
            };
            let Some(raster) = face.raster_indexed_arc(glyph.id, px) else {
                continue;
            };
            if raster.width > 0 && raster.height > 0 {
                let gx = (pen_x + f64::from(glyph.dx) + f64::from(raster.xmin)).round() as i64;
                let gy = (baseline_y
                    - f64::from(glyph.dy)
                    - (raster.height as f64 + f64::from(raster.ymin)))
                .round() as i64;
                if let Some(rgba) = &raster.rgba {
                    blend_color_glyph(
                        buf,
                        buf_w,
                        buf_h,
                        gx,
                        gy,
                        raster.width,
                        raster.height,
                        rgba,
                        alpha,
                        clip,
                    );
                } else {
                    blend_glyph(
                        buf,
                        buf_w,
                        buf_h,
                        gx,
                        gy,
                        raster.width,
                        raster.height,
                        &raster.coverage,
                        r,
                        g,
                        b,
                        alpha,
                        clip,
                    );
                }
            }
            pen_x += f64::from(glyph.advance);
        }
    }
}

impl TextLayout for TextEngine {
    fn measure(&self, text: &str, size: f64, weight: u16) -> TextSize {
        let measured = TextEngine::measure(self, text, size, weight);
        TextSize::new(measured.width, measured.height)
    }

    fn measure_style(&self, text: &str, size: f64, weight: u16, italic: bool) -> TextSize {
        let measured = TextEngine::measure_style(self, text, size, weight, italic);
        TextSize::new(measured.width, measured.height)
    }
}

fn load_first(paths: &[&str]) -> Option<Face> {
    paths.iter().find_map(|p| load_font(p))
}

/// Builds the fallback chain: `LUNA_FALLBACK_FONTS` (paths separated by `:`) or `fc-match`.
fn build_fallbacks() -> Vec<Face> {
    let mut paths: Vec<std::path::PathBuf> = Vec::new();
    match std::env::var("LUNA_FALLBACK_FONTS") {
        Ok(list) => {
            paths.extend(
                list.split(':')
                    .filter(|path| !path.is_empty())
                    .map(std::path::PathBuf::from),
            );
        }
        Err(_) => {
            for family in [
                "Noto Sans CJK SC",
                "Noto Sans Symbols2",
                "Noto Sans",
                "DejaVu Sans",
                "Noto Color Emoji",
            ] {
                if let Some(path) = fc_match(family) {
                    paths.push(path);
                }
            }
        }
    }

    let mut seen: Vec<std::path::PathBuf> = Vec::new();
    let mut out = Vec::new();
    for path in paths {
        if seen.contains(&path) {
            continue;
        }
        seen.push(path.clone());
        if let Some(face) = Face::open(&path) {
            out.push(face);
        }
    }
    out
}

/// File path selected by `fc-match` for the fontconfig pattern.
pub(crate) fn fc_match(pattern: &str) -> Option<std::path::PathBuf> {
    let output = std::process::Command::new("fc-match")
        .args(["-f", "%{file}", pattern])
        .output()
        .ok()?;
    if !output.status.success() {
        return None;
    }
    let path = String::from_utf8(output.stdout).ok()?;
    let path = path.trim();
    (!path.is_empty()).then(|| std::path::PathBuf::from(path))
}

/// `fc-match` result already opened as a font face.
fn fc_match_face(pattern: &str) -> Option<Face> {
    fc_match(pattern).and_then(|path| Face::open(&path))
}

fn load_from_env(var: &str) -> Option<Face> {
    std::env::var(var).ok().and_then(|p| load_font(&p))
}

fn load_font(path: &str) -> Option<Face> {
    load_font_path(Path::new(path))
}

fn load_font_path(path: &Path) -> Option<Face> {
    Face::open(path)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn text_layout_trait_matches_inherent_measure() {
        let engine = TextEngine::none();
        let inherent = engine.measure("Hello", 14.0, weight::NORMAL);
        let via_trait = TextLayout::measure(&engine, "Hello", 14.0, weight::NORMAL);
        assert_eq!(via_trait, TextSize::new(inherent.width, inherent.height));
        let inherent = engine.measure_style("Hello", 14.0, weight::BOLD, true);
        let via_trait = TextLayout::measure_style(&engine, "Hello", 14.0, weight::BOLD, true);
        assert_eq!(via_trait, TextSize::new(inherent.width, inherent.height));
    }

    #[test]
    fn measure_without_font_is_positive() {
        let engine = TextEngine {
            regular: None,
            bold: None,
            italic: None,
            bold_italic: None,
            fallbacks: OnceLock::new(),
            orders: std::array::from_fn(|_| OnceLock::new()),
            shaping: Mutex::new(ShapeCache::new(256)),
        };
        let s = engine.measure("Hello", 14.0, weight::NORMAL);
        assert!(s.width > 0.0);
        assert!(s.height > 0.0);
    }

    #[test]
    fn shape_results_are_cached() {
        let engine = TextEngine::system();
        if !engine.has_font() {
            return;
        }
        let first = engine.shape("cache me", 14.0, weight::NORMAL);
        let cached = engine.shape_cache_len();
        assert_eq!(cached, 1, "pierwszy shaping powinien trafić do cache");
        let second = engine.shape("cache me", 14.0, weight::NORMAL);
        assert_eq!(first.len(), second.len());
        assert_eq!(engine.shape_cache_len(), 1, "drugi shaping to cache-hit");
        // Inny rozmiar to osobny wpis.
        let _ = engine.shape("cache me", 16.0, weight::NORMAL);
        assert_eq!(engine.shape_cache_len(), 2);
    }

    #[test]
    fn measure_height_uses_vertical_metrics() {
        let engine = TextEngine::system();
        if !engine.has_font() {
            return;
        }
        let size = 20.0;
        let height = engine.measure("Hello", size, weight::NORMAL).height;
        // Wysokość ma pochodzić z ascent+descent fontu, a nie z samej bitmapy
        // „Hello” (ta byłaby ~0.7 em).
        assert!(height >= size * 0.9, "height={height}");
        assert!(height <= size * 1.6, "height={height}");
    }

    #[test]
    fn system_engine_loads_something_on_this_host() {
        // Nie jest to twardy wymóg — jeśli brak fontów, po prostu nie rysujemy.
        let engine = TextEngine::system();
        let s = engine.measure("AG", 14.0, weight::NORMAL);
        assert!(s.width > 0.0);
    }

    #[test]
    fn italic_uses_its_own_face_when_available() {
        let engine = TextEngine::system();
        if !engine.has_font() {
            return;
        }
        let upright = engine.shape("Luna", 18.0, weight::NORMAL);
        let slanted = engine.shape_style("Luna", 18.0, weight::NORMAL, true);
        assert!(!slanted.is_empty());
        let width = engine
            .measure_style("Luna", 18.0, weight::NORMAL, true)
            .width;
        assert!(width > 0.0);
        if engine.has_italic() && !upright.is_empty() && !slanted.is_empty() {
            // Pochylona twarz jest osobnym krojem (indeks 2), nie zwykłym (0).
            assert_eq!(engine.primary_index(weight::NORMAL, true), Some(2));
            assert_eq!(engine.order(weight::NORMAL, true).first(), Some(&2));
            let upright_raster = engine
                .glyph('L', 18.0, weight::NORMAL)
                .expect("glif upright");
            let raster = engine
                .glyph_style('L', 18.0, weight::NORMAL, true)
                .expect("glif italic");
            assert!(raster.advance > 0.0);
            assert!(
                raster.coverage != upright_raster.coverage
                    || raster.width != upright_raster.width
                    || raster.advance != upright_raster.advance,
                "italic should differ visually from upright"
            );
        }
    }

    #[test]
    fn shaping_matches_measure_width() {
        let engine = TextEngine::system();
        if !engine.has_font() {
            return;
        }
        let size = 20.0;
        let measured = engine.measure("AV", size, weight::NORMAL).width;
        let shaped: f32 = engine
            .shape("AV", size as f32, weight::NORMAL)
            .iter()
            .map(|glyph| glyph.advance)
            .sum();
        assert!(
            (measured - f64::from(shaped)).abs() < 0.01,
            "measure={measured} shaping={shaped}"
        );
        // GPOS/kern powinien raczej zwężać parę „AV” niż ją poszerzać.
        let separate = engine.measure("A", size, weight::NORMAL).width
            + engine.measure("V", size, weight::NORMAL).width;
        assert!(measured <= separate + 0.01, "AV={measured} A+V={separate}");
    }

    #[test]
    fn shaping_handles_ligatures_and_rtl() {
        let engine = TextEngine::system();
        if !engine.has_font() {
            return;
        }
        // „fi” może być ligaturą albo dwoma glifami — ważne, że pomiar jest
        // spójny z shapingiem i dodatni.
        let fi = engine.shape("fi", 16.0, weight::NORMAL);
        assert!(!fi.is_empty());
        assert!(fi.iter().all(|glyph| glyph.advance >= 0.0));
        let rtl = engine.shape("سلام", 16.0, weight::NORMAL);
        assert!(!rtl.is_empty());
        assert!(engine.measure("سلام", 16.0, weight::NORMAL).width > 0.0);
    }

    #[test]
    fn draw_paints_shaped_glyphs() {
        let engine = TextEngine::system();
        if !engine.has_font() {
            return;
        }
        // Glify z shaping mają własne `glyph_id` (formy arabskie, ligatury).
        // Gdyby rasteryzacja dalej mapowała znaki, ten test zostałby pusty.
        let (w, h) = (240usize, 48usize);
        let mut buf = vec![0u8; w * h * 4];
        engine.draw(
            &mut buf,
            w,
            h,
            2.0,
            28.0,
            "سلام fi",
            18.0,
            weight::NORMAL,
            Color::WHITE,
            1.0,
            None,
        );
        let painted = buf.chunks_exact(4).filter(|px| px[3] > 0).count();
        assert!(painted > 0, "shaping nie narysował żadnego piksela");
    }

    #[test]
    fn missing_glyph_does_not_break_measure_or_raster() {
        let engine = TextEngine::system();
        if !engine.has_font() {
            return;
        }
        // CJK: z fallbackiem glif jest sensowny, bez niego zostaje `.notdef`.
        // W obu przypadkach pomiar i raster nie mogą panikować.
        assert!(engine.measure("中", 16.0, weight::NORMAL).width >= 0.0);
        let glyph = engine.glyph('中', 16.0, weight::NORMAL).expect("glif CJK");
        assert!(glyph.advance >= 0.0);
    }

    #[test]
    fn color_emoji_rasterizes_and_draws() {
        let engine = TextEngine::system();
        if !engine.has_font() {
            return;
        }
        let glyphs = engine.shape("😀", 18.0, weight::NORMAL);
        let Some(glyph) = glyphs.iter().find(|glyph| glyph.id != 0 && glyph.face != 0) else {
            // Brak kolorowego fontu w systemie — test nie ma czego sprawdzać.
            return;
        };
        let raster = engine
            .glyph_indexed(glyph.face, glyph.id, 18.0, weight::NORMAL)
            .expect("glif emoji");
        let Some(rgba) = &raster.rgba else {
            return;
        };
        assert_eq!(rgba.len(), raster.width * raster.height * 4);
        assert!(
            raster.height <= 40,
            "emoji nie zostało przeskalowane ze strike’a: {} px",
            raster.height
        );
        assert!(
            rgba.chunks_exact(4)
                .any(|px| px[0] != px[1] || px[1] != px[2]),
            "emoji powinno mieć kolor, nie samą szarość"
        );

        let (w, h) = (64usize, 64usize);
        let mut buf = vec![0u8; w * h * 4];
        engine.draw(
            &mut buf,
            w,
            h,
            2.0,
            52.0,
            "😀",
            32.0,
            weight::NORMAL,
            Color::WHITE,
            1.0,
            None,
        );
        assert!(
            buf.chunks_exact(4)
                .any(|px| px[3] > 0 && (px[0] != px[1] || px[1] != px[2])),
            "draw powinien namalować kolorowe piksele"
        );
    }

    #[test]
    fn ascii_and_latin_text_keep_fallbacks_unloaded() {
        let engine = TextEngine::system();
        if !engine.has_font() {
            return;
        }
        let m = engine.measure("Ustawienia — Luna 12:34", 14.0, weight::NORMAL);
        assert!(m.width > 0.0 && m.height > 0.0);
        let mut buf = vec![0u8; 160 * 32 * 4];
        engine.draw(
            &mut buf,
            160,
            32,
            4.0,
            22.0,
            "Ustawienia — Luna 12:34",
            14.0,
            weight::NORMAL,
            Color::WHITE,
            1.0,
            None,
        );
        assert!(
            engine.fallbacks.get().is_none(),
            "zwykły tekst łaciński nie powinien ładować fallbacków fontów"
        );
    }
}
