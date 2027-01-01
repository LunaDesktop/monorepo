//! Glyph rasterizer and CPU glyph blending.
//!
//! Owns FreeType (`dlopen`) with hinting and the `fontdue` fallback, glyph
//! bitmaps (coverage / premultiplied RGBA for colour glyphs), and pixel
//! compositing into a premultiplied RGBA8888 buffer.
//!
//! Shaping, measurement and font selection live in [`crate::text`]; backends
//! consume [`GlyphRasterizer`] without depending on layout APIs.

use std::collections::HashMap;
use std::ffi::{
    c_char, c_int, c_long, c_short, c_uchar, c_uint, c_ulong, c_ushort, c_void, CString,
};
use std::path::Path;
use std::ptr;
use std::sync::{Arc, Mutex, OnceLock};

use fontdue::{Font, FontSettings};

// ── FreeType przez dlopen ────────────────────────────────────────────────────

/// `FT_LOAD_RENDER` — render the bitmap directly into `glyph->bitmap`.
const FT_LOAD_RENDER: i32 = 1 << 2;
/// `FT_LOAD_NO_HINTING` — rasterization without hinting (fallback/diagnostics).
const FT_LOAD_NO_HINTING: i32 = 1 << 1;
/// `FT_LOAD_TARGET_LIGHT` — "light" hinting: vertical strokes to the pixel grid,
/// without aggressively distorting shapes.
const FT_LOAD_TARGET_LIGHT: i32 = 1 << 16;
/// Bitmap mode `FT_PIXEL_MODE_GRAY` (8 bits of coverage per pixel).
const FT_PIXEL_MODE_GRAY: c_uchar = 2;
/// Bitmap mode `FT_PIXEL_MODE_BGRA` — premultiplied color (emoji, COLR).
const FT_PIXEL_MODE_BGRA: c_uchar = 7;
/// `FT_LOAD_COLOR` — ask FreeType for a color bitmap (CBDT/COLR).
const FT_LOAD_COLOR: i32 = 1 << 20;
/// `FT_KERNING_DEFAULT` — kerning snapped to the pixel grid (26.6).
const FT_KERNING_DEFAULT: c_uint = 0;
/// `RTLD_LAZY` — symbol resolution on first use.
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

/// `FT_GlyphSlotRec` — we read only `bitmap*`, `advance` and `metrics`.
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

/// `FT_Bitmap_Size` — strike sizes in a bitmap font.
#[repr(C)]
#[allow(dead_code)]
struct FtBitmapSize {
    height: c_short,
    width: c_short,
    size: c_long,
    x_ppem: c_long,
    y_ppem: c_long,
}

/// `FT_Size_Metrics` — we only need `y_ppem` (bitmap strike size).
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

/// `FT_SizeRec` — the beginning of the structure suffices to read `metrics.y_ppem`.
#[repr(C)]
#[allow(dead_code)]
struct FtSizeRec {
    face: *mut c_void,
    generic: FtGeneric,
    metrics: FtSizeMetrics,
    internal: *mut c_void,
}

/// `FT_FaceRec` — we only need `glyph` (and control fields).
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

/// Resolved FreeType functions. `None` = the library is not in the system.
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

/// Loads `libfreetype` and resolves symbols once per process.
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

/// Resolves a symbol to a function pointer.
///
/// SAFETY: `T` must be a function pointer type with a signature matching the
/// library API; the caller is responsible for correctness.
unsafe fn resolve<T: Copy>(handle: *mut c_void, name: &str) -> Option<T> {
    let name = CString::new(name).ok()?;
    let ptr = dlsym(handle, name.as_ptr());
    if ptr.is_null() {
        return None;
    }
    Some(std::mem::transmute_copy(&ptr))
}

/// An open typeface in FreeType (size state is shared for the face).
pub(crate) struct FtFace {
    library: FtLibraryPtr,
    face: FtFacePtr,
    /// Last set size (px) — FreeType keeps it in the face state.
    size_px: f32,
    /// Metrics cache: `(char, px in 26.6)` → `(advance, ascent, descent)`.
    metrics: HashMap<(u32, u32), (f32, f32, f32)>,
    /// Bitmap cache: `(char, px in 26.6, hinting)` → glyph.
    rasters: HashMap<(u32, u32, bool), Arc<GlyphRaster>>,
    /// Bitmap cache by glyph index (harfrust shaping).
    rasters_by_id: HashMap<(u32, u32), Arc<GlyphRaster>>,
    /// Font bytes when the face was opened from memory — they must outlive `face`.
    _memory: Option<luna_text::FontBytes>,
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

    /// Opens a face from **shared** bytes (the same ones used by
    /// `luna-text` for shaping).
    ///
    /// Without copying: the `Arc` must live as long as the FreeType face, so we keep
    /// it in the `memory` field.
    ///
    /// Opens a face from the bytes shared with shaping; the `Arc` is kept alive
    /// in `memory` for as long as FreeType uses it.
    pub(crate) fn open_shared(bytes: luna_text::FontBytes) -> Option<Self> {
        let api = ft_api()?;
        if bytes.is_empty() {
            return None;
        }
        let mut library: FtLibraryPtr = ptr::null_mut();
        let mut face: FtFacePtr = ptr::null_mut();
        // SAFETY: `bytes` żyje w `FontBytes` trzymanym niżej; FreeType tylko czyta.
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

    /// Sets the size in pixels (26.6) — only when it actually changed.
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

    /// Glyph metrics: `(advance, ascent, descent)` in pixels.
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

    /// Rasterizes a glyph into a coverage bitmap. `hint` disables hinting (diagnostics).
    fn glyph_raster(&mut self, ch: char, px: f32, hint: bool) -> Option<GlyphRaster> {
        self.glyph_raster_arc(ch, px, hint)
            .map(|raster| (*raster).clone())
    }

    fn glyph_raster_arc(&mut self, ch: char, px: f32, hint: bool) -> Option<Arc<GlyphRaster>> {
        let key = (ch as u32, (px.max(1.0) * 64.0).round() as u32, hint);
        if let Some(cached) = self.rasters.get(&key) {
            return Some(Arc::clone(cached));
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
        let out = Arc::new(self.slot_raster(px)?);
        if self.rasters.len() > 2048 {
            self.rasters.clear();
        }
        self.rasters.insert(key, Arc::clone(&out));
        Some(out)
    }

    /// Rasterizes a glyph by index from shaping (harfrust) — without character mapping.
    ///
    /// Used by shaped text, where ligatures and Arabic forms have
    /// their own `glyph_id`; `FT_Load_Char` would not yield the same glyphs.
    pub(crate) fn glyph_raster_by_id(&mut self, glyph: u32, px: f32) -> Option<GlyphRaster> {
        self.glyph_raster_by_id_arc(glyph, px)
            .map(|raster| (*raster).clone())
    }

    /// Shared glyph raster (no bitmap copy) for drawing hot paths.
    pub(crate) fn glyph_raster_by_id_arc(
        &mut self,
        glyph: u32,
        px: f32,
    ) -> Option<Arc<GlyphRaster>> {
        let key = (glyph, (px.max(1.0) * 64.0).round() as u32);
        if let Some(cached) = self.rasters_by_id.get(&key) {
            return Some(Arc::clone(cached));
        }
        let api = ft_api()?;
        self.set_px(px)?;
        let flags = FT_LOAD_RENDER | FT_LOAD_TARGET_LIGHT | FT_LOAD_COLOR;
        // SAFETY: twarz żywa, indeks glifu pochodzi z tego samego pliku fontu.
        if unsafe { (api.load_glyph)(self.face, glyph, flags) } != 0 {
            return None;
        }
        let out = Arc::new(self.slot_raster(px)?);
        if self.rasters_by_id.len() > 2048 {
            self.rasters_by_id.clear();
        }
        self.rasters_by_id.insert(key, Arc::clone(&out));
        Some(out)
    }

    /// Reads the currently loaded glyph slot (after `FT_Load_Char`/`FT_Load_Glyph`).
    ///
    /// Color bitmaps (`FT_PIXEL_MODE_BGRA`) are scaled from the strike size to
    /// `target_px`, because NotoColorEmoji has one large strike (e.g. 136 px), while the UI
    /// draws emoji at 14–20 px.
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

    /// `y_ppem` of the selected strike (pixels per EM).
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

    /// Whether the typeface has a glyph for the given character.
    pub(crate) fn has_glyph(&self, ch: char) -> bool {
        let Some(api) = ft_api() else {
            return false;
        };
        // SAFETY: twarz żywa; `FT_Get_Char_Index` tylko czyta mapę znaków.
        unsafe { (api.get_char_index)(self.face, ch as c_ulong) != 0 }
    }

    /// Kerning of a character pair in pixels (0 = no pair or no data).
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

/// Rewrites `FT_PIXEL_MODE_BGRA` (premultiplied) to RGBA, straightening `pitch`.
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

/// Scales premultiplied RGBA. Downscale = box filter, upscale = bilinear.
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

// ── Rasteryzator glifów (backend) ────────────────────────────────────────────

/// Rasterization backend for a single typeface.
enum Raster {
    /// FreeType with hinting — preferred.
    Ft(Mutex<FtFace>),
    /// `fontdue` — fallback when `libfreetype` is missing.
    Fd(Font),
}

/// Glyph rasterizer for one typeface: FreeType with hinting, or `fontdue`.
///
/// It is deliberately independent of shaping/measurement. Both use the same
/// font bytes so glyph indices produced by `luna-text` resolve to the same
/// glyphs (including ligatures and Arabic forms).
pub(crate) struct GlyphRasterizer {
    raster: Raster,
}

impl GlyphRasterizer {
    /// Opens a rasterizer over font bytes shared with shaping.
    pub(crate) fn open_shared(bytes: luna_text::FontBytes) -> Option<Self> {
        let raster = if let Some(ft) = FtFace::open_shared(bytes.clone()) {
            Raster::Ft(Mutex::new(ft))
        } else {
            let font = Font::from_bytes(&*bytes, FontSettings::default()).ok()?;
            Raster::Fd(font)
        };
        Some(Self { raster })
    }

    /// Whether glyphs are rendered by FreeType (i.e. with hinting).
    pub(crate) fn hinted(&self) -> bool {
        matches!(self.raster, Raster::Ft(_))
    }

    /// `(advance, ascent, descent)` in pixels.
    pub(crate) fn metrics(&self, ch: char, px: f32) -> (f32, f32, f32) {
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

    /// Rasterizes a character directly (diagnostics, simple paths).
    pub(crate) fn raster(&self, ch: char, px: f32) -> Option<GlyphRaster> {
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
                    advance: metrics.advance_width,
                })
            }
        }
    }

    /// Rasterizes a glyph by index from shaping (`luna-text`).
    pub(crate) fn raster_indexed(&self, glyph: u32, px: f32) -> Option<GlyphRaster> {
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

    /// Shared raster for drawing: FreeType hits return a cheap `Arc` clone
    /// instead of copying the glyph bitmap on every frame.
    pub(crate) fn raster_indexed_arc(&self, glyph: u32, px: f32) -> Option<Arc<GlyphRaster>> {
        match &self.raster {
            Raster::Ft(ft) => ft.lock().ok()?.glyph_raster_by_id_arc(glyph, px),
            Raster::Fd(_) => self.raster_indexed(glyph, px).map(Arc::new),
        }
    }

    /// Whether the typeface has a glyph for the character (fallback selection).
    pub(crate) fn has_glyph(&self, ch: char) -> bool {
        match &self.raster {
            Raster::Ft(ft) => ft.lock().map(|ft| ft.has_glyph(ch)).unwrap_or(false),
            Raster::Fd(font) => font.lookup_glyph_index(ch) != 0,
        }
    }

    /// Kerning of a character pair in pixels (0 = no pair).
    pub(crate) fn kern(&self, left: char, right: char, px: f32) -> f32 {
        match &self.raster {
            Raster::Ft(ft) => ft
                .lock()
                .map(|mut ft| ft.kern(left, right, px))
                .unwrap_or(0.0),
            Raster::Fd(font) => font.horizontal_kern(left, right, px).unwrap_or(0.0),
        }
    }
}

// ── Dane glifu i blending CPU ────────────────────────────────────────────────

/// A single glyph ready to be uploaded to the atlas.
#[derive(Clone)]
pub struct GlyphRaster {
    pub width: usize,
    pub height: usize,
    /// Glyph coverage, `width * height` bytes (0 = transparent).
    pub coverage: Vec<u8>,
    /// Color glyphs (emoji/COLR): premultiplied RGBA, `width * height * 4`.
    pub rgba: Option<Vec<u8>>,
    /// Bitmap position relative to the insertion point (px).
    pub xmin: i32,
    pub ymin: i32,
    /// Pen advance width (px), computed from the **exact** size.
    pub advance: f32,
}

/// Clipping rectangle in physical pixels (half-open: `x0..x1`, `y0..y1`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ClipRect {
    pub x0: i64,
    pub y0: i64,
    pub x1: i64,
    pub y1: i64,
}

/// Division by 255 rounded (integer, no floating point).
#[inline]
fn div255(x: u32) -> u32 {
    let x = x + 128;
    (x + (x >> 8)) >> 8
}

/// Premultiplied color component (0..255) from a normalized float.
#[inline]
fn to_u8(value: f32) -> u32 {
    (value.clamp(0.0, 1.0) * 255.0).round() as u32
}

/// Visible intersection of a glyph box with the buffer and optional clip.
#[inline]
fn glyph_bounds(
    buf_w: usize,
    buf_h: usize,
    gx: i64,
    gy: i64,
    gw: usize,
    gh: usize,
    clip: Option<ClipRect>,
) -> Option<(i64, i64, i64, i64)> {
    let x0 = gx.max(0).max(clip.map_or(i64::MIN, |c| c.x0));
    let y0 = gy.max(0).max(clip.map_or(i64::MIN, |c| c.y0));
    let x1 = (gx + gw as i64)
        .min(buf_w as i64)
        .min(clip.map_or(i64::MAX, |c| c.x1));
    let y1 = (gy + gh as i64)
        .min(buf_h as i64)
        .min(clip.map_or(i64::MAX, |c| c.y1));
    (x0 < x1 && y0 < y1).then_some((x0, y0, x1, y1))
}

/// Applies a glyph coverage bitmap to a premultiplied buffer ("over" operation).
#[allow(clippy::too_many_arguments)]
pub(crate) fn blend_glyph(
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
    let Some((x0, y0, x1, y1)) = glyph_bounds(buf_w, buf_h, gx, gy, gw, gh, clip) else {
        return;
    };
    let (sr, sg, sb, sa) = (to_u8(sr), to_u8(sg), to_u8(sb), to_u8(sa));
    let left = (x0 - gx) as usize;
    let width = (x1 - x0) as usize;
    for y in y0..y1 {
        let row = (y - gy) as usize * gw;
        let dst_start = (y as usize * buf_w + x0 as usize) * 4;
        let cov_row = &coverage[row + left..row + left + width];
        let dst_row = &mut buf[dst_start..dst_start + width * 4];
        for (px, &cov) in dst_row.chunks_exact_mut(4).zip(cov_row) {
            if cov == 0 {
                continue;
            }
            let cov = u32::from(cov);
            let a_s = div255(sa * cov);
            let inv = 255 - a_s;
            px[0] = (div255(sr * cov) + div255(u32::from(px[0]) * inv)) as u8;
            px[1] = (div255(sg * cov) + div255(u32::from(px[1]) * inv)) as u8;
            px[2] = (div255(sb * cov) + div255(u32::from(px[2]) * inv)) as u8;
            px[3] = (a_s + div255(u32::from(px[3]) * inv)) as u8;
        }
    }
}

/// Applies a color bitmap (premultiplied RGBA) to a premultiplied buffer.
#[allow(clippy::too_many_arguments)]
pub(crate) fn blend_color_glyph(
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
    let Some((x0, y0, x1, y1)) = glyph_bounds(buf_w, buf_h, gx, gy, gw, gh, clip) else {
        return;
    };
    let alpha = to_u8(alpha);
    if alpha == 0 {
        return;
    }
    let left = (x0 - gx) as usize;
    let width = (x1 - x0) as usize;
    for y in y0..y1 {
        let row = (y - gy) as usize * gw;
        let src_start = (row + left) * 4;
        let src_row = &rgba[src_start..src_start + width * 4];
        let dst_start = (y as usize * buf_w + x0 as usize) * 4;
        let dst_row = &mut buf[dst_start..dst_start + width * 4];
        for (px, src) in dst_row.chunks_exact_mut(4).zip(src_row.chunks_exact(4)) {
            if src[3] == 0 {
                continue;
            }
            let a_s = div255(u32::from(src[3]) * alpha);
            let inv = 255 - a_s;
            px[0] = (div255(u32::from(src[0]) * alpha) + div255(u32::from(px[0]) * inv)) as u8;
            px[1] = (div255(u32::from(src[1]) * alpha) + div255(u32::from(px[1]) * inv)) as u8;
            px[2] = (div255(u32::from(src[2]) * alpha) + div255(u32::from(px[2]) * inv)) as u8;
            px[3] = (a_s + div255(u32::from(px[3]) * inv)) as u8;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::text::REGULAR_CANDIDATES;
    use luna_text::FontFace;
    use std::path::Path;

    #[test]
    fn glyph_has_coverage_and_advance() {
        let Some(path) = REGULAR_CANDIDATES
            .iter()
            .map(Path::new)
            .find(|path| path.exists())
        else {
            return;
        };
        let Some(face) = FontFace::from_file(path) else {
            return;
        };
        let Some(rasterizer) = GlyphRasterizer::open_shared(face.bytes().clone()) else {
            return;
        };
        let glyph = rasterizer.raster('A', 14.0).expect("glif 'A'");
        assert!(glyph.width > 0 && glyph.height > 0);
        assert_eq!(glyph.coverage.len(), glyph.width * glyph.height);
        assert!(glyph.coverage.iter().any(|c| *c > 0));
        assert!(glyph.advance > 0.0);
    }

    /// Hinting must actually reduce the number of halftones on stroke edges.
    ///
    /// `fontdue` (and FreeType without hinting) leave 2–3 px of gray at the sides of
    /// vertical strokes; `FT_LOAD_TARGET_LIGHT` snaps them to the pixel grid.
    #[test]
    fn hinting_reduces_half_tone_pixels() {
        let Some(path) = REGULAR_CANDIDATES
            .iter()
            .map(Path::new)
            .find(|path| path.exists())
        else {
            return;
        };
        let Some(mut ft) = FtFace::open(path) else {
            // Brak libfreetype na tej maszynie — test nie ma czego sprawdzać.
            return;
        };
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
