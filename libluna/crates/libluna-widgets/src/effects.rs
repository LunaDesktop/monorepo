//! Shared soft visual effects.
//!
//! [`paint_soft_glow`] draws a soft radial glow. Drawing ten translucent circles per glow was
//! expensive (each circle is a large anti-aliased shape), so the same profile is rendered once
//! into a small image and reused as a single scaled `Image`. The cache is shared by all widgets
//! and applications using `libluna-widgets`.

use std::collections::HashMap;
use std::sync::{Arc, Mutex, OnceLock};

use libluna_core::{Color, Point, Rect};
use libluna_render::ImageData;

use crate::ctx::PaintCtx;

/// Pre-rendered glow profiles keyed by RGBA colour (alpha included).
static GLOWS: OnceLock<Mutex<HashMap<[u8; 4], Arc<ImageData>>>> = OnceLock::new();

/// Image for a soft glow of `color` at `alpha` (cached; the same colour returns the same `Arc`).
///
/// Returns `None` for a non-positive alpha. The image is a square gradient with transparent
/// corners; scale it to `2 * radius` around the glow centre.
pub fn soft_glow_image(color: Color, alpha: f32) -> Option<Arc<ImageData>> {
    if alpha <= 0.0 {
        return None;
    }
    let color = color.with_alpha(alpha.clamp(0.0, 1.0));
    let key = color.to_rgba8();
    let cache = GLOWS.get_or_init(Default::default);
    if let Ok(cache) = cache.lock() {
        if let Some(hit) = cache.get(&key) {
            return Some(Arc::clone(hit));
        }
    }
    const SIZE: u32 = 72;
    const LAYERS: usize = 10;
    let alpha = color.a;
    let mut rgba = vec![0u8; (SIZE * SIZE * 4) as usize];
    for y in 0..SIZE {
        for x in 0..SIZE {
            let px = (x as f32 + 0.5) / SIZE as f32 * 2.0 - 1.0;
            let py = (y as f32 + 0.5) / SIZE as f32 * 2.0 - 1.0;
            let dist = (px * px + py * py).sqrt();
            let mut pr = 0.0f32;
            let mut pg = 0.0f32;
            let mut pb = 0.0f32;
            let mut pa = 0.0f32;
            for step in (0..LAYERS).rev() {
                let t = step as f32 / (LAYERS - 1) as f32;
                let radius = 0.35 + 0.65 * t;
                if dist > radius {
                    continue;
                }
                let a = alpha * (1.0 - 0.5 * t);
                let inv = 1.0 - a;
                pr = color.r * a + pr * inv;
                pg = color.g * a + pg * inv;
                pb = color.b * a + pb * inv;
                pa = a + pa * inv;
            }
            if pa <= 0.0 {
                continue;
            }
            let a = pa.clamp(0.0, 1.0);
            let idx = (y as usize * SIZE as usize + x as usize) * 4;
            rgba[idx] = (pr.clamp(0.0, a) * 255.0).round() as u8;
            rgba[idx + 1] = (pg.clamp(0.0, a) * 255.0).round() as u8;
            rgba[idx + 2] = (pb.clamp(0.0, a) * 255.0).round() as u8;
            rgba[idx + 3] = (a * 255.0).round() as u8;
        }
    }
    let image = Arc::new(ImageData::new(SIZE, SIZE, rgba));
    if let Ok(mut cache) = cache.lock() {
        cache.insert(key, Arc::clone(&image));
    }
    Some(image)
}

/// Paints a cached soft radial glow centered at `center` with the given `radius`.
pub fn paint_soft_glow(ctx: &mut PaintCtx, center: Point, radius: f64, color: Color, alpha: f32) {
    if radius <= 0.0 || alpha <= 0.0 {
        return;
    }
    let Some(image) = soft_glow_image(color, alpha) else {
        return;
    };
    ctx.scene.image(
        Rect::from_xywh(
            center.x - radius,
            center.y - radius,
            radius * 2.0,
            radius * 2.0,
        ),
        image,
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn soft_glow_is_cached_as_a_single_image() {
        let color = Color::from_rgba8(0x35, 0x84, 0xe4, 0xff);
        let first = soft_glow_image(color, 0.10).expect("glow image");
        let second = soft_glow_image(color, 0.10).expect("glow image");
        assert!(Arc::ptr_eq(&first, &second));
        assert_eq!(first.rgba.len(), (first.width * first.height * 4) as usize);
    }

    #[test]
    fn non_positive_alpha_draws_nothing() {
        let color = Color::from_rgba8(0x35, 0x84, 0xe4, 0xff);
        assert!(soft_glow_image(color, 0.0).is_none());
        assert!(soft_glow_image(color, -0.5).is_none());
    }
}
