//! Krój pisma i shaping jednego przebiegu tekstu.
//!
//! `harfrust` kształtuje w jednostkach fontu (`units_per_em`), więc wynik
//! przeliczamy na piksele raz, tutaj — wyżej nikt nie musi znać `upem`.

use std::path::{Path, PathBuf};
use std::sync::{Arc, OnceLock};

use harfrust::{Direction, FontRef, ShaperData, UnicodeBuffer};
use read_fonts::TableProvider;

/// Pojedynczy glif po shapingu.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Glyph {
    /// Indeks glifu w kroju; `0` to `.notdef` (brak znaku w foncie).
    pub id: u32,
    /// Indeks **bajtowy** w tekście źródłowym, z którego powstał glif.
    pub cluster: u32,
    /// Poziom bidi (0 = LTR, 1 = RTL, …) — ustawia `layout`.
    pub level: u8,
    /// Indeks kroju w łańcuchu fallbacków (0 = podstawowy).
    pub face: usize,
    /// Przesunięcie pióra w pikselach.
    pub advance: f32,
    /// Korekta pozycji glifu (piksele); nie wpływa na `advance`.
    pub dx: f32,
    pub dy: f32,
}

/// Pionowe metryki kroju w pikselach.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct VerticalMetrics {
    /// Odległość ponad linią bazową (dodatnia).
    pub ascent: f32,
    /// Odległość pod linią bazową (dodatnia).
    pub descent: f32,
    /// Dodatkowy odstęp między liniami (`hhea.lineGap`).
    pub line_gap: f32,
}

/// Krój pisma w pamięci (bajty pliku + indeks w kolekcji).
pub struct FontFace {
    bytes: Arc<[u8]>,
    index: u32,
    units_per_em: i32,
    path: Option<PathBuf>,
    /// Czy krój ma kolorowe glify (CBDT/CBLC, sbix, COLR, SVG).
    color: OnceLock<bool>,
    /// Surowe metryki pionowe z `hhea`/`OS/2` (jednostki fontu).
    vertical: OnceLock<Option<(i32, i32, i32)>>,
}

impl FontFace {
    /// Tworzy krój z bajtów pliku; `index` wybiera twarz w `.ttc`.
    ///
    /// Zwraca `None`, gdy plik nie jest poprawnym fontem.
    pub fn from_bytes(bytes: Vec<u8>, index: u32) -> Option<Self> {
        Self::from_shared(Arc::from(bytes), index)
    }

    /// Jak [`FontFace::from_bytes`], ale bez kopiowania bufora (`Arc`).
    ///
    /// Pozwala dzielić te same bajty z rasteryzatorem (FreeType w libLuna).
    pub fn from_shared(bytes: Arc<[u8]>, index: u32) -> Option<Self> {
        let units_per_em = {
            let font = FontRef::from_index(&bytes, index).ok()?;
            let data = ShaperData::new(&font);
            data.shaper(&font).build().units_per_em()
        };
        (units_per_em > 0).then_some(Self {
            bytes,
            index,
            units_per_em,
            path: None,
            color: OnceLock::new(),
            vertical: OnceLock::new(),
        })
    }

    /// Wczytuje krój z pliku (zapamiętuje ścieżkę dla rasteryzatora).
    pub fn from_file(path: &Path) -> Option<Self> {
        let bytes: Arc<[u8]> = std::fs::read(path).ok()?.into();
        let mut face = Self::from_shared(bytes, 0)?;
        face.path = Some(path.to_path_buf());
        Some(face)
    }

    /// Współdzielone bajty fontu (do rasteryzacji tym samym plikiem).
    pub fn bytes(&self) -> &Arc<[u8]> {
        &self.bytes
    }

    /// Ścieżka pliku, jeśli krój pochodzi z dysku.
    pub fn path(&self) -> Option<&Path> {
        self.path.as_deref()
    }

    /// Jednostki na EM (harfrust kształtuje właśnie w nich).
    pub fn units_per_em(&self) -> i32 {
        self.units_per_em
    }

    /// Czy krój ma kolorowe glify (emoji/COLR).
    ///
    /// Sprawdzamy tabele SFNT raz na krój. `luna-text` używa tego do wyboru
    /// kolorowego emoji-fontu dla grafemów emoji, nawet gdy primary ma
    /// monochromatyczny zamiennik.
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

    /// Pionowe metryki kroju w pikselach: `ascent`, `descent`, `line_gap`.
    ///
    /// Bierzemy `hhea` (jak większość rendererów), a gdy go brak — `OS/2`
    /// `sTypo*`. Dzięki temu `measure` nie musi już wołać FreeType per znak.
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

    /// Kształtuje jeden przebieg tekstu (jednolity kierunek i skrypt).
    ///
    /// Zwraca glify w kolejności **wizualnej** harfrusta i pozycje w pikselach.
    /// `advance` i offsety są już przeliczone przez `upem`.
    pub fn shape(&self, text: &str, px: f32, direction: Direction) -> Vec<Glyph> {
        if text.is_empty() || px <= 0.0 {
            return Vec::new();
        }
        let Some(font) = self.font_ref() else {
            return Vec::new();
        };
        let data = ShaperData::new(&font);
        let shaper = data.shaper(&font).build();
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
