//! Silnik tekstu: **FreeType z hintingiem** (jak GTK/Qt), z fallbackiem do
//! `fontdue`, gdy biblioteki nie ma w systemie.
//!
//! Po co hinting: `fontdue` rasteryzuje bez niego, więc przy 11–13 px pionowe
//! kreski lądują między pikselami i tekst dostaje 2–3 px szarości — na zwykłym
//! monitorze 96 DPI wygląda to na rozmycie. FreeType z `FT_LOAD_TARGET_LIGHT`
//! przyciąga kreski do siatki pikseli, zachowując miękkie zaokrąglenia.
//!
//! FreeType ładujemy przez `dlopen` (tak samo jak EGL/GBM), więc nie dokładamy
//! zależności linkowania: brak biblioteki = cichy fallback do `fontdue`.
//!
//! Kontrakt (`measure`/`glyph`/`draw`) jest wspólny dla obu backendów.
//!
//! Text engine: FreeType (hinted) loaded through `dlopen`, with a silent
//! `fontdue` fallback. The public contract does not change.

use std::collections::{HashMap, VecDeque};
use std::ffi::{
    c_char, c_int, c_long, c_short, c_uchar, c_uint, c_ulong, c_ushort, c_void, CString,
};
use std::path::Path;
use std::ptr;
use std::sync::{Arc, Mutex, OnceLock};

use libluna_core::style::weight;
use libluna_core::{Color, Size};

use fontdue::{Font, FontSettings};

/// Ścieżki fontu podstawowego, w kolejności preferencji (Adwaita Sans → DejaVu).
pub(crate) const REGULAR_CANDIDATES: &[&str] = &[
    "/usr/share/fonts/Adwaita/AdwaitaSans-Regular.ttf",
    "/usr/share/fonts/adwaita/AdwaitaSans-Regular.ttf",
    "/usr/share/fonts/dejavu/DejaVuSans.ttf",
    "/usr/share/fonts/TTF/DejaVuSans.ttf",
];

/// Ścieżki fontu pogrubionego.
const BOLD_CANDIDATES: &[&str] = &[
    "/usr/share/fonts/Adwaita/AdwaitaSans-Bold.ttf",
    "/usr/share/fonts/adwaita/AdwaitaSans-Bold.ttf",
    "/usr/share/fonts/dejavu/DejaVuSans-Bold.ttf",
    "/usr/share/fonts/TTF/DejaVuSans-Bold.ttf",
];

/// Ścieżki fontu o **stałej szerokości** (terminal, edytory kodu).
const MONO_CANDIDATES: &[&str] = &[
    "/usr/share/fonts/Adwaita/AdwaitaMono-Regular.ttf",
    "/usr/share/fonts/adwaita/AdwaitaMono-Regular.ttf",
    "/usr/share/fonts/dejavu/DejaVuSansMono.ttf",
    "/usr/share/fonts/TTF/DejaVuSansMono.ttf",
    "/usr/share/fonts/noto/NotoSansMono-Regular.ttf",
    "/usr/share/fonts/truetype/dejavu/DejaVuSansMono.ttf",
];

/// Ścieżki pogrubionego fontu o stałej szerokości.
const MONO_BOLD_CANDIDATES: &[&str] = &[
    "/usr/share/fonts/Adwaita/AdwaitaMono-Bold.ttf",
    "/usr/share/fonts/adwaita/AdwaitaMono-Bold.ttf",
    "/usr/share/fonts/dejavu/DejaVuSansMono-Bold.ttf",
    "/usr/share/fonts/TTF/DejaVuSansMono-Bold.ttf",
    "/usr/share/fonts/noto/NotoSansMono-Bold.ttf",
    "/usr/share/fonts/truetype/dejavu/DejaVuSansMono-Bold.ttf",
];

// ── FreeType przez dlopen ────────────────────────────────────────────────────

/// `FT_LOAD_RENDER` — wyrenderuj bitmapę od razu do `glyph->bitmap`.
const FT_LOAD_RENDER: i32 = 1 << 2;
/// `FT_LOAD_NO_HINTING` — rasteryzacja bez hintingu (fallback/diagnostyka).
const FT_LOAD_NO_HINTING: i32 = 1 << 1;
/// `FT_LOAD_TARGET_LIGHT` — hinting „lekki”: pionowe kreski do siatki pikseli,
/// bez agresywnego zniekształcania kształtów.
const FT_LOAD_TARGET_LIGHT: i32 = 1 << 16;
/// Tryb bitmapy `FT_PIXEL_MODE_GRAY` (8 bitów krycia na piksel).
const FT_PIXEL_MODE_GRAY: c_uchar = 2;
/// Tryb bitmapy `FT_PIXEL_MODE_BGRA` — kolor premnożony (emoji, COLR).
const FT_PIXEL_MODE_BGRA: c_uchar = 7;
/// `FT_LOAD_COLOR` — poproś FreeType o kolorową bitmapę (CBDT/COLR).
const FT_LOAD_COLOR: i32 = 1 << 20;
/// `FT_KERNING_DEFAULT` — kerning dopasowany do siatki pikseli (26.6).
const FT_KERNING_DEFAULT: c_uint = 0;
/// `RTLD_LAZY` — rozwiązywanie symboli przy pierwszym użyciu.
const RTLD_LAZY: c_int = 1;

extern "C" {
    fn dlopen(filename: *const c_char, flags: c_int) -> *mut c_void;
    fn dlsym(handle: *mut c_void, symbol: *const c_char) -> *mut c_void;
}

type FtLibraryPtr = *mut c_void;
type FtFacePtr = *mut FtFaceRec;

#[repr(C)]
#[allow(dead_code)]
struct FtGeneric {
    data: *mut c_void,
    finalizer: *mut c_void,
}

#[repr(C)]
#[allow(dead_code)]
struct FtBbox {
    x_min: c_long,
    y_min: c_long,
    x_max: c_long,
    y_max: c_long,
}

#[repr(C)]
#[allow(dead_code)]
struct FtBitmap {
    rows: c_uint,
    width: c_uint,
    pitch: c_int,
    buffer: *mut c_uchar,
    num_grays: c_ushort,
    pixel_mode: c_uchar,
    palette_mode: c_uchar,
    palette: *mut c_void,
}

#[repr(C)]
#[allow(dead_code)]
struct FtVector {
    x: c_long,
    y: c_long,
}

#[repr(C)]
#[allow(dead_code)]
struct FtGlyphMetrics {
    width: c_long,
    height: c_long,
    hori_bearing_x: c_long,
    hori_bearing_y: c_long,
    hori_advance: c_long,
    vert_bearing_x: c_long,
    vert_bearing_y: c_long,
    vert_advance: c_long,
}

/// `FT_GlyphSlotRec` — czytamy tylko `bitmap*`, `advance` i `metrics`.
#[repr(C)]
#[allow(dead_code)]
struct FtGlyphSlotRec {
    library: *mut c_void,
    face: *mut c_void,
    next: *mut c_void,
    glyph_index: c_uint,
    generic: FtGeneric,
    metrics: FtGlyphMetrics,
    linear_hori_advance: c_long,
    linear_vert_advance: c_long,
    advance: FtVector,
    format: c_uint,
    bitmap: FtBitmap,
    bitmap_left: c_int,
    bitmap_top: c_int,
}

/// `FT_Bitmap_Size` — rozmiary strike’ów w foncie bitmapowym.
#[repr(C)]
#[allow(dead_code)]
struct FtBitmapSize {
    height: c_short,
    width: c_short,
    size: c_long,
    x_ppem: c_long,
    y_ppem: c_long,
}

/// `FT_Size_Metrics` — potrzebujemy tylko `y_ppem` (rozmiar strike’a bitmapek).
#[repr(C)]
#[allow(dead_code)]
struct FtSizeMetrics {
    x_ppem: c_ushort,
    y_ppem: c_ushort,
    x_scale: c_long,
    y_scale: c_long,
    ascender: c_long,
    descender: c_long,
    height: c_long,
    max_advance: c_long,
}

/// `FT_SizeRec` — początek struktury wystarcza do odczytu `metrics.y_ppem`.
#[repr(C)]
#[allow(dead_code)]
struct FtSizeRec {
    face: *mut c_void,
    generic: FtGeneric,
    metrics: FtSizeMetrics,
    internal: *mut c_void,
}

/// `FT_FaceRec` — potrzebujemy tylko `glyph` (i pól kontrolnych).
#[repr(C)]
#[allow(dead_code)]
struct FtFaceRec {
    num_faces: c_long,
    face_index: c_long,
    face_flags: c_long,
    style_flags: c_long,
    num_glyphs: c_long,
    family_name: *const c_char,
    style_name: *const c_char,
    num_fixed_sizes: c_int,
    available_sizes: *mut c_void,
    num_charmaps: c_int,
    charmaps: *mut c_void,
    generic: FtGeneric,
    bbox: FtBbox,
    units_per_em: c_ushort,
    ascender: c_short,
    descender: c_short,
    height: c_short,
    max_advance_width: c_short,
    max_advance_height: c_short,
    underline_position: c_short,
    underline_thickness: c_short,
    glyph: *mut FtGlyphSlotRec,
    size: *mut c_void,
    charmap: *mut c_void,
}

/// Rozwiązane funkcje FreeType. `None` = biblioteki nie ma w systemie.
struct FtApi {
    init: unsafe extern "C" fn(*mut FtLibraryPtr) -> c_int,
    new_face: unsafe extern "C" fn(FtLibraryPtr, *const c_char, c_long, *mut FtFacePtr) -> c_int,
    new_memory_face:
        unsafe extern "C" fn(FtLibraryPtr, *const u8, c_long, c_long, *mut FtFacePtr) -> c_int,
    set_char_size: unsafe extern "C" fn(FtFacePtr, c_long, c_long, c_uint, c_uint) -> c_int,
    select_size: unsafe extern "C" fn(FtFacePtr, c_int) -> c_int,
    load_char: unsafe extern "C" fn(FtFacePtr, c_ulong, i32) -> c_int,
    load_glyph: unsafe extern "C" fn(FtFacePtr, c_uint, i32) -> c_int,
    get_char_index: unsafe extern "C" fn(FtFacePtr, c_ulong) -> c_uint,
    get_kerning: unsafe extern "C" fn(FtFacePtr, c_uint, c_uint, c_uint, *mut FtVector) -> c_int,
    done_face: unsafe extern "C" fn(FtFacePtr) -> c_int,
    done_library: unsafe extern "C" fn(FtLibraryPtr) -> c_int,
}

/// Ładuje `libfreetype` i rozwiązuje symbole raz na proces.
fn ft_api() -> Option<&'static FtApi> {
    static API: OnceLock<Option<FtApi>> = OnceLock::new();
    API.get_or_init(load_ft_api).as_ref()
}

fn load_ft_api() -> Option<FtApi> {
    // Nazwy, pod którymi dystrybucje instalują FreeType.
    let handle = ["libfreetype.so.6", "libfreetype.so"]
        .iter()
        .find_map(|name| {
            let name = CString::new(*name).ok()?;
            // SAFETY: `dlopen` na stałej nazwie; uchwyt żyje do końca procesu.
            let handle = unsafe { dlopen(name.as_ptr(), RTLD_LAZY) };
            (!handle.is_null()).then_some(handle)
        })?;
    // SAFETY: symbole rozwiązujemy raz, a sygnatury odpowiadają API FreeType 2.
    unsafe {
        Some(FtApi {
            init: resolve(handle, "FT_Init_FreeType")?,
            new_face: resolve(handle, "FT_New_Face")?,
            new_memory_face: resolve(handle, "FT_New_Memory_Face")?,
            set_char_size: resolve(handle, "FT_Set_Char_Size")?,
            select_size: resolve(handle, "FT_Select_Size")?,
            load_char: resolve(handle, "FT_Load_Char")?,
            load_glyph: resolve(handle, "FT_Load_Glyph")?,
            get_char_index: resolve(handle, "FT_Get_Char_Index")?,
            get_kerning: resolve(handle, "FT_Get_Kerning")?,
            done_face: resolve(handle, "FT_Done_Face")?,
            done_library: resolve(handle, "FT_Done_FreeType")?,
        })
    }
}

/// Rozwiązuje symbol do wskaźnika na funkcję.
///
/// SAFETY: `T` musi być typem wskaźnika na funkcję o sygnaturze zgodnej z API
/// biblioteki; wywołujący odpowiada za poprawność.
unsafe fn resolve<T: Copy>(handle: *mut c_void, name: &str) -> Option<T> {
    let name = CString::new(name).ok()?;
    let ptr = dlsym(handle, name.as_ptr());
    if ptr.is_null() {
        return None;
    }
    Some(std::mem::transmute_copy(&ptr))
}

/// Otwarty krój pisma w FreeType (stan rozmiaru jest wspólny dla twarzy).
pub(crate) struct FtFace {
    library: FtLibraryPtr,
    face: FtFacePtr,
    /// Ostatnio ustawiony rozmiar (px) — FreeType trzyma go w stanie twarzy.
    size_px: f32,
    /// Cache metryk: `(znak, px w 26.6)` → `(advance, ascent, descent)`.
    metrics: HashMap<(u32, u32), (f32, f32, f32)>,
    /// Cache bitmap: `(znak, px w 26.6, hinting)` → glif.
    rasters: HashMap<(u32, u32, bool), GlyphRaster>,
    /// Cache bitmap po indeksie glifu (shaping harfrustem).
    rasters_by_id: HashMap<(u32, u32), GlyphRaster>,
    /// Bajty fontu, gdy twarz otwarto z pamięci — muszą żyć dłużej niż `face`.
    _memory: Option<Arc<[u8]>>,
}

// SAFETY: dostęp do twarzy serializuje `Mutex` w `Face::Ft`, a FreeType pozwala
// używać różnych twarzy z różnych wątków.
unsafe impl Send for FtFace {}

impl FtFace {
    pub(crate) fn open(path: &Path) -> Option<Self> {
        let api = ft_api()?;
        let path = CString::new(path.to_string_lossy().as_bytes()).ok()?;
        let mut library: FtLibraryPtr = ptr::null_mut();
        let mut face: FtFacePtr = ptr::null_mut();
        // SAFETY: uchwyty inicjalizuje FreeType; sprawdzamy każdy błąd.
        unsafe {
            if (api.init)(&mut library) != 0 {
                return None;
            }
            if (api.new_face)(library, path.as_ptr(), 0, &mut face) != 0 || face.is_null() {
                (api.done_library)(library);
                return None;
            }
            // Kontrola układu struktur: bez slotu glifów nie ma sensu ryzykować.
            if (*face).glyph.is_null() || (*face).num_glyphs <= 0 {
                (api.done_face)(face);
                (api.done_library)(library);
                return None;
            }
        }
        Some(Self {
            library,
            face,
            size_px: 0.0,
            metrics: HashMap::new(),
            rasters: HashMap::new(),
            rasters_by_id: HashMap::new(),
            _memory: None,
        })
    }

    /// Otwiera twarz z **współdzielonych** bajtów (te same, których używa
    /// `luna-text` do shapingu).
    ///
    /// Bez kopiowania: `Arc` musi żyć tak długo jak twarz FreeType, więc trzymamy
    /// go w polu `memory`.
    ///
    /// Opens a face from the bytes shared with shaping; the `Arc` is kept alive
    /// in `memory` for as long as FreeType uses it.
    pub(crate) fn open_shared(bytes: Arc<[u8]>) -> Option<Self> {
        let api = ft_api()?;
        if bytes.is_empty() {
            return None;
        }
        let mut library: FtLibraryPtr = ptr::null_mut();
        let mut face: FtFacePtr = ptr::null_mut();
        // SAFETY: `bytes` żyje w `Arc` trzymanym niżej; FreeType tylko czyta.
        unsafe {
            if (api.init)(&mut library) != 0 {
                return None;
            }
            let len = bytes.len() as c_long;
            if (api.new_memory_face)(library, bytes.as_ptr(), len, 0, &mut face) != 0
                || face.is_null()
            {
                (api.done_library)(library);
                return None;
            }
            if (*face).glyph.is_null() || (*face).num_glyphs <= 0 {
                (api.done_face)(face);
                (api.done_library)(library);
                return None;
            }
        }
        Some(Self {
            library,
            face,
            size_px: 0.0,
            metrics: HashMap::new(),
            rasters: HashMap::new(),
            rasters_by_id: HashMap::new(),
            _memory: Some(bytes),
        })
    }

    /// Ustawia rozmiar w pikselach (26.6) — tylko gdy naprawdę się zmienił.
    fn set_px(&mut self, px: f32) -> Option<()> {
        let api = ft_api()?;
        let px = px.max(1.0);
        if (self.size_px - px).abs() < 0.001 {
            return Some(());
        }
        let size = (f64::from(px) * 64.0).round() as c_long;
        // SAFETY: `self.face` jest żywą twarzą; rozmiar w 26.6 przy 72 DPI.
        let err = unsafe { (api.set_char_size)(self.face, 0, size, 72, 72) };
        if err == 0 {
            self.size_px = px;
            return Some(());
        }

        // Fonty bitmapowe (NotoColorEmoji) nie mają skalarnego rozmiaru —
        // wybieramy najbliższy strike i sami skalujemy bitmapę.
        //
        // Bitmap-only fonts have no scalable size: select the closest strike.
        let fixed = unsafe { (*self.face).num_fixed_sizes };
        let scalable = unsafe { (*self.face).face_flags } & 1 != 0;
        if !scalable && fixed > 0 {
            let wanted = size;
            let mut best = (0usize, c_long::MAX);
            // SAFETY: `available_sizes` ma `num_fixed_sizes` wpisów.
            unsafe {
                let sizes = (*self.face).available_sizes as *const FtBitmapSize;
                for index in 0..fixed as usize {
                    let ppem = (*sizes.add(index)).y_ppem;
                    let distance = (ppem - wanted).abs();
                    if distance < best.1 {
                        best = (index, distance);
                    }
                }
            }
            // SAFETY: indeks mieści się w `num_fixed_sizes`.
            if unsafe { (api.select_size)(self.face, best.0 as c_int) } == 0 {
                self.size_px = px;
                return Some(());
            }
        }
        None
    }

    /// Metryki glifu: `(advance, ascent, descent)` w pikselach.
    fn metrics(&mut self, ch: char, px: f32) -> Option<(f32, f32, f32)> {
        let key = (ch as u32, (px.max(1.0) * 64.0).round() as u32);
        if let Some(cached) = self.metrics.get(&key) {
            return Some(*cached);
        }
        let api = ft_api()?;
        self.set_px(px)?;
        // Bez `FT_LOAD_RENDER`: potrzebne są metryki, nie bitmapa.
        // SAFETY: twarz żywa, flaga poprawna.
        if unsafe { (api.load_char)(self.face, ch as c_ulong, FT_LOAD_TARGET_LIGHT) } != 0 {
            return None;
        }
        // SAFETY: po udanym `FT_Load_Char` slot glifu jest wypełniony.
        let slot = unsafe { &*(*self.face).glyph };
        let m = &slot.metrics;
        let advance = slot.advance.x as f32 / 64.0;
        let bearing = m.hori_bearing_y as f32 / 64.0;
        let descent = (m.height as f32 - m.hori_bearing_y as f32) / 64.0;
        let out = (advance, bearing, descent);
        if self.metrics.len() > 4096 {
            self.metrics.clear();
        }
        self.metrics.insert(key, out);
        Some(out)
    }

    /// Rasteryzuje glif do bitmapy krycia. `hint` wyłącza hinting (diagnostyka).
    fn glyph_raster(&mut self, ch: char, px: f32, hint: bool) -> Option<GlyphRaster> {
        let key = (ch as u32, (px.max(1.0) * 64.0).round() as u32, hint);
        if let Some(cached) = self.rasters.get(&key) {
            return Some(cached.clone());
        }
        let api = ft_api()?;
        self.set_px(px)?;
        let flags = FT_LOAD_RENDER
            | FT_LOAD_COLOR
            | if hint {
                FT_LOAD_TARGET_LIGHT
            } else {
                FT_LOAD_NO_HINTING
            };
        // SAFETY: twarz żywa, flagi poprawne.
        if unsafe { (api.load_char)(self.face, ch as c_ulong, flags) } != 0 {
            return None;
        }
        let out = self.slot_raster(px)?;
        if self.rasters.len() > 2048 {
            self.rasters.clear();
        }
        self.rasters.insert(key, out.clone());
        Some(out)
    }

    /// Rasteryzuje glif o indeksie z shaping (harfrust) — bez mapowania znaku.
    ///
    /// Używane przez tekst kształtowany, gdzie ligatury i formy arabskie mają
    /// własne `glyph_id`; `FT_Load_Char` nie dałoby tych samych glifów.
    pub(crate) fn glyph_raster_by_id(&mut self, glyph: u32, px: f32) -> Option<GlyphRaster> {
        let key = (glyph, (px.max(1.0) * 64.0).round() as u32);
        if let Some(cached) = self.rasters_by_id.get(&key) {
            return Some(cached.clone());
        }
        let api = ft_api()?;
        self.set_px(px)?;
        let flags = FT_LOAD_RENDER | FT_LOAD_TARGET_LIGHT | FT_LOAD_COLOR;
        // SAFETY: twarz żywa, indeks glifu pochodzi z tego samego pliku fontu.
        if unsafe { (api.load_glyph)(self.face, glyph, flags) } != 0 {
            return None;
        }
        let out = self.slot_raster(px)?;
        if self.rasters_by_id.len() > 2048 {
            self.rasters_by_id.clear();
        }
        self.rasters_by_id.insert(key, out.clone());
        Some(out)
    }

    /// Czyta aktualnie załadowany slot glifu (po `FT_Load_Char`/`FT_Load_Glyph`).
    ///
    /// Kolorowe bitmapy (`FT_PIXEL_MODE_BGRA`) są skalowane z rozmiaru strike’a do
    /// `target_px`, bo NotoColorEmoji ma jeden duży strike (np. 136 px), a UI
    /// rysuje emoji przy 14–20 px.
    ///
    /// Color bitmaps are downscaled from the strike size to `target_px`; emoji
    /// fonts typically ship one large bitmap strike.
    fn slot_raster(&self, target_px: f32) -> Option<GlyphRaster> {
        // SAFETY: po udanym `FT_Load_*` slot glifu jest wypełniony.
        let slot = unsafe { &*(*self.face).glyph };
        let (w, h) = (slot.bitmap.width as usize, slot.bitmap.rows as usize);
        let advance = slot.advance.x as f32 / 64.0;
        // Pusta bitmapa (np. spacja): liczy się tylko przesunięcie pióra.
        if w == 0 || h == 0 || slot.bitmap.buffer.is_null() {
            return Some(GlyphRaster {
                width: 0,
                height: 0,
                coverage: Vec::new(),
                rgba: None,
                xmin: 0,
                ymin: 0,
                advance,
            });
        }

        match slot.bitmap.pixel_mode {
            FT_PIXEL_MODE_GRAY => {
                let mut coverage = vec![0u8; w * h];
                // SAFETY: `pitch` opisuje rozstaw wierszy, `buffer` ma `h` wierszy;
                // ujemny `pitch` oznacza bitmapę „do góry nogami”.
                unsafe {
                    let pitch = slot.bitmap.pitch as isize;
                    let step = pitch.unsigned_abs();
                    for row in 0..h {
                        let src_row = if pitch >= 0 { row } else { h - 1 - row };
                        let src = slot.bitmap.buffer.add(src_row * step);
                        for col in 0..w {
                            coverage[row * w + col] = *src.add(col);
                        }
                    }
                }
                Some(GlyphRaster {
                    width: w,
                    height: h,
                    coverage,
                    rgba: None,
                    xmin: slot.bitmap_left,
                    // `bitmap_top` to odległość góry bitmapy **nad** linią bazową;
                    // kontrakt `GlyphRaster` trzyma `ymin` jako `top - height`
                    // (wartość ujemna = bitmapa nad bazową), tak jak `fontdue`.
                    ymin: slot.bitmap_top - h as i32,
                    advance,
                })
            }
            FT_PIXEL_MODE_BGRA => {
                let source = color_bitmap_rgba(&slot.bitmap, w, h);
                let em_px = self.size_y_ppem().max(1.0);
                let factor = (target_px.max(1.0) / em_px).clamp(0.05, 4.0);
                let (rgba, nw, nh) = resize_rgba(&source, w, h, factor);
                let coverage = rgba.chunks_exact(4).map(|px| px[3]).collect();
                Some(GlyphRaster {
                    width: nw,
                    height: nh,
                    coverage,
                    rgba: Some(rgba),
                    xmin: (slot.bitmap_left as f32 * factor).round() as i32,
                    ymin: ((slot.bitmap_top - h as i32) as f32 * factor).round() as i32,
                    advance: advance * factor,
                })
            }
            // MONO/LCD nie są obsługiwane — zostaje fallback do `fontdue`.
            _ => None,
        }
    }

    /// `y_ppem` wybranego strike’a (piksele na EM).
    fn size_y_ppem(&self) -> f32 {
        // SAFETY: `size` należy do żywej twarzy; czytamy tylko pierwsze pola.
        unsafe {
            if self.face.is_null() {
                return 0.0;
            }
            let size = (*self.face).size;
            if size.is_null() {
                return 0.0;
            }
            (*(size as *const FtSizeRec)).metrics.y_ppem as f32
        }
    }

    /// Czy krój ma glif dla danego znaku.
    pub(crate) fn has_glyph(&self, ch: char) -> bool {
        let Some(api) = ft_api() else {
            return false;
        };
        // SAFETY: twarz żywa; `FT_Get_Char_Index` tylko czyta mapę znaków.
        unsafe { (api.get_char_index)(self.face, ch as c_ulong) != 0 }
    }

    /// Kerning pary znaków w pikselach (0 = brak pary albo brak danych).
    fn kern(&mut self, left: char, right: char, px: f32) -> f32 {
        let Some(api) = ft_api() else {
            return 0.0;
        };
        self.set_px(px).map_or(0.0, |()| {
            // SAFETY: twarz żywa; indeksy znaków i `FT_Vector` na stosie.
            unsafe {
                let left = (api.get_char_index)(self.face, left as c_ulong);
                let right = (api.get_char_index)(self.face, right as c_ulong);
                if left == 0 || right == 0 {
                    return 0.0;
                }
                let mut vector = FtVector { x: 0, y: 0 };
                let err =
                    (api.get_kerning)(self.face, left, right, FT_KERNING_DEFAULT, &mut vector);
                if err != 0 {
                    return 0.0;
                }
                vector.x as f32 / 64.0
            }
        })
    }
}

impl Drop for FtFace {
    fn drop(&mut self) {
        let Some(api) = ft_api() else {
            return;
        };
        // SAFETY: zwalniamy dokładnie te uchwyty, które utworzył `open`.
        unsafe {
            if !self.face.is_null() {
                (api.done_face)(self.face);
            }
            if !self.library.is_null() {
                (api.done_library)(self.library);
            }
        }
    }
}

// ── Kolorowe bitmapy (emoji, COLR) ─────────────────────────────────────────

/// Przepisuje `FT_PIXEL_MODE_BGRA` (premnożone) do RGBA, prostując `pitch`.
fn color_bitmap_rgba(bitmap: &FtBitmap, w: usize, h: usize) -> Vec<u8> {
    let mut out = vec![0u8; w * h * 4];
    let pitch = bitmap.pitch as isize;
    let step = pitch.unsigned_abs();
    // SAFETY: `buffer` ma `h` wierszy po `step` bajtów; każdy piksel to 4 bajty.
    unsafe {
        for row in 0..h {
            let src_row = if pitch >= 0 { row } else { h - 1 - row };
            let src = bitmap.buffer.add(src_row * step);
            for col in 0..w {
                let px = src.add(col * 4);
                let dst = (row * w + col) * 4;
                out[dst] = *px.add(2); // B G R A -> R G B A
                out[dst + 1] = *px.add(1);
                out[dst + 2] = *px;
                out[dst + 3] = *px.add(3);
            }
        }
    }
    out
}

/// Skaluje premnożone RGBA. Downscale = box filter, upscale = bilinear.
fn resize_rgba(src: &[u8], w: usize, h: usize, factor: f32) -> (Vec<u8>, usize, usize) {
    let nw = ((w as f32 * factor).round() as usize).max(1);
    let nh = ((h as f32 * factor).round() as usize).max(1);
    if nw == w && nh == h {
        return (src.to_vec(), w, h);
    }
    let mut out = vec![0u8; nw * nh * 4];

    if factor < 1.0 {
        // Box filter: średnia z bloku źródłowego (premnożone kanały sumują się
        // poprawnie, więc zwykłe uśrednienie jest OK).
        //
        // Box filter: average the source block (premultiplied channels average
        // correctly, so a plain mean is fine).
        for dy in 0..nh {
            let y0 = dy * h / nh;
            let y1 = (((dy + 1) * h + nh - 1) / nh).min(h).max(y0 + 1);
            for dx in 0..nw {
                let x0 = dx * w / nw;
                let x1 = (((dx + 1) * w + nw - 1) / nw).min(w).max(x0 + 1);
                let mut sum = [0u32; 4];
                let mut count = 0u32;
                for sy in y0..y1 {
                    for sx in x0..x1 {
                        let i = (sy * w + sx) * 4;
                        for c in 0..4 {
                            sum[c] += u32::from(src[i + c]);
                        }
                        count += 1;
                    }
                }
                let dst = (dy * nw + dx) * 4;
                for c in 0..4 {
                    out[dst + c] = (sum[c] / count.max(1)) as u8;
                }
            }
        }
    } else {
        // Bilinear: wystarcza dla powiększonego tekstu/emoji.
        //
        // Bilinear is enough for enlarged emoji.
        for dy in 0..nh {
            let sy = ((dy as f32 + 0.5) * h as f32 / nh as f32 - 0.5).clamp(0.0, (h - 1) as f32);
            let y0 = sy.floor() as usize;
            let y1 = (y0 + 1).min(h - 1);
            let ty = sy - y0 as f32;
            for dx in 0..nw {
                let sx =
                    ((dx as f32 + 0.5) * w as f32 / nw as f32 - 0.5).clamp(0.0, (w - 1) as f32);
                let x0 = sx.floor() as usize;
                let x1 = (x0 + 1).min(w - 1);
                let tx = sx - x0 as f32;
                let p00 = (y0 * w + x0) * 4;
                let p10 = (y0 * w + x1) * 4;
                let p01 = (y1 * w + x0) * 4;
                let p11 = (y1 * w + x1) * 4;
                let dst = (dy * nw + dx) * 4;
                for c in 0..4 {
                    let top = f32::from(src[p00 + c]) * (1.0 - tx) + f32::from(src[p10 + c]) * tx;
                    let bottom =
                        f32::from(src[p01 + c]) * (1.0 - tx) + f32::from(src[p11 + c]) * tx;
                    out[dst + c] = (top * (1.0 - ty) + bottom * ty).round().clamp(0.0, 255.0) as u8;
                }
            }
        }
    }
    (out, nw, nh)
}

// ── Wspólny interfejs rasteryzatora ─────────────────────────────────────────

/// Backend rasteryzacji jednego kroju pisma.
enum Raster {
    /// FreeType z hintingiem — preferowany.
    Ft(Mutex<FtFace>),
    /// `fontdue` — fallback, gdy nie ma `libfreetype`.
    Fd(Font),
}

/// Krój w silniku: shaping (`luna-text`) + rasteryzacja (FreeType/fontdue).
///
/// Oba backendy dzielą **te same bajty fontu**, więc indeksy glifów z harfrusta
/// odpowiadają temu, co rysuje FreeType (ligatury i formy arabskie włącznie).
///
/// One font in the engine: shaping plus rasterisation, both sharing the exact
/// same font bytes so shaped glyph ids resolve correctly when drawing.
struct Face {
    shape: luna_text::FontFace,
    raster: Raster,
}

impl Face {
    fn open(path: &Path) -> Option<Self> {
        let shape = luna_text::FontFace::from_file(path)?;
        let bytes = Arc::clone(shape.bytes());
        let raster = if let Some(ft) = FtFace::open_shared(Arc::clone(&bytes)) {
            Raster::Ft(Mutex::new(ft))
        } else {
            let font = Font::from_bytes(bytes.to_vec(), FontSettings::default()).ok()?;
            Raster::Fd(font)
        };
        Some(Self { shape, raster })
    }

    /// Czy glify liczy FreeType (czyli z hintingiem).
    fn hinted(&self) -> bool {
        matches!(self.raster, Raster::Ft(_))
    }

    /// `(advance, ascent, descent)` w pikselach.
    fn metrics(&self, ch: char, px: f32) -> (f32, f32, f32) {
        match &self.raster {
            Raster::Ft(ft) => ft
                .lock()
                .ok()
                .and_then(|mut ft| ft.metrics(ch, px))
                .unwrap_or((0.0, 0.0, 0.0)),
            Raster::Fd(font) => {
                let m = font.metrics(ch, px);
                (
                    m.advance_width,
                    m.height as f32 + m.ymin as f32,
                    -(m.ymin as f32),
                )
            }
        }
    }

    fn raster(&self, ch: char, px: f32) -> Option<GlyphRaster> {
        match &self.raster {
            Raster::Ft(ft) => ft.lock().ok()?.glyph_raster(ch, px, true),
            Raster::Fd(font) => {
                let (metrics, coverage) = font.rasterize(ch, px);
                Some(GlyphRaster {
                    width: metrics.width,
                    height: metrics.height,
                    coverage,
                    rgba: None,
                    xmin: metrics.xmin,
                    ymin: metrics.ymin,
                    advance: font.metrics(ch, px).advance_width,
                })
            }
        }
    }

    /// Rasteryzuje glif o indeksie z shaping (`luna-text`).
    fn raster_indexed(&self, glyph: u32, px: f32) -> Option<GlyphRaster> {
        match &self.raster {
            Raster::Ft(ft) => ft.lock().ok()?.glyph_raster_by_id(glyph, px),
            Raster::Fd(font) => {
                let index = glyph as u16;
                let (metrics, coverage) = font.rasterize_indexed(index, px);
                Some(GlyphRaster {
                    width: metrics.width,
                    height: metrics.height,
                    coverage,
                    rgba: None,
                    xmin: metrics.xmin,
                    ymin: metrics.ymin,
                    advance: font.metrics_indexed(index, px).advance_width,
                })
            }
        }
    }

    /// Czy krój ma glif dla znaku (do wyboru fallbacku).
    fn has_glyph(&self, ch: char) -> bool {
        match &self.raster {
            Raster::Ft(ft) => ft.lock().map(|ft| ft.has_glyph(ch)).unwrap_or(false),
            Raster::Fd(font) => font.lookup_glyph_index(ch) != 0,
        }
    }

    /// Kerning pary znaków w pikselach (0 = brak pary).
    fn kern(&self, left: char, right: char, px: f32) -> f32 {
        match &self.raster {
            Raster::Ft(ft) => ft
                .lock()
                .map(|mut ft| ft.kern(left, right, px))
                .unwrap_or(0.0),
            Raster::Fd(font) => font.horizontal_kern(left, right, px).unwrap_or(0.0),
        }
    }
}

// ── Publiczne API silnika ───────────────────────────────────────────────────

/// Pojedynczy glif gotowy do wgrania do atlasu.
#[derive(Clone)]
pub struct GlyphRaster {
    pub width: usize,
    pub height: usize,
    /// Krycie glifu, `width * height` bajtów (0 = przezroczysty).
    pub coverage: Vec<u8>,
    /// Kolorowe glify (emoji/COLR): premnożone RGBA, `width * height * 4`.
    pub rgba: Option<Vec<u8>>,
    /// Pozycja bitmapy względem punktu wstawienia (px).
    pub xmin: i32,
    pub ymin: i32,
    /// Szerokość przesunięcia pióra (px), liczona z **dokładnego** rozmiaru.
    pub advance: f32,
}

/// Ograniczony cache wyników shapingu (klucz: px, tekst, grubość).
///
/// `measure` i `draw` pytają o te same napisy w każdej klatce; shaping
/// harfrustem jest najdroższą częścią tekstu, więc trzymamy gotowe glify.
///
/// Bounded shaping cache; `measure` and `draw` ask for the same labels every
/// frame, so we keep the shaped glyphs instead of re-shaping them.
struct ShapeCache {
    slots: [HashMap<u32, HashMap<String, Arc<Vec<luna_text::Glyph>>>>; 2],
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

    fn get(&self, slot: usize, px_bits: u32, text: &str) -> Option<Arc<Vec<luna_text::Glyph>>> {
        self.slots[slot]
            .get(&px_bits)
            .and_then(|map| map.get(text))
            .cloned()
    }

    fn insert(
        &mut self,
        slot: usize,
        px_bits: u32,
        text: &str,
        glyphs: Arc<Vec<luna_text::Glyph>>,
    ) {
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
            .insert(text.to_owned(), glyphs);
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

/// Silnik tekstu: trzyma fonty i potrafi mierzyć oraz rysować napisy.
pub struct TextEngine {
    regular: Option<Face>,
    bold: Option<Face>,
    /// Łańcuch fallbacków (CJK, symbole) — budowany przy pierwszym braku glifu.
    fallbacks: OnceLock<Vec<Face>>,
    /// Kolejność twarzy dla shapingu: slot 0 = regular, slot 1 = pogrubienie.
    /// Indeksy odnoszą się do `regular` (0), `bold` (1) i `fallbacks` (2..).
    orders: [OnceLock<Vec<usize>>; 2],
    /// Cache wyników shapingu (tekst + px + grubość).
    shaping: Mutex<ShapeCache>,
}

impl TextEngine {
    /// Tworzy silnik z fontów systemowych (może działać bez nich).
    ///
    /// Kolejność: `font.conf` → `LUNA_FONT` → wbudowane kandydaty. Wybrana
    /// w Ustawieniach czcionka ma więc pierwszeństwo, a brak pliku nie psuje
    /// startu aplikacji.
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
        Self {
            regular,
            bold,
            fallbacks: OnceLock::new(),
            orders: std::array::from_fn(|_| OnceLock::new()),
            shaping: Mutex::new(ShapeCache::new(256)),
        }
    }

    /// Silnik z fontem o **stałej szerokości** (terminal, edytor kodu).
    ///
    /// `font.conf` (`mono`/`mono_bold`) ma pierwszeństwo, potem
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
        Self {
            regular,
            bold,
            fallbacks: OnceLock::new(),
            orders: std::array::from_fn(|_| OnceLock::new()),
            shaping: Mutex::new(ShapeCache::new(256)),
        }
    }

    /// Silnik bez fontów (przybliżone metryki, brak rysowania) — do pomiaru drzew układu,
    /// które nie zawierają etykiet. Tani w tworzeniu.
    pub fn none() -> Self {
        Self {
            regular: None,
            bold: None,
            fallbacks: OnceLock::new(),
            orders: std::array::from_fn(|_| OnceLock::new()),
            shaping: Mutex::new(ShapeCache::new(256)),
        }
    }

    /// Czy jakikolwiek font został wczytany.
    pub fn has_font(&self) -> bool {
        self.regular.is_some()
    }

    /// Czy glify rasteryzuje FreeType (z hintingiem), a nie `fontdue`.
    ///
    /// Diagnostyka i testy: brak `libfreetype` daje tu `false`.
    pub fn hinted(&self) -> bool {
        self.regular.as_ref().is_some_and(Face::hinted)
    }

    fn font_for(&self, weight: u16) -> Option<&Face> {
        if weight >= weight::BOLD {
            self.bold.as_ref().or(self.regular.as_ref())
        } else {
            self.regular.as_ref()
        }
    }

    /// Fallbacki ładowane leniwie (pierwszy brak glifu w foncie podstawowym).
    fn fallbacks(&self) -> &[Face] {
        self.fallbacks.get_or_init(build_fallbacks)
    }

    /// Twarz po indeksie `luna-text`: 0 = regular, 1 = bold, 2.. = fallbacki.
    fn face_at(&self, index: usize) -> Option<&Face> {
        match index {
            0 => self.regular.as_ref(),
            1 => self.bold.as_ref(),
            index => self.fallbacks().get(index - 2),
        }
    }

    /// Indeks twarzy podstawowej dla danej grubości.
    fn primary_index(&self, weight: u16) -> Option<usize> {
        if weight >= weight::BOLD {
            if self.bold.is_some() {
                Some(1)
            } else if self.regular.is_some() {
                Some(0)
            } else {
                None
            }
        } else if self.regular.is_some() {
            Some(0)
        } else {
            None
        }
    }

    /// Kolejność twarzy do shapingu, budowana raz dla grubości zwykłej i raz
    /// dla pogrubionej. Te same indeksy wracają w `Glyph::face`.
    ///
    /// Face order for shaping, cached once per weight class; the same indices
    /// are returned in `Glyph::face`.
    fn order(&self, weight: u16) -> &[usize] {
        let slot = if weight >= weight::BOLD { 1 } else { 0 };
        self.orders[slot].get_or_init(|| {
            let mut order = Vec::new();
            if let Some(primary) = self.primary_index(weight) {
                order.push(primary);
            }
            order.extend((0..self.fallbacks().len()).map(|index| index + 2));
            order
        })
    }

    /// Kształtuje tekst (bidi, ligatury, kerning GPOS) i zwraca glify w pikselach
    /// fizycznych. `Glyph::face` wskazuje twarz do rasteryzacji.
    ///
    /// Wynik jest cache’owany — `measure` i `draw` pytają o te same napisy
    /// w każdej klatce.
    ///
    /// Shapes text and returns physical-pixel glyphs; results are cached.
    pub fn shape(&self, text: &str, px: f32, weight: u16) -> Vec<luna_text::Glyph> {
        self.shape_shared(text, px, weight)
            .map(|glyphs| (*glyphs).clone())
            .unwrap_or_default()
    }

    /// Shaping z cache (współdzielony `Arc`, bez kopiowania glifów).
    fn shape_shared(&self, text: &str, px: f32, weight: u16) -> Option<Arc<Vec<luna_text::Glyph>>> {
        if text.is_empty() || px <= 0.0 {
            return None;
        }
        let slot = if weight >= weight::BOLD { 1 } else { 0 };
        let px_bits = px.to_bits();
        if let Ok(cache) = self.shaping.lock() {
            if let Some(hit) = cache.get(slot, px_bits, text) {
                return Some(hit);
            }
        }

        let order = self.order(weight);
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
        let glyphs = Arc::new(luna_text::shape_line_refs(text, &chain, px));
        if let Ok(mut cache) = self.shaping.lock() {
            cache.insert(slot, px_bits, text, Arc::clone(&glyphs));
        }
        Some(glyphs)
    }

    #[cfg(test)]
    fn shape_cache_len(&self) -> usize {
        self.shaping.lock().map(|cache| cache.len()).unwrap_or(0)
    }

    /// Rasteryzuje glif wskazany przez shaping (`face` + `glyph`).
    ///
    /// Bitmapa liczona jest w rozmiarze zaokrąglonym do 0,5 px (mniej wariantów
    /// w atlasie); przesunięcia pióra pochodzą z shapingu, więc pozostają
    /// dokładne.
    pub fn glyph_indexed(
        &self,
        face: usize,
        glyph: u32,
        px: f32,
        weight: u16,
    ) -> Option<GlyphRaster> {
        let order = self.order(weight);
        let index = *order.get(face)?;
        let face = self.face_at(index)?;
        let exact = px.max(1.0);
        let quantized = ((exact * 2.0).round() / 2.0).max(1.0);
        face.raster_indexed(glyph, quantized)
    }

    /// Krój, który faktycznie ma glif: podstawowy albo pierwszy fallback.
    fn face_for(&self, ch: char, weight: u16) -> Option<&Face> {
        let primary = self.font_for(weight)?;
        if primary.has_glyph(ch) {
            return Some(primary);
        }
        self.fallbacks()
            .iter()
            .find(|face| face.has_glyph(ch))
            .or(Some(primary))
    }

    /// Kerning pary znaków w pikselach fizycznych (0 = brak pary albo różne kroje).
    ///
    /// Atlas GPU rysuje glify pojedynczo, więc to jedyny sposób, żeby pary typu
    /// „AV” albo „To” nie rozjeżdżały się względem `measure`.
    pub fn kern(&self, left: char, right: char, px: f32, weight: u16) -> f32 {
        let (Some(first), Some(second)) =
            (self.face_for(left, weight), self.face_for(right, weight))
        else {
            return 0.0;
        };
        if std::ptr::eq(first, second) {
            first.kern(left, right, px)
        } else {
            0.0
        }
    }

    /// Szerokość i wysokość tekstu w pikselach logicznych.
    ///
    /// Szerokość pochodzi z tego samego shapingu co rysowanie (ligatury,
    /// GPOS-kerning), więc układ i obraz nie rozjeżdżają się. Wysokość liczymy
    /// z metryk krojów, żeby zachować dotychczasowe zachowanie akapitów.
    ///
    /// Width comes from the same shaping path as drawing; height stays based on
    /// face metrics so paragraph layout behaves as before.
    pub fn measure(&self, text: &str, size: f64, weight: u16) -> Size {
        if self.font_for(weight).is_none() {
            // Tryb bez fontu: przybliżenie, żeby układ miał sens.
            return Size::new(text.chars().count() as f64 * size * 0.5, size * 1.2);
        }

        let px = size as f32;
        let shaped = self.shape_shared(text, px, weight);
        let advance: f32 = shaped
            .as_ref()
            .map(|glyphs| glyphs.iter().map(|glyph| glyph.advance).sum())
            .unwrap_or(0.0);

        // Wysokość z metryk pionowych twarzy użytych w shapingu — bez
        // `FT_Load_Char` per znak. `line_gap` zostaje do wykorzystania przez
        // akapity (np. przyszły line-height).
        //
        // Height comes from the vertical metrics of the faces actually used;
        // no per-character FreeType call.
        let mut max_ascent = 0.0f32;
        let mut max_descent = 0.0f32;
        if let Some(glyphs) = &shaped {
            let order = self.order(weight);
            let mut used: Vec<usize> = Vec::new();
            for glyph in glyphs.iter() {
                if used.contains(&glyph.face) {
                    continue;
                }
                used.push(glyph.face);
                if let Some(face) = order.get(glyph.face).and_then(|index| self.face_at(*index)) {
                    let metrics = face.shape.vertical_metrics(px);
                    max_ascent = max_ascent.max(metrics.ascent);
                    max_descent = max_descent.max(metrics.descent);
                }
            }
        }
        Size::new(advance as f64, (max_ascent + max_descent) as f64)
    }

    /// Rasteryzuje jeden glif na potrzeby atlasu GPU.
    ///
    /// Bitmapa jest liczona w rozmiarze zaokrąglonym do 0,5 px (mniej wariantów
    /// w atlasie), ale `advance` wraca z **dokładnego** `px` — inaczej długie
    /// napisy rozjeżdżałyby się względem `measure`.
    pub fn glyph(&self, ch: char, px: f32, weight: u16) -> Option<GlyphRaster> {
        let face = self.face_for(ch, weight)?;
        let exact = px.max(1.0);
        let quantized = ((exact * 2.0).round() / 2.0).max(1.0);
        let mut glyph = face.raster(ch, quantized)?;
        glyph.advance = face.metrics(ch, exact).0;
        Some(glyph)
    }

    /// Rysuje tekst do bufora RGBA8888 **premnożonego** (format tiny-skia).
    ///
    /// `origin` w pikselach fizycznych, `size` skalowana przez `scale`.
    /// `clip` ogranicza rysowanie do prostokąta (piksele fizyczne) — używane
    /// przy aktywnym `Scene::push_clip`.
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
        if self.font_for(weight).is_none() {
            return;
        }

        let px = (size * scale) as f32;
        if px <= 0.0 {
            return;
        }
        let order = self.order(weight);
        if order.is_empty() {
            return;
        }
        let Some(glyphs) = self.shape_shared(text, px, weight) else {
            return;
        };

        let (r, g, b) = (color.r * color.a, color.g * color.a, color.b * color.a);
        let alpha = color.a;

        let mut pen_x = origin_x;
        let baseline_y = origin_y;
        for glyph in glyphs.iter() {
            let Some(face) = order.get(glyph.face).and_then(|index| self.face_at(*index)) else {
                continue;
            };
            let Some(raster) = face.raster_indexed(glyph.id, px) else {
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

fn load_first(paths: &[&str]) -> Option<Face> {
    paths.iter().find_map(|p| load_font(p))
}

/// Buduje łańcuch fallbacków: `LUNA_FALLBACK_FONTS` (ścieżki po `:`) albo `fc-match`.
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

/// Ścieżka pliku wybrana przez `fc-match` dla wzorca fontconfig.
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

fn load_from_env(var: &str) -> Option<Face> {
    std::env::var(var).ok().and_then(|p| load_font(&p))
}

fn load_font(path: &str) -> Option<Face> {
    load_font_path(Path::new(path))
}

fn load_font_path(path: &Path) -> Option<Face> {
    Face::open(path)
}

/// Prostokąt obcinania w pikselach fizycznych (półotwarty: `x0..x1`, `y0..y1`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ClipRect {
    pub x0: i64,
    pub y0: i64,
    pub x1: i64,
    pub y1: i64,
}

/// Nakłada bitmapę krycia glifu na bufor premnożony (operacja „over”).
#[allow(clippy::too_many_arguments)]
fn blend_glyph(
    buf: &mut [u8],
    buf_w: usize,
    buf_h: usize,
    gx: i64,
    gy: i64,
    gw: usize,
    gh: usize,
    coverage: &[u8],
    sr: f32,
    sg: f32,
    sb: f32,
    sa: f32,
    clip: Option<ClipRect>,
) {
    for row in 0..gh {
        let y = gy + row as i64;
        if y < 0 || y >= buf_h as i64 {
            continue;
        }
        if let Some(c) = clip {
            if y < c.y0 || y >= c.y1 {
                continue;
            }
        }
        for col in 0..gw {
            let x = gx + col as i64;
            if x < 0 || x >= buf_w as i64 {
                continue;
            }
            if let Some(c) = clip {
                if x < c.x0 || x >= c.x1 {
                    continue;
                }
            }
            let cov = coverage[row * gw + col] as f32 / 255.0;
            if cov <= 0.0 {
                continue;
            }
            // Źródło premnożone, przemnożone jeszcze przez krycie glifu.
            let a_s = sa * cov;
            let r_s = sr * cov;
            let g_s = sg * cov;
            let b_s = sb * cov;

            let idx = (y as usize * buf_w + x as usize) * 4;
            let inv = 1.0 - a_s;
            let a_d = buf[idx + 3] as f32 / 255.0;
            let r_d = buf[idx] as f32 / 255.0;
            let g_d = buf[idx + 1] as f32 / 255.0;
            let b_d = buf[idx + 2] as f32 / 255.0;

            let out_a = a_s + a_d * inv;
            let out_r = r_s + r_d * inv;
            let out_g = g_s + g_d * inv;
            let out_b = b_s + b_d * inv;

            buf[idx] = (out_r * 255.0).round().clamp(0.0, 255.0) as u8;
            buf[idx + 1] = (out_g * 255.0).round().clamp(0.0, 255.0) as u8;
            buf[idx + 2] = (out_b * 255.0).round().clamp(0.0, 255.0) as u8;
            buf[idx + 3] = (out_a * 255.0).round().clamp(0.0, 255.0) as u8;
        }
    }
}

/// Nakłada kolorową bitmapę (premnożone RGBA) na bufor premnożony.
#[allow(clippy::too_many_arguments)]
fn blend_color_glyph(
    buf: &mut [u8],
    buf_w: usize,
    buf_h: usize,
    gx: i64,
    gy: i64,
    gw: usize,
    gh: usize,
    rgba: &[u8],
    alpha: f32,
    clip: Option<ClipRect>,
) {
    for row in 0..gh {
        let y = gy + row as i64;
        if y < 0 || y >= buf_h as i64 {
            continue;
        }
        if let Some(c) = clip {
            if y < c.y0 || y >= c.y1 {
                continue;
            }
        }
        for col in 0..gw {
            let x = gx + col as i64;
            if x < 0 || x >= buf_w as i64 {
                continue;
            }
            if let Some(c) = clip {
                if x < c.x0 || x >= c.x1 {
                    continue;
                }
            }
            let src = (row * gw + col) * 4;
            let a_s = f32::from(rgba[src + 3]) / 255.0 * alpha;
            if a_s <= 0.0 {
                continue;
            }
            // Bitmapa jest premnożona; `alpha` to krycie całego tekstu.
            let r_s = f32::from(rgba[src]) / 255.0 * alpha;
            let g_s = f32::from(rgba[src + 1]) / 255.0 * alpha;
            let b_s = f32::from(rgba[src + 2]) / 255.0 * alpha;

            let idx = (y as usize * buf_w + x as usize) * 4;
            let inv = 1.0 - a_s;
            let a_d = f32::from(buf[idx + 3]) / 255.0;
            let r_d = f32::from(buf[idx]) / 255.0;
            let g_d = f32::from(buf[idx + 1]) / 255.0;
            let b_d = f32::from(buf[idx + 2]) / 255.0;

            buf[idx] = ((r_s + r_d * inv) * 255.0).round().clamp(0.0, 255.0) as u8;
            buf[idx + 1] = ((g_s + g_d * inv) * 255.0).round().clamp(0.0, 255.0) as u8;
            buf[idx + 2] = ((b_s + b_d * inv) * 255.0).round().clamp(0.0, 255.0) as u8;
            buf[idx + 3] = ((a_s + a_d * inv) * 255.0).round().clamp(0.0, 255.0) as u8;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn measure_without_font_is_positive() {
        let engine = TextEngine {
            regular: None,
            bold: None,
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
    fn glyph_has_coverage_and_advance() {
        let Some(path) = REGULAR_CANDIDATES
            .iter()
            .map(Path::new)
            .find(|path| path.exists())
        else {
            return;
        };
        let Some(face) = Face::open(path) else {
            return;
        };
        let glyph = face.raster('A', 14.0).expect("glif 'A'");
        assert!(glyph.width > 0 && glyph.height > 0);
        assert_eq!(glyph.coverage.len(), glyph.width * glyph.height);
        assert!(glyph.coverage.iter().any(|c| *c > 0));
        assert!(glyph.advance > 0.0);
    }

    /// Hinting musi realnie zmniejszyć liczbę półtonów na krawędziach kresek.
    ///
    /// `fontdue` (i FreeType bez hintingu) zostawiają po bokach pionowych kresek
    /// 2–3 px szarości; `FT_LOAD_TARGET_LIGHT` przyciąga je do siatki pikseli.
    #[test]
    fn hinting_reduces_half_tone_pixels() {
        let Some(path) = REGULAR_CANDIDATES
            .iter()
            .map(Path::new)
            .find(|path| path.exists())
        else {
            return;
        };
        let Some(face) = Face::open(path) else {
            return;
        };
        let Raster::Ft(ft) = &face.raster else {
            // Brak libfreetype na tej maszynie — test nie ma czego sprawdzać.
            return;
        };
        let mut ft = ft.lock().expect("twarz FreeType");
        let grey = |glyph: &GlyphRaster| {
            glyph
                .coverage
                .iter()
                .filter(|c| **c >= 8 && **c < 248)
                .count()
        };
        let mut hinted = 0usize;
        let mut plain = 0usize;
        for ch in ['H', 'l', 'i', 'E', 'T'] {
            let hinted_glyph = ft.glyph_raster(ch, 12.0, true).expect("glif hinted");
            let plain_glyph = ft.glyph_raster(ch, 12.0, false).expect("glif unhinted");
            hinted += grey(&hinted_glyph);
            plain += grey(&plain_glyph);
        }
        assert!(
            hinted < plain,
            "hinting powinien redukować półtony (hinted={hinted}, bez={plain})"
        );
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
    fn blend_glyph_respects_clip() {
        // Białe 4×2, pełne krycie glifu; czerwony glif obcięty do kolumn 0..2.
        let (w, h) = (4usize, 2usize);
        let mut buf = vec![255u8; w * h * 4];
        let cov = vec![255u8; w * h];
        let clip = Some(ClipRect {
            x0: 0,
            y0: 0,
            x1: 2,
            y1: 2,
        });
        blend_glyph(&mut buf, w, h, 0, 0, w, h, &cov, 1.0, 0.0, 0.0, 1.0, clip);
        let px = |x: usize, y: usize| {
            let i = (y * w + x) * 4;
            (buf[i], buf[i + 1], buf[i + 2], buf[i + 3])
        };
        // W klipie: czerwony, pełne krycie.
        assert_eq!(px(0, 0), (255, 0, 0, 255));
        assert_eq!(px(1, 1), (255, 0, 0, 255));
        // Poza klipem: nietknięte białe tło.
        assert_eq!(px(2, 0), (255, 255, 255, 255));
        assert_eq!(px(3, 1), (255, 255, 255, 255));
    }
}
