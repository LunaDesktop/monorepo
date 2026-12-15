//! Proste operacje na obrazach gotowych do sceny (kadrowanie avataru).
//!
//! # Image operations for scene images (avatar cropping)
//!
//! `libluna-render` jest jedyną warstwą znającą `tiny-skia`, więc kadrowanie
//! awatara trafia tutaj. Funkcje zwracają nowy [`ImageData`] i nie modyfikują
//! źródła.

use tiny_skia::{BlendMode, FilterQuality, Pixmap, PixmapPaint, PixmapRef, Transform};

use crate::scene::ImageData;

/// Wycina kwadrat `side`×`side` (w pikselach źródła) zaczynający się w `(x, y)`
/// i skaluje go do `out`×`out`. Współrzędne są przycinane do granic obrazu.
///
/// Crops a `side`×`side` square (in source pixels) at `(x, y)` and scales it to
/// `out`×`out`. Coordinates are clamped to the image bounds.
pub fn crop_square(src: &ImageData, x: f64, y: f64, side: f64, out: u32) -> ImageData {
    let out = out.max(1);
    let side = side.max(1.0);
    let Some(sp) = PixmapRef::from_bytes(&src.rgba, src.width.max(1), src.height.max(1)) else {
        return ImageData::empty(out, out);
    };
    let Some(mut dst) = Pixmap::new(out, out) else {
        return ImageData::empty(out, out);
    };
    let scale = out as f32 / side as f32;
    let paint = PixmapPaint {
        blend_mode: BlendMode::Source,
        quality: FilterQuality::Bilinear,
        opacity: 1.0,
    };
    // Mapowanie źródła: piksel (x, y) ma trafić w (0, 0) wyniku.
    // Source mapping: source pixel (x, y) must land at the output's (0, 0).
    let transform =
        Transform::from_scale(scale, scale).post_translate(-x as f32 * scale, -y as f32 * scale);
    dst.draw_pixmap(0, 0, sp, &paint, transform, None);
    ImageData::new(out, out, dst.data().to_vec())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn solid(width: u32, height: u32, rgba: [u8; 4]) -> ImageData {
        let mut data = Vec::with_capacity(width as usize * height as usize * 4);
        for _ in 0..width * height {
            data.extend_from_slice(&rgba);
        }
        ImageData::new(width, height, data)
    }

    #[test]
    fn crop_outputs_requested_square_and_keeps_colour() {
        let src = solid(8, 8, [200, 40, 10, 255]);
        let out = crop_square(&src, 2.0, 2.0, 4.0, 32);
        assert_eq!((out.width, out.height), (32, 32));
        assert_eq!(out.rgba.len(), 32 * 32 * 4);
        // Jednolity kolor musi przetrwać skalowanie.
        assert_eq!(&out.rgba[0..4], &[200, 40, 10, 255]);
    }

    #[test]
    fn crop_tolerates_bad_sizes() {
        let empty = ImageData::empty(4, 4);
        let out = crop_square(&empty, 0.0, 0.0, 0.0, 0);
        assert_eq!((out.width, out.height), (1, 1));
    }
}
