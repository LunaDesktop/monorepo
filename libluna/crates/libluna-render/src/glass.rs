//! Glassmorphism backdrop shared by every libLuna window.
//!
//! When the active theme sets `effects.glass`, a soft aurora glow is drawn over the
//! window background so translucent surfaces (`card_bg`, `sidebar_bg`, `headerbar_bg`
//! with alpha) have something to show through.
//!
//! The glow used to be emitted as 60 huge translucent circles per frame (5 blobs ×
//! 12 layers). That is cheap on paper but very expensive to rasterize: on the CPU
//! backend it is ~60 full-screen antialiased fills per frame, and on the GPU it is
//! ~60 full-screen blended quads. Instead we render the same layered blobs **once**
//! into a small premultiplied image (cached per theme + quantized aspect) and draw it
//! as a single textured quad. Bilinear upscaling keeps the soft gradient smooth.

use std::collections::HashMap;
use std::sync::{Arc, Mutex, OnceLock};

use libluna_core::style::Appearance;
use libluna_core::{Color, Rect, Theme};

use crate::scene::{DrawCommand, ImageData};

/// Cache key: only values that change the generated backdrop.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
struct BackdropKey {
    width: u32,
    height: u32,
    dark: bool,
    accent: [u8; 4],
    glass_bits: u32,
}

static BACKDROPS: OnceLock<Mutex<HashMap<BackdropKey, Arc<ImageData>>>> = OnceLock::new();

/// Commands that draw the soft aurora backdrop over `rect`.
pub fn backdrop_commands(rect: Rect, theme: &Theme) -> Vec<DrawCommand> {
    let strength = theme.glass.clamp(0.0, 1.0);
    if strength <= 0.01 || rect.width() <= 0.0 || rect.height() <= 0.0 {
        return Vec::new();
    }
    vec![DrawCommand::Image {
        rect,
        data: backdrop_image(rect.width(), rect.height(), theme),
    }]
}

/// Quantizes the raster size so resizing the window does not create an unbounded
/// number of cache entries while still preserving the aspect ratio closely.
fn image_size(width: f64, height: f64) -> (u32, u32) {
    const MAX_DIM: f64 = 192.0;
    const STEP: f64 = 8.0;
    let scale = (MAX_DIM / width.max(height)).min(1.0);
    let quant = |value: f64| -> u32 {
        (((value * scale / STEP).round() as u32) * STEP as u32).clamp(24, 256)
    };
    (quant(width), quant(height))
}

fn backdrop_image(width: f64, height: f64, theme: &Theme) -> Arc<ImageData> {
    let (iw, ih) = image_size(width, height);
    let key = BackdropKey {
        width: iw,
        height: ih,
        dark: theme.appearance == Appearance::Dark,
        accent: theme.colors.accent.to_rgba8(),
        glass_bits: theme.glass.to_bits(),
    };
    let cache = BACKDROPS.get_or_init(Default::default);
    if let Ok(cache) = cache.lock() {
        if let Some(hit) = cache.get(&key) {
            return Arc::clone(hit);
        }
    }
    let image = Arc::new(render_backdrop(iw, ih, theme));
    if let Ok(mut cache) = cache.lock() {
        // Never evict entries blindly: the GPU texture cache is keyed by `Arc` pointer,
        // and keeping the images alive guarantees an address can never be reused for
        // different pixels. The key is quantized and bounded by theme × aspect ratio.
        cache.insert(key, Arc::clone(&image));
    }
    image
}

fn render_backdrop(width: u32, height: u32, theme: &Theme) -> ImageData {
    let strength = theme.glass.clamp(0.0, 1.0);
    let accent = theme.colors.accent;
    let dark = theme.appearance == Appearance::Dark;
    let base_alpha = if dark { 0.040 } else { 0.055 } * strength;
    let violet = Color::from_rgba8(0x7a, 0x5c, 0xf0, 0xff);
    let blue = Color::from_rgba8(0x2e, 0x82, 0xd8, 0xff);
    let warm = Color::from_rgba8(0x3c, 0xc9, 0xa0, 0xff);
    let soft = if dark {
        accent.lerp(Color::WHITE, 0.28)
    } else {
        accent.lerp(Color::WHITE, 0.38)
    };
    let blobs = [
        (0.12, 0.06, 0.48, accent),
        (0.88, 0.16, 0.42, soft),
        (0.76, 0.90, 0.50, accent.lerp(violet, 0.55)),
        (0.04, 0.84, 0.38, accent.lerp(blue, 0.55)),
        (0.46, 0.42, 0.30, accent.lerp(warm, 0.45)),
    ];

    const LAYERS: usize = 12;
    struct Layer {
        radius_sq: f32,
        alpha: f32,
    }
    let mut prepared: Vec<Vec<Layer>> = Vec::with_capacity(blobs.len());
    for (_, _, fr, _) in blobs {
        let radius = width.max(height) as f32 * fr as f32;
        let mut layers = Vec::with_capacity(LAYERS);
        for step in (0..LAYERS).rev() {
            let t = step as f32 / (LAYERS - 1) as f32;
            let r = radius * (0.34 + 0.66 * t);
            layers.push(Layer {
                radius_sq: r * r,
                alpha: base_alpha * (1.0 - 0.50 * t),
            });
        }
        prepared.push(layers);
    }

    let mut rgba = vec![0u8; (width as usize * height as usize * 4) as usize];
    for y in 0..height {
        for x in 0..width {
            let px = (x as f32 + 0.5) / width as f32;
            let py = (y as f32 + 0.5) / height as f32;
            let mut pr = 0.0f32;
            let mut pg = 0.0f32;
            let mut pb = 0.0f32;
            let mut pa = 0.0f32;
            for ((fx, fy, _, color), layers) in blobs.iter().zip(prepared.iter()) {
                let dx = (px - *fx as f32) * width as f32;
                let dy = (py - *fy as f32) * height as f32;
                let dist_sq = dx * dx + dy * dy;
                let base_a = color.a;
                for layer in layers {
                    if dist_sq > layer.radius_sq {
                        continue;
                    }
                    let a = layer.alpha * base_a;
                    let inv = 1.0 - a;
                    pr = color.r * a + pr * inv;
                    pg = color.g * a + pg * inv;
                    pb = color.b * a + pb * inv;
                    pa = a + pa * inv;
                }
            }
            if pa <= 0.0 {
                continue;
            }
            let a = pa.clamp(0.0, 1.0);
            let idx = ((y as usize * width as usize + x as usize) * 4) as usize;
            // Premultiplied RGBA8 expected by `ImageData` / renderers.
            rgba[idx] = (pr.clamp(0.0, a) * 255.0).round() as u8;
            rgba[idx + 1] = (pg.clamp(0.0, a) * 255.0).round() as u8;
            rgba[idx + 2] = (pb.clamp(0.0, a) * 255.0).round() as u8;
            rgba[idx + 3] = (a * 255.0).round() as u8;
        }
    }
    ImageData::new(width, height, rgba)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Scene;

    #[test]
    fn backdrop_commands_are_empty_without_glass() {
        let theme = Theme::dark();
        assert!(backdrop_commands(Rect::from_xywh(0.0, 0.0, 400.0, 300.0), &theme).is_empty());
    }

    #[test]
    fn backdrop_is_a_single_cached_image_command() {
        let mut theme = Theme::dark();
        theme.glass = 0.8;
        let rect = Rect::from_xywh(0.0, 0.0, 400.0, 300.0);
        let first = backdrop_commands(rect, &theme);
        let second = backdrop_commands(rect, &theme);
        assert_eq!(first.len(), 1);
        let (DrawCommand::Image { data: a, rect: ra }, DrawCommand::Image { data: b, .. }) =
            (&first[0], &second[0])
        else {
            panic!("backdrop powinien być obrazem");
        };
        assert_eq!(*ra, rect);
        assert!(Arc::ptr_eq(a, b), "ten sam motyw i rozmiar = cache");
        assert!(a.width > 0 && a.height > 0);
        assert_eq!(a.rgba.len(), (a.width * a.height * 4) as usize);
    }

    #[test]
    fn scene_backdrop_follows_background_and_is_idempotent() {
        let mut theme = Theme::dark();
        theme.glass = 0.8;
        let rect = Rect::from_xywh(0.0, 0.0, 400.0, 300.0);
        let mut scene = Scene::new();
        scene.fill_rect(rect, theme.colors.window_bg);
        scene.fill_rect(Rect::from_xywh(10.0, 10.0, 50.0, 20.0), Color::WHITE);
        let before = scene.commands().len();
        scene.apply_glass_backdrop(rect, &theme);
        let after = scene.commands().len();
        assert!(after > before);
        // Background fill stays first, aurora image comes next.
        assert!(matches!(
            scene.commands()[0],
            DrawCommand::FillRect { color, .. } if color == theme.colors.window_bg
        ));
        assert!(matches!(scene.commands()[1], DrawCommand::Image { .. }));
        // Second call in the same frame does nothing.
        scene.apply_glass_backdrop(rect, &theme);
        assert_eq!(scene.commands().len(), after);
        // Clearing resets the guard for the next frame.
        scene.clear();
        scene.fill_rect(rect, theme.colors.window_bg);
        scene.apply_glass_backdrop(rect, &theme);
        assert!(scene.commands().len() > 1);
    }
}
