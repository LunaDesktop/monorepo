//! Font face and shaping of a single text run.
//!
//! `harfrust` shapes in font units (`units_per_em`), so we convert the result
//! to pixels once, here — nothing higher up needs to know `upem`.

use std::ops::Deref;
use std::path::{Path, PathBuf};
use std::sync::{Arc, OnceLock};

use harfrust::{Direction, FontRef, ShaperData, UnicodeBuffer};
use read_fonts::TableProvider;

/// Shared, immutable font file bytes backed by read-only `MAP_SHARED` `mmap` on Unix
/// (so every Luna process shares the kernel page cache instead of holding a private copy)
/// or an `Arc<[u8]>` when loaded from memory.
#[derive(Clone)]
pub struct FontBytes(Arc<FontBytesInner>);

enum FontBytesInner {
    Owned(Arc<[u8]>),
    #[cfg(unix)]
    Mmap {
        ptr: *mut std::ffi::c_void,
        len: usize,
    },
}

// SAFETY: Both variants expose immutable, read-only byte slices for the lifetime of the `Arc`.
unsafe impl Send for FontBytesInner {}
unsafe impl Sync for FontBytesInner {}

impl Drop for FontBytesInner {
    fn drop(&mut self) {
        #[cfg(unix)]
        if let FontBytesInner::Mmap { ptr, len } = *self {
            if len > 0 && !ptr.is_null() {
                unsafe {
                    munmap(ptr, len);
                }
            }
        }
    }
}

#[cfg(unix)]
extern "C" {
    fn mmap(
        addr: *mut std::ffi::c_void,
        length: usize,
        prot: i32,
        flags: i32,
        fd: i32,
        offset: i64,
    ) -> *mut std::ffi::c_void;
    fn munmap(addr: *mut std::ffi::c_void, length: usize) -> i32;
}

impl FontBytes {
    /// Maps a font file read-only (`MAP_SHARED`) when possible, falling back to `std::fs::read`.
    pub fn from_file(path: &Path) -> Option<Self> {
        #[cfg(unix)]
        {
            use std::os::fd::AsRawFd;
            let file = std::fs::File::open(path).ok()?;
            let len = usize::try_from(file.metadata().ok()?.len()).ok()?;
            if len == 0 {
                return None;
            }
            const PROT_READ: i32 = 1;
            const MAP_SHARED: i32 = 1;
            let map_failed = !0usize as *mut std::ffi::c_void;
            // SAFETY: Read-only shared mapping of an existing regular file fd; unmapped on Drop.
            let ptr = unsafe {
                mmap(
                    std::ptr::null_mut(),
                    len,
                    PROT_READ,
                    MAP_SHARED,
                    file.as_raw_fd(),
                    0,
                )
            };
            if !ptr.is_null() && ptr != map_failed {
                return Some(Self(Arc::new(FontBytesInner::Mmap { ptr, len })));
            }
        }
        let bytes: Arc<[u8]> = std::fs::read(path).ok()?.into();
        (!bytes.is_empty()).then(|| Self::from_shared(bytes))
    }

    pub fn from_shared(bytes: Arc<[u8]>) -> Self {
        Self(Arc::new(FontBytesInner::Owned(bytes)))
    }
}

impl Deref for FontBytes {
    type Target = [u8];

    fn deref(&self) -> &[u8] {
        match &*self.0 {
            FontBytesInner::Owned(bytes) => bytes,
            #[cfg(unix)]
            FontBytesInner::Mmap { ptr, len } => unsafe {
                std::slice::from_raw_parts(*ptr as *const u8, *len)
            },
        }
    }
}

impl AsRef<[u8]> for FontBytes {
    fn as_ref(&self) -> &[u8] {
        self
    }
}

impl From<Arc<[u8]>> for FontBytes {
    fn from(bytes: Arc<[u8]>) -> Self {
        Self::from_shared(bytes)
    }
}

impl From<Vec<u8>> for FontBytes {
    fn from(bytes: Vec<u8>) -> Self {
        Self::from_shared(Arc::from(bytes))
    }
}

/// A single glyph after shaping.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Glyph {
    /// Glyph index in the face; `0` is `.notdef` (character missing from the font).
    pub id: u32,
    /// **Byte** index in the source text from which the glyph was produced.
    pub cluster: u32,
    /// Bidi level (0 = LTR, 1 = RTL, …) — set by `layout`.
    pub level: u8,
    /// Face index in the fallback chain (0 = primary).
    pub face: usize,
    /// Pen advance in pixels.
    pub advance: f32,
    /// Glyph position adjustment (pixels); does not affect `advance`.
    pub dx: f32,
    pub dy: f32,
}

/// Vertical metrics of the face in pixels.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct VerticalMetrics {
    /// Distance above the baseline (positive).
    pub ascent: f32,
    /// Distance below the baseline (positive).
    pub descent: f32,
    /// Extra spacing between lines (`hhea.lineGap`).
    pub line_gap: f32,
}

/// An in-memory font face (file bytes + collection index).
pub struct FontFace {
    bytes: FontBytes,
    index: u32,
    units_per_em: i32,
    /// Prebuilt harfrust shaping tables (built once per face, reused on every `shape()`).
    shaper_data: ShaperData,
    path: Option<PathBuf>,
    /// Whether the face has color glyphs (CBDT/CBLC, sbix, COLR, SVG).
    color: OnceLock<bool>,
    /// Raw vertical metrics from `hhea`/`OS/2` (font units).
    vertical: OnceLock<Option<(i32, i32, i32)>>,
}

impl FontFace {
    /// Creates a face from file bytes; `index` selects the face in `.ttc`.
    ///
    /// Returns `None` when the file is not a valid font.
    pub fn from_bytes(bytes: Vec<u8>, index: u32) -> Option<Self> {
        Self::from_font_bytes(FontBytes::from(bytes), index)
    }

    /// Like [`FontFace::from_bytes`], but without copying the buffer (`Arc`).
    ///
    /// Allows sharing the same bytes with the rasterizer (FreeType in libLuna).
    pub fn from_shared(bytes: Arc<[u8]>, index: u32) -> Option<Self> {
        Self::from_font_bytes(FontBytes::from_shared(bytes), index)
    }

    /// Creates a face from shared/mmapped [`FontBytes`].
    pub fn from_font_bytes(bytes: FontBytes, index: u32) -> Option<Self> {
        let (shaper_data, units_per_em) = {
            let font = FontRef::from_index(&bytes, index).ok()?;
            let data = ShaperData::new(&font);
            let upem = data.shaper(&font).build().units_per_em();
            (data, upem)
        };
        (units_per_em > 0).then_some(Self {
            bytes,
            index,
            units_per_em,
            shaper_data,
            path: None,
            color: OnceLock::new(),
            vertical: OnceLock::new(),
        })
    }

    /// Loads a face from a file via read-only shared `mmap` (remembers the path for the rasterizer).
    pub fn from_file(path: &Path) -> Option<Self> {
        let bytes = FontBytes::from_file(path)?;
        let mut face = Self::from_font_bytes(bytes, 0)?;
        face.path = Some(path.to_path_buf());
        Some(face)
    }

    /// Shared font bytes (for rasterization with the same file).
    pub fn bytes(&self) -> &FontBytes {
        &self.bytes
    }

    /// File path, if the face came from disk.
    pub fn path(&self) -> Option<&Path> {
        self.path.as_deref()
    }

    /// Units per EM (harfrust shapes in these units).
    pub fn units_per_em(&self) -> i32 {
        self.units_per_em
    }

    /// Whether the face has color glyphs (emoji/COLR).
    ///
    /// We check the SFNT tables once per face. `luna-text` uses this to choose
    /// a color emoji font for emoji graphemes even when the primary has
    /// a monochrome fallback.
    ///
    /// Whether the face contains colour glyphs; used to prefer a colour emoji
    /// face for emoji graphemes even when the primary face has a mono glyph.
    pub fn is_color(&self) -> bool {
        *self.color.get_or_init(|| {
            use read_fonts::types::Tag;
            let Ok(font) = FontRef::from_index(&self.bytes, self.index) else {
                return false;
            };
            [
                Tag::new(b"CBDT"),
                Tag::new(b"CBLC"),
                Tag::new(b"sbix"),
                Tag::new(b"COLR"),
                Tag::new(b"SVG "),
            ]
            .iter()
            .any(|tag| font.table_data(*tag).is_some())
        })
    }

    fn font_ref(&self) -> Option<FontRef<'_>> {
        FontRef::from_index(&self.bytes, self.index).ok()
    }

    /// Vertical metrics of the face in pixels: `ascent`, `descent`, `line_gap`.
    ///
    /// We take `hhea` (like most renderers), and if it is missing — `OS/2`
    /// `sTypo*`. This way `measure` no longer has to call FreeType per character.
    ///
    /// Vertical metrics in pixels; `hhea` first, then `OS/2` typo metrics.
    pub fn vertical_metrics(&self, px: f32) -> VerticalMetrics {
        let raw = *self.vertical.get_or_init(|| {
            let font = FontRef::from_index(&self.bytes, self.index).ok()?;
            if let Ok(hhea) = font.hhea() {
                return Some((
                    i32::from(hhea.ascender().to_i16()),
                    i32::from(hhea.descender().to_i16()),
                    i32::from(hhea.line_gap().to_i16()),
                ));
            }
            if let Ok(os2) = font.os2() {
                return Some((
                    i32::from(os2.s_typo_ascender()),
                    i32::from(os2.s_typo_descender()),
                    i32::from(os2.s_typo_line_gap()),
                ));
            }
            None
        });
        let (asc, desc, gap) = raw.unwrap_or((0, 0, 0));
        let upem = self.units_per_em.max(1);
        if asc == 0 && desc == 0 {
            // Ostatnia deska ratunku — typowy stosunek dla UI.
            return VerticalMetrics {
                ascent: px * 0.8,
                descent: px * 0.2,
                line_gap: 0.0,
            };
        }
        VerticalMetrics {
            ascent: crate::scale(asc, upem, px).max(0.0),
            descent: crate::scale(-desc, upem, px).max(0.0),
            line_gap: crate::scale(gap, upem, px).max(0.0),
        }
    }

    /// Shapes a single text run (uniform direction and script).
    ///
    /// Returns glyphs in harfrust's **visual** order and positions in pixels.
    /// `advance` and offsets are already scaled by `upem`.
    pub fn shape(&self, text: &str, px: f32, direction: Direction) -> Vec<Glyph> {
        if text.is_empty() || px <= 0.0 {
            return Vec::new();
        }
        let Some(font) = self.font_ref() else {
            return Vec::new();
        };
        let shaper = self.shaper_data.shaper(&font).build();
        let mut buffer = UnicodeBuffer::new();
        buffer.push_str(text);
        buffer.set_direction(direction);
        buffer.guess_segment_properties();
        let shaped = shaper.shape(buffer, &[]);

        let upem = self.units_per_em.max(1);
        shaped
            .glyph_infos()
            .iter()
            .zip(shaped.glyph_positions())
            .map(|(info, pos)| Glyph {
                id: info.glyph_id,
                cluster: info.cluster,
                level: 0,
                face: 0,
                advance: crate::scale(pos.x_advance, upem, px),
                dx: crate::scale(pos.x_offset, upem, px),
                dy: crate::scale(pos.y_offset, upem, px),
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn system_font() -> Option<FontFace> {
        const CANDIDATES: &[&str] = &[
            "/usr/share/fonts/dejavu/DejaVuSans.ttf",
            "/usr/share/fonts/TTF/DejaVuSans.ttf",
            "/usr/share/fonts/adwaita/AdwaitaSans-Regular.ttf",
            "/usr/share/fonts/Adwaita/AdwaitaSans-Regular.ttf",
        ];
        CANDIDATES
            .iter()
            .map(Path::new)
            .find(|path| path.exists())
            .and_then(FontFace::from_file)
    }

    #[test]
    fn shapes_each_latin_char() {
        let Some(face) = system_font() else {
            return;
        };
        let glyphs = face.shape("abc", 14.0, Direction::LeftToRight);
        assert_eq!(glyphs.len(), 3);
        assert!(glyphs.iter().all(|glyph| glyph.id != 0));
        assert!(glyphs.iter().all(|glyph| glyph.advance > 0.0));
        // Klaster rośnie wraz z kolejnym znakiem.
        assert!(glyphs[0].cluster < glyphs[1].cluster);
    }

    #[test]
    fn vertical_metrics_scale_with_px() {
        let Some(face) = system_font() else {
            return;
        };
        let small = face.vertical_metrics(16.0);
        let large = face.vertical_metrics(32.0);
        assert!(small.ascent > 0.0 && small.descent > 0.0);
        assert!(small.line_gap >= 0.0);
        assert!(
            (large.ascent - small.ascent * 2.0).abs() < 0.01,
            "{} vs {}",
            large.ascent,
            small.ascent
        );
    }

    #[test]
    fn right_to_left_returns_visual_order() {
        let Some(face) = system_font() else {
            return;
        };
        // „سلام” — harfrust zwraca glify w porządku wizualnym (od prawej).
        let glyphs = face.shape("سلام", 14.0, Direction::RightToLeft);
        assert!(!glyphs.is_empty());
        assert!(glyphs.iter().all(|glyph| glyph.id != 0));
        // Wizualnie pierwszy glif odpowiada ostatniemu klastrowi tekstu.
        assert!(
            glyphs[0].cluster > glyphs[glyphs.len() - 1].cluster,
            "RTL powinien odwrócić kolejność klastrów"
        );
    }

    #[test]
    fn unknown_codepoint_yields_notdef() {
        let Some(face) = system_font() else {
            return;
        };
        let glyphs = face.shape("\u{10FFFF}", 14.0, Direction::LeftToRight);
        assert_eq!(glyphs.len(), 1);
        assert_eq!(glyphs[0].id, 0, "brakujący znak = .notdef");
    }
}
