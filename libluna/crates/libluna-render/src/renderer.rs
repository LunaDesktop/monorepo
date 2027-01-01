//! Drawing backend contract.
//!
//! Widgets and the platform build [`Scene`] and do not know what rasterizes it.
//! Because of this, the same interface can be backed by:
//!
//! - [`SoftwareRenderer`](crate::SoftwareRenderer) — CPU (tiny-skia + fontdue),
//!   today's default backend, sending RGBA8888 to `wl_shm`,
//! - a future GPU backend (EGL/wgpu) — without changes in `libluna-widgets`.
//!
//! The contract is deliberately narrow: buffer size, scene drawing and access to
//! pixels/text. Everything GPU-specific (textures, dmabuf, synchronization)
//! stays on the implementation side.

use libluna_core::{Color, Rect};
use luna_text::TextLayout;

use crate::Scene;

/// Backend rasterizing the scene into a buffer ready for presentation.
pub trait Renderer {
    /// Short name for diagnostics (`cpu`, `gpu`…).
    fn name(&self) -> &'static str;

    /// Resizes the buffer (in physical pixels).
    fn resize(&mut self, width: u32, height: u32);

    fn width(&self) -> u32;

    fn height(&self) -> u32;

    /// Pixels in RGBA8888 order, `width * height * 4` bytes.
    fn data(&self) -> &[u8];

    /// Rasterizes the scene. `background` fills the whole surface before commands
    /// (for transparent surfaces, a color with alpha 0 is passed).
    fn draw(&mut self, scene: &Scene, scale: f64, background: Color);

    /// Like [`Renderer::draw`], but the caller knows in advance which area changed.
    ///
    /// The GPU backend reads only that rectangle from memory — pixels outside it remain
    /// from the previous frame, which is correct because nothing changed them. `None` =
    /// the whole surface. The default implementation ignores the hint (CPU already has
    /// the whole buffer in memory).
    fn draw_damage(&mut self, scene: &Scene, scale: f64, background: Color, damage: Option<Rect>) {
        let _ = damage;
        self.draw(scene, scale, background);
    }

    /// Rectangle (in physical pixels) read back from the GPU in the last frame.
    /// `None` = whole surface, `Some(Rect::ZERO)` = nothing was read.
    fn last_readback(&self) -> Option<Rect> {
        None
    }

    /// Whether this backend presents directly to a native window surface (e.g.
    /// `wl_egl_window` via `eglSwapBuffers`), bypassing `wl_shm` readback/copies.
    fn is_direct_present(&self) -> bool {
        false
    }

    /// Presents the last drawn frame directly on the native surface (zero-copy).
    ///
    /// Returns `true` when the frame was attached and committed directly on GPU
    /// (caller must skip `wl_shm` copy/commit); `false` for CPU/`wl_shm` backends.
    fn present_surface(&mut self, _damage: Option<crate::DamageRect>) -> bool {
        false
    }

    /// Encodes the current buffer to PNG (diagnostics, headless captures).
    fn encode_png(&self) -> Option<Vec<u8>>;

    /// Text layout contract used by the scene (`TextRun`) and platform frames.
    ///
    /// Widgets and the platform need only measurement/layout; glyph rasterization
    /// and backend-specific caches stay inside the renderer.
    fn text_layout(&self) -> &dyn TextLayout;

    /// Reloads fonts after `font.conf` changed (Settings → Appearance).
    ///
    /// The default is a no-op; backends with their own glyph cache must clear it.
    ///
    /// Reloads fonts after `font.conf` changed (Settings → Appearance). The
    /// default is a no-op; backends with glyph caches must clear them.
    fn reload_fonts(&mut self) {}
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::SoftwareRenderer;
    use libluna_core::{Color, Rect};

    #[test]
    fn software_renderer_is_an_object_safe_backend() {
        let mut renderer: Box<dyn Renderer> = Box::new(SoftwareRenderer::new(16, 8));
        assert_eq!(renderer.name(), "cpu");
        assert_eq!((renderer.width(), renderer.height()), (16, 8));

        let mut scene = Scene::new();
        scene.fill_rect(
            Rect::from_xywh(0.0, 0.0, 16.0, 8.0),
            Color::from_rgba8(0xff, 0x00, 0x00, 0xff),
        );
        renderer.draw(&scene, 1.0, Color::BLACK);

        assert_eq!(renderer.data().len(), 16 * 8 * 4);
        assert!(renderer.encode_png().is_some());
    }
}
