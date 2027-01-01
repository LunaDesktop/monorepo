//! Natywny dekoder GIF (GIF87a/GIF89a) — w tym animacje.
//!
//! Obsługuje globalną i lokalną paletę, LZW, przezroczystość, interlacing,
//! metody usuwania klatek (0–3), opóźnienia i pętlę `NETSCAPE2.0`.
//! Nie wymaga `ffmpeg` ani dodatkowych zależności — dzięki temu GIF-y działają
//! (i są animowane) także tam, gdzie ffmpeg nie jest zainstalowany albo nie startuje.
//!
//! Klatki są składane od razu w skali wyjściowej na płótnie o rozmiarze
//! docelowym, więc duża animacja nie trzyma w pamięci pełnowymiarowych klatek.

use std::sync::Arc;
use std::time::Duration;

use libluna_render::ImageData;

/// Maksymalna liczba klatek branych z jednego pliku.
pub const MAX_FRAMES: usize = 600;
/// Budżet pamięci na wszystkie klatki animacji (RGBA8).
pub const MEMORY_BUDGET: usize = 128 * 1024 * 1024;
/// Maksymalna liczba pikseli pojedynczej klatki źródłowej.
const MAX_FRAME_PIXELS: u64 = 64_000_000;
/// Maksymalna liczba pikseli ekranu logicznego (szerokość × wysokość).
const MAX_SCREEN_PIXELS: u64 = 64_000_000;

/// Jedna klatka animacji (pełny obraz po złożeniu, w skali wyjściowej).
#[derive(Debug, Clone)]
pub struct Frame {
    pub image: Arc<ImageData>,
    /// Czas wyświetlania klatki.
    pub delay: Duration,
}

/// Zdekodowana animacja GIF.
#[derive(Debug, Clone)]
pub struct Animation {
    pub width: u32,
    pub height: u32,
    pub frames: Vec<Frame>,
    /// `None` = pętla nieskończona; `Some(n)` = `n` dodatkowych powtórzeń po pierwszym odtworzeniu.
    pub repeats: Option<u32>,
}

/// Czy dane zaczynają się od nagłówka GIF (`GIF87a`/`GIF89a`).
pub fn is_gif(bytes: &[u8]) -> bool {
    bytes.starts_with(b"GIF87a") || bytes.starts_with(b"GIF89a")
}

/// Dekoduje GIF (także animowany) do klatek w skali ograniczonej przez
/// `max_side`, budżet pamięci `budget` bajtów i limit `frame_limit` klatek.
pub fn decode(bytes: &[u8], max_side: u32, budget: usize, frame_limit: usize) -> Option<Animation> {
    if !is_gif(bytes) {
        return None;
    }
    let frame_limit = frame_limit.max(1);
    let info = scan(bytes, frame_limit)?;
    let sw = f64::from(info.width);
    let sh = f64::from(info.height);
    let count = info.frames.max(1) as f64;
    let max_side = f64::from(max_side.max(1));

    // Skala: dłuższy bok nie przekracza `max_side` i wszystkie klatki mieszczą się w budżecie.
    let max_side_scale = (max_side / sw.max(sh)).min(1.0);
    let budget_scale = (budget as f64 / (4.0 * count * sw * sh)).sqrt();
    let mut scale = max_side_scale.min(budget_scale);
    // Nie zmniejszaj poniżej 32 px dłuższego boku (o ile nie ogranicza tego `max_side`).
    let min_scale = (32.0 / sw.max(sh)).min(max_side_scale);
    if scale < min_scale {
        scale = min_scale;
    }
    let ow = (sw * scale).floor().max(1.0) as u32;
    let oh = (sh * scale).floor().max(1.0) as u32;

    // Gdyby mimo wszystko klatki nie mieściły się w budżecie, obcinamy ich liczbę.
    let per_frame = (ow as usize) * (oh as usize) * 4;
    let budget_frames = (budget / per_frame.max(1)).max(1);
    let limit = info.frames.min(frame_limit).min(budget_frames);
    let frames = render(bytes, &info, ow, oh, limit)?;
    if frames.is_empty() {
        return None;
    }
    Some(Animation {
        width: ow,
        height: oh,
        frames,
        repeats: info.repeats,
    })
}

/// Dekoduje tylko pierwszą klatkę (miniatury, galeria — bez ładowania animacji).
pub fn decode_still(bytes: &[u8], max_side: u32) -> Option<ImageData> {
    let animation = decode(bytes, max_side, MEMORY_BUDGET, 1)?;
    let first = animation.frames.into_iter().next()?;
    Arc::try_unwrap(first.image).ok()
}

/// Kontrola graficzna poprzedzająca klatkę (blok 0x21 0xF9).
#[derive(Debug, Clone, Copy, Default)]
struct Control {
    delay_cs: u16,
    disposal: u8,
    transparent: Option<u8>,
}

struct Screen {
    width: u32,
    height: u32,
    global: Vec<[u8; 4]>,
}

struct Info {
    width: u32,
    height: u32,
    frames: usize,
    repeats: Option<u32>,
}

struct Reader<'a> {
    data: &'a [u8],
    pos: usize,
}

impl<'a> Reader<'a> {
    fn new(data: &'a [u8]) -> Self {
        Self { data, pos: 0 }
    }

    fn u8(&mut self) -> Option<u8> {
        let value = *self.data.get(self.pos)?;
        self.pos += 1;
        Some(value)
    }

    fn u16le(&mut self) -> Option<u16> {
        let lo = u16::from(self.u8()?);
        let hi = u16::from(self.u8()?);
        Some(lo | (hi << 8))
    }

    fn take(&mut self, len: usize) -> Option<&'a [u8]> {
        let end = self.pos.checked_add(len)?;
        let bytes = self.data.get(self.pos..end)?;
        self.pos = end;
        Some(bytes)
    }

    fn skip(&mut self, len: usize) -> Option<()> {
        self.take(len).map(|_| ())
    }

    fn color_table(&mut self, entries: usize) -> Option<Vec<[u8; 4]>> {
        let raw = self.take(entries.checked_mul(3)?)?;
        Some(
            raw.chunks_exact(3)
                .map(|c| [c[0], c[1], c[2], 0xff])
                .collect(),
        )
    }

    fn skip_sub_blocks(&mut self) -> Option<()> {
        loop {
            let len = usize::from(self.u8()?);
            if len == 0 {
                return Some(());
            }
            self.skip(len)?;
        }
    }

    fn read_sub_blocks(&mut self) -> Option<Vec<u8>> {
        let mut out = Vec::new();
        loop {
            let len = usize::from(self.u8()?);
            if len == 0 {
                return Some(out);
            }
            out.extend_from_slice(self.take(len)?);
        }
    }
}

fn read_screen(reader: &mut Reader) -> Option<Screen> {
    let magic = reader.take(6)?;
    if magic != b"GIF87a" && magic != b"GIF89a" {
        return None;
    }
    let width = u32::from(reader.u16le()?);
    let height = u32::from(reader.u16le()?);
    if width == 0 || height == 0 || u64::from(width) * u64::from(height) > MAX_SCREEN_PIXELS {
        return None;
    }
    let packed = reader.u8()?;
    let _background = reader.u8()?;
    let _aspect = reader.u8()?;
    let global = if packed & 0x80 != 0 {
        let entries = 1usize << ((packed & 0x07) + 1);
        reader.color_table(entries)?
    } else {
        Vec::new()
    };
    Some(Screen {
        width,
        height,
        global,
    })
}

/// Odczytuje blok rozszerzenia i zwraca (kontrola graficzna, pętla).
fn read_extension(
    reader: &mut Reader,
    control: &mut Control,
    repeats: &mut Option<u32>,
) -> Option<()> {
    let label = reader.u8()?;
    let size = usize::from(reader.u8()?);
    if size == 0 {
        return Some(());
    }
    match label {
        0xF9 => {
            if size == 4 {
                let packed = reader.u8()?;
                let delay_cs = reader.u16le()?;
                let transparent = reader.u8()?;
                *control = Control {
                    delay_cs,
                    disposal: (packed >> 2) & 0x07,
                    transparent: (packed & 0x01 != 0).then_some(transparent),
                };
                reader.skip_sub_blocks()?;
            } else {
                reader.skip(size)?;
                reader.skip_sub_blocks()?;
                *control = Control::default();
            }
        }
        0xFF => {
            let name = reader.take(size)?;
            let mut data = Vec::new();
            loop {
                let len = usize::from(reader.u8()?);
                if len == 0 {
                    break;
                }
                data.extend_from_slice(reader.take(len)?);
            }
            if (name == b"NETSCAPE2.0" || name == b"ANIMEXTS1.0") && data.len() >= 3 && data[0] == 1
            {
                let count = u32::from(u16::from_le_bytes([data[1], data[2]]));
                *repeats = if count == 0 { None } else { Some(count) };
            }
        }
        _ => {
            reader.skip(size)?;
            reader.skip_sub_blocks()?;
        }
    }
    Some(())
}

/// Pierwszy przebieg: liczba klatek, wymiary i pętla (bez dekodowania LZW).
fn scan(bytes: &[u8], frame_limit: usize) -> Option<Info> {
    let mut reader = Reader::new(bytes);
    let screen = read_screen(&mut reader)?;
    let mut control = Control::default();
    let mut repeats: Option<u32> = Some(0);
    let mut frames = 0usize;
    loop {
        match reader.u8()? {
            0x3B => break,
            0x21 => read_extension(&mut reader, &mut control, &mut repeats)?,
            0x2C => {
                let _left = reader.u16le()?;
                let _top = reader.u16le()?;
                let width = reader.u16le()?;
                let height = reader.u16le()?;
                let packed = reader.u8()?;
                if packed & 0x80 != 0 {
                    let entries = 1usize << ((packed & 0x07) + 1);
                    reader.skip(entries.checked_mul(3)?)?;
                }
                let _min_code = reader.u8()?;
                reader.skip_sub_blocks()?;
                if u64::from(width) * u64::from(height) > MAX_FRAME_PIXELS {
                    return None;
                }
                frames += 1;
                control = Control::default();
                if frames >= frame_limit {
                    break;
                }
            }
            _ => break,
        }
    }
    if frames == 0 {
        return None;
    }
    Some(Info {
        width: screen.width,
        height: screen.height,
        frames,
        repeats,
    })
}

/// Drugi przebieg: dekodowanie klatek i składanie ich na płótnie w skali wyjściowej.
fn render(bytes: &[u8], info: &Info, ow: u32, oh: u32, limit: usize) -> Option<Vec<Frame>> {
    let mut reader = Reader::new(bytes);
    let screen = read_screen(&mut reader)?;
    let sx = f64::from(ow) / f64::from(screen.width);
    let sy = f64::from(oh) / f64::from(screen.height);
    let mut canvas = vec![0u8; ow as usize * oh as usize * 4];
    let mut saved: Vec<u8> = Vec::new();
    let mut control = Control::default();
    let mut repeats: Option<u32> = Some(0);
    let mut frames: Vec<Frame> = Vec::with_capacity(limit.min(info.frames));
    loop {
        let Some(block) = reader.u8() else {
            // Ucięty plik: zwracamy klatki, które udało się złożyć.
            break;
        };
        match block {
            0x3B => break,
            0x21 => read_extension(&mut reader, &mut control, &mut repeats)?,
            0x2C => {
                let left = u32::from(reader.u16le()?);
                let top = u32::from(reader.u16le()?);
                let width = usize::from(reader.u16le()?);
                let height = usize::from(reader.u16le()?);
                let packed = reader.u8()?;
                let interlaced = packed & 0x40 != 0;
                let palette = if packed & 0x80 != 0 {
                    let entries = 1usize << ((packed & 0x07) + 1);
                    reader.color_table(entries)?
                } else {
                    screen.global.clone()
                };
                let min_code = reader.u8()?;
                let data = reader.read_sub_blocks()?;
                let pixels = width.saturating_mul(height);
                if pixels == 0 || pixels as u64 > MAX_FRAME_PIXELS {
                    return None;
                }
                let mut indices = lzw_decode(min_code, &data, pixels);
                indices.resize(pixels, 0);
                if interlaced {
                    indices = deinterlace(&indices, width, height);
                }

                // Prostopadłościan klatki w pikselach wyjściowych.
                let x0 = (f64::from(left) * sx).round().clamp(0.0, f64::from(ow)) as usize;
                let y0 = (f64::from(top) * sy).round().clamp(0.0, f64::from(oh)) as usize;
                let x1 = (f64::from(left + width as u32) * sx)
                    .round()
                    .clamp(0.0, f64::from(ow)) as usize;
                let y1 = (f64::from(top + height as u32) * sy)
                    .round()
                    .clamp(0.0, f64::from(oh)) as usize;

                if control.disposal == 3 {
                    saved.clear();
                    saved.extend_from_slice(&canvas);
                }

                for y in y0..y1 {
                    let src_y = (((y as f64 + 0.5) / sy) - f64::from(top))
                        .floor()
                        .clamp(0.0, height as f64 - 1.0) as usize;
                    for x in x0..x1 {
                        let src_x = (((x as f64 + 0.5) / sx) - f64::from(left))
                            .floor()
                            .clamp(0.0, width as f64 - 1.0)
                            as usize;
                        let index = indices[src_y * width + src_x];
                        if control.transparent == Some(index) {
                            continue;
                        }
                        let color = palette
                            .get(usize::from(index))
                            .copied()
                            .unwrap_or([0, 0, 0, 0xff]);
                        let dst = (y * ow as usize + x) * 4;
                        canvas[dst..dst + 4].copy_from_slice(&color);
                    }
                }

                let opaque = canvas.chunks_exact(4).all(|px| px[3] == 255);
                let image = ImageData::new(ow, oh, canvas.clone()).with_opaque(opaque);
                frames.push(Frame {
                    image: Arc::new(image),
                    delay: frame_delay(control.delay_cs),
                });

                match control.disposal {
                    2 => {
                        for y in y0..y1 {
                            let start = (y * ow as usize + x0) * 4;
                            let end = (y * ow as usize + x1) * 4;
                            canvas[start..end].fill(0);
                        }
                    }
                    3 => {
                        if saved.len() == canvas.len() {
                            canvas.copy_from_slice(&saved);
                        }
                    }
                    _ => {}
                }
                control = Control::default();
                if frames.len() >= limit {
                    break;
                }
            }
            _ => break,
        }
    }
    Some(frames)
}

/// Opóźnienie klatki w milisekundach; 0 i 1 cs traktujemy jak 100 ms (jak przeglądarki).
fn frame_delay(centiseconds: u16) -> Duration {
    let ms = if centiseconds < 2 {
        100
    } else {
        u64::from(centiseconds) * 10
    };
    Duration::from_millis(ms)
}

/// Rozplątuje klatkę zapisaną z przeplotem (interlaced).
fn deinterlace(indices: &[u8], width: usize, height: usize) -> Vec<u8> {
    let mut out = vec![0u8; width.saturating_mul(height)];
    let mut src_row = 0usize;
    for (start, step) in [(0usize, 8usize), (4, 8), (2, 4), (1, 2)] {
        let mut row = start;
        while row < height && src_row < height {
            let src = src_row * width;
            let dst = row * width;
            if src + width <= indices.len() && dst + width <= out.len() {
                out[dst..dst + width].copy_from_slice(&indices[src..src + width]);
            }
            src_row += 1;
            row += step;
        }
    }
    out
}

/// Dekoder LZW wariantu GIF (kody LSB-first, rozmiar kodu rośnie jak w `weezl`/giflib).
fn lzw_decode(min_code: u8, data: &[u8], max_out: usize) -> Vec<u8> {
    let min_code = min_code.clamp(2, 8);
    let clear = 1u16 << min_code;
    let end = clear + 1;
    let mut prefix = vec![0u16; 4096];
    let mut suffix = vec![0u8; 4096];
    let mut first = vec![0u8; 4096];
    for i in 0..usize::from(clear) {
        suffix[i] = i as u8;
        first[i] = i as u8;
    }
    let mut out: Vec<u8> = Vec::new();
    let mut stack: Vec<u8> = Vec::with_capacity(4096);
    let mut code_size = min_code + 1;
    let mut next_code = clear + 2;
    let mut prev: Option<u16> = None;
    let mut bit = 0usize;
    let total_bits = data.len() * 8;
    while bit + usize::from(code_size) <= total_bits {
        let mut code = 0u32;
        for i in 0..usize::from(code_size) {
            let pos = bit + i;
            code |= u32::from((data[pos / 8] >> (pos % 8)) & 1) << i;
        }
        bit += usize::from(code_size);
        let code = code as u16;

        if code == clear {
            code_size = min_code + 1;
            next_code = clear + 2;
            prev = None;
            continue;
        }
        if code == end {
            break;
        }

        stack.clear();
        let mut extra: Option<u8> = None;
        let mut current = code;
        if code < next_code {
            // zwykły kod
        } else if code == next_code {
            let Some(prev_code) = prev else { break };
            extra = Some(first[usize::from(prev_code)]);
            current = prev_code;
        } else {
            break;
        }
        let mut guard = 0usize;
        loop {
            stack.push(suffix[usize::from(current)]);
            guard += 1;
            if current < clear || guard > 4096 {
                break;
            }
            current = prefix[usize::from(current)];
        }
        for &byte in stack.iter().rev() {
            if out.len() >= max_out {
                return out;
            }
            out.push(byte);
        }
        if let Some(byte) = extra {
            if out.len() >= max_out {
                return out;
            }
            out.push(byte);
        }

        if let Some(prev_code) = prev {
            if usize::from(next_code) < 4096 {
                let code_first = if code == next_code {
                    first[usize::from(prev_code)]
                } else {
                    first[usize::from(code)]
                };
                prefix[usize::from(next_code)] = prev_code;
                suffix[usize::from(next_code)] = code_first;
                first[usize::from(next_code)] = first[usize::from(prev_code)];
                if next_code >= (1u16 << code_size) - 1 && code_size < 12 {
                    code_size += 1;
                }
                next_code += 1;
            }
        }
        prev = Some(code);
    }
    out
}

/// 6×4, dwie klatki, paleta 4 kolorów, przezroczysty indeks 0, pętla nieskończona.
/// Wspólny materiał dla testów dekodera GIF.
#[cfg(test)]
pub(crate) const TEST_TWO_FRAMES: &[u8] = &[
    0x47, 0x49, 0x46, 0x38, 0x39, 0x61, 0x06, 0x00, 0x04, 0x00, 0x81, 0x00, 0x00, 0xff, 0x00, 0x00,
    0x00, 0xff, 0x00, 0x00, 0x00, 0xff, 0x00, 0x00, 0x00, 0x21, 0xff, 0x0b, 0x4e, 0x45, 0x54, 0x53,
    0x43, 0x41, 0x50, 0x45, 0x32, 0x2e, 0x30, 0x03, 0x01, 0x00, 0x00, 0x00, 0x21, 0xf9, 0x04, 0x09,
    0x0c, 0x00, 0x00, 0x00, 0x2c, 0x00, 0x00, 0x00, 0x00, 0x06, 0x00, 0x04, 0x00, 0x00, 0x08, 0x11,
    0x00, 0x01, 0x04, 0x10, 0x20, 0x50, 0xc0, 0xc0, 0x82, 0x00, 0x08, 0x1e, 0x0c, 0x80, 0x70, 0x60,
    0x40, 0x00, 0x21, 0xf9, 0x04, 0x09, 0x19, 0x00, 0x00, 0x00, 0x2c, 0x00, 0x00, 0x00, 0x00, 0x06,
    0x00, 0x04, 0x00, 0x81, 0xff, 0x00, 0x00, 0x00, 0xff, 0x00, 0x00, 0x00, 0xff, 0xff, 0xff, 0xff,
    0x08, 0x14, 0x00, 0x01, 0x04, 0x10, 0x20, 0x50, 0xc0, 0xc0, 0x01, 0x08, 0x01, 0x10, 0x14, 0xc0,
    0x30, 0x40, 0xc1, 0x82, 0x01, 0x01, 0x00, 0x3b,
];

#[cfg(test)]
mod tests {
    use super::*;

    use super::TEST_TWO_FRAMES as TWO_FRAMES;

    #[test]
    fn detects_gif_magic() {
        assert!(is_gif(TWO_FRAMES));
        assert!(!is_gif(b"\x89PNG\r\n\x1a\n"));
        assert!(!is_gif(b""));
    }

    #[test]
    fn decodes_two_frames_with_delays_and_loop() {
        let anim = decode(TWO_FRAMES, 64, MEMORY_BUDGET, MAX_FRAMES).expect("GIF");
        assert_eq!((anim.width, anim.height), (6, 4));
        assert_eq!(anim.frames.len(), 2);
        assert_eq!(anim.repeats, None, "NETSCAPE loop=0 to pętla nieskończona");
        assert_eq!(anim.frames[0].delay, Duration::from_millis(120));
        assert_eq!(anim.frames[1].delay, Duration::from_millis(250));

        // Klatka 0: indeks 0 jest przezroczysty, 1 = zielony, 2 = niebieski.
        let f0 = &anim.frames[0].image;
        assert_eq!((f0.width, f0.height), (6, 4));
        let pixel = |image: &ImageData, x: usize, y: usize| {
            let i = (y * image.width as usize + x) * 4;
            [
                image.rgba[i],
                image.rgba[i + 1],
                image.rgba[i + 2],
                image.rgba[i + 3],
            ]
        };
        assert_eq!(pixel(f0, 0, 0), [0, 0, 0, 0]);
        assert_eq!(pixel(f0, 1, 0), [0, 255, 0, 255]);
        assert_eq!(pixel(f0, 2, 0), [0, 0, 255, 255]);

        // Klatka 1 nadpisuje środek (x 2..5, y 1..3) białym/niebieskim.
        let f1 = &anim.frames[1].image;
        assert_eq!(pixel(f1, 2, 1), [255, 255, 255, 255]);
        assert_eq!(pixel(f1, 2, 2), [0, 0, 255, 255]);
        // Poza zmienionym prostokątem zostaje poprzednia klatka.
        assert_eq!(pixel(f1, 1, 0), [0, 255, 0, 255]);
    }

    #[test]
    fn decodes_only_first_frame_when_limited() {
        let anim = decode(TWO_FRAMES, 64, MEMORY_BUDGET, 1).expect("GIF");
        assert_eq!(anim.frames.len(), 1);
    }

    #[test]
    fn scales_to_max_side_and_budget() {
        let small = decode(TWO_FRAMES, 3, MEMORY_BUDGET, MAX_FRAMES).expect("GIF");
        assert_eq!((small.width, small.height), (3, 2));
        assert_eq!(
            (small.frames[0].image.width, small.frames[0].image.height),
            (3, 2)
        );
        // Bardzo mały budżet ogranicza liczbę klatek (ale zostaje przynajmniej jedna).
        let tiny = decode(TWO_FRAMES, 64, 400, MAX_FRAMES).expect("GIF");
        assert!(!tiny.frames.is_empty());
    }

    #[test]
    fn rejects_other_data_and_truncated_files() {
        assert!(decode(b"to nie jest gif", 64, MEMORY_BUDGET, MAX_FRAMES).is_none());
        assert!(decode(&TWO_FRAMES[..12], 64, MEMORY_BUDGET, MAX_FRAMES).is_none());
        // Ucięta klatka wciąż powinna dać część obrazu (bez paniki).
        let cut = decode(
            &TWO_FRAMES[..TWO_FRAMES.len() - 20],
            64,
            MEMORY_BUDGET,
            MAX_FRAMES,
        );
        assert!(cut.map_or(true, |anim| anim.frames.len() == 1));
    }

    #[test]
    fn lzw_handles_the_kwkwk_case_and_clear() {
        // min_code_size = 2 → clear = 4, end = 5, kody 3-bitowe (LSB-first).
        // 4 (clear), 0, 6 (== next_code → „0” + „0”), 4 (clear), 1, 5 (end).
        let codes = [4u32, 0, 6, 4, 1, 5];
        let mut bytes = Vec::new();
        let mut acc = 0u32;
        let mut bits = 0u32;
        for code in codes {
            acc |= code << bits;
            bits += 3;
            while bits >= 8 {
                bytes.push((acc & 0xff) as u8);
                acc >>= 8;
                bits -= 8;
            }
        }
        if bits > 0 {
            bytes.push((acc & 0xff) as u8);
        }
        let out = lzw_decode(2, &bytes, 64);
        assert_eq!(out, vec![0, 0, 0, 1]);
    }

    #[test]
    fn deinterlace_restores_row_order() {
        // 2×5 klatka z przeplotem: wiersze transmitowane jako 0, 4, 2, 1, 3.
        let rows = [0u8, 4, 2, 1, 3];
        let mut indices = Vec::new();
        for row in rows {
            indices.extend_from_slice(&[row, row]);
        }
        let out = deinterlace(&indices, 2, 5);
        let expected: Vec<u8> = (0..5u8).flat_map(|r| [r, r]).collect();
        assert_eq!(out, expected);
    }
}
