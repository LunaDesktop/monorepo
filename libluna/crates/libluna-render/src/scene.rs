//! Scene graph — description of what is to be drawn, in logical pixels.
//!
//! The scene is backend-independent: widgets build it, and [`crate::SoftwareRenderer`]
//! (or a future GPU backend) rasterizes it.

use libluna_core::style::weight;
use libluna_core::{Color, Point, Rect};
use std::os::fd::{AsRawFd, OwnedFd};
use std::sync::Arc;

use luna_text::TextLayout;

/// Ready-made image (premultiplied RGBA8) — e.g. a composed window buffer from `wl_shm`.
#[derive(Debug, Clone, PartialEq)]
pub struct ImageData {
    pub width: u32,
    pub height: u32,
    /// Premultiplied RGBA8 pixels, exactly `width * height * 4` bytes.
    pub rgba: Vec<u8>,
    /// Whether the image is **sparse** (many fully transparent pixels).
    /// The renderer then uses blitting that skips `alpha == 0` instead of
    /// blending the entire rectangle — panels and popups have >50% empty pixels.
    pub sparse: bool,
    /// Whether the image is **fully opaque** (every pixel has `alpha == 255`).
    /// The renderer can then copy rows instead of blending pixel by pixel.
    /// Set by the compositor for `Xrgb8888`/`Xbgr8888` buffers.
    pub opaque: bool,
    /// **Nearest-neighbor** scaling instead of bilinear.
    ///
    /// For video frames played in real time, bilinear interpolation
    /// can eat most of the frame budget; slightly sharper edges are
    /// a better tradeoff than 18 instead of 30 fps.
    pub nearest: bool,
}

impl ImageData {
    pub fn new(width: u32, height: u32, rgba: Vec<u8>) -> Self {
        Self {
            width,
            height,
            rgba,
            sparse: false,
            opaque: false,
            nearest: false,
        }
    }

    /// Marks the image as sparse (see [`ImageData::sparse`]).
    pub fn with_sparse(mut self, sparse: bool) -> Self {
        self.sparse = sparse;
        self
    }

    /// Marks the image as fully opaque (see [`ImageData::opaque`]).
    pub fn with_opaque(mut self, opaque: bool) -> Self {
        self.opaque = opaque;
        self
    }

    /// Nearest-neighbor scaling (see [`ImageData::nearest`]).
    pub fn with_nearest(mut self, nearest: bool) -> Self {
        self.nearest = nearest;
        self
    }

    /// Empty (transparent) image of the given size.
    pub fn empty(width: u32, height: u32) -> Self {
        Self {
            width,
            height,
            rgba: vec![0; width as usize * height as usize * 4],
            sparse: true,
            opaque: false,
            nearest: false,
        }
    }
}

/// A single text fragment to draw.
#[derive(Debug, Clone, PartialEq)]
pub struct TextRun {
    /// Top-left corner of the text area; `origin.y` is the baseline of the first line.
    pub origin: Point,
    pub text: String,
    /// Font size in logical pixels.
    pub size: f64,
    /// Weight (see [`libluna_core::style::weight`]).
    pub weight: u16,
    /// Slanted variant (italic/oblique).
    pub italic: bool,
    pub color: Color,
}

impl TextRun {
    pub fn new(origin: Point, text: impl Into<String>, size: f64) -> Self {
        Self {
            origin,
            text: text.into(),
            size,
            weight: weight::NORMAL,
            italic: false,
            color: Color::BLACK,
        }
    }

    pub fn with_color(mut self, color: Color) -> Self {
        self.color = color;
        self
    }

    pub fn with_weight(mut self, weight: u16) -> Self {
        self.weight = weight;
        self
    }

    pub fn with_italic(mut self, italic: bool) -> Self {
        self.italic = italic;
        self
    }
}

/// A single plane of a `dmabuf` buffer (GPU client).
///
/// The descriptor is kept with the image so that EGL import can happen
/// lazily (on first draw) and so that the memory lives until the end of the buffer.
pub struct DmabufPlane {
    pub fd: OwnedFd,
    pub offset: u32,
    pub stride: u32,
}

impl std::fmt::Debug for DmabufPlane {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("DmabufPlane")
            .field("fd", &self.fd.as_raw_fd())
            .field("offset", &self.offset)
            .field("stride", &self.stride)
            .finish()
    }
}

impl PartialEq for DmabufPlane {
    fn eq(&self, other: &Self) -> bool {
        self.fd.as_raw_fd() == other.fd.as_raw_fd()
            && self.offset == other.offset
            && self.stride == other.stride
    }
}

/// Client (GPU) `dmabuf` buffer — import is done by the backend\.
///
/// The scene only describes the buffer; `GpuRenderer` creates an `EGLImage` from it on
/// first use. `SoftwareRenderer` cannot read it and draws
/// a placeholder rectangle (such a buffer should not appear without a GPU, because
/// Selene advertises `zwp_linux_dmabuf_v1` only when the GPU backend is enabled).
pub struct DmabufImage {
    pub width: u32,
    pub height: u32,
    /// `DRM_FORMAT_*` code (little-endian fourcc), e.g. `ARGB8888`.
    pub format: u32,
    /// Layout modifier (`DRM_FORMAT_MOD_*`); `u64::MAX` = unknown/invalid.
    pub modifier: u64,
    pub planes: Vec<DmabufPlane>,
}

impl std::fmt::Debug for DmabufImage {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("DmabufImage")
            .field("width", &self.width)
            .field("height", &self.height)
            .field("format", &format!("0x{:08x}", self.format))
            .field("modifier", &format!("0x{:016x}", self.modifier))
            .field("planes", &self.planes)
            .finish()
    }
}

impl PartialEq for DmabufImage {
    fn eq(&self, other: &Self) -> bool {
        self.width == other.width
            && self.height == other.height
            && self.format == other.format
            && self.modifier == other.modifier
            && self.planes == other.planes
    }
}

/// Drawing command.
#[derive(Debug, Clone, PartialEq)]
pub enum DrawCommand {
    /// Filled rectangle.
    FillRect { rect: Rect, color: Color },
    /// Filled rectangle with rounded corners.
    FillRoundedRect {
        rect: Rect,
        radius: f64,
        color: Color,
    },
    /// Rounded rectangle border (line of the given thickness).
    StrokeRoundedRect {
        rect: Rect,
        radius: f64,
        width: f64,
        color: Color,
    },
    /// Line segment of the given thickness (with rounded caps).
    StrokeLine {
        from: Point,
        to: Point,
        width: f64,
        color: Color,
    },
    /// Filled circle.
    FillCircle {
        center: Point,
        radius: f64,
        color: Color,
    },
    /// Circle outline (line of the given thickness).
    StrokeCircle {
        center: Point,
        radius: f64,
        width: f64,
        color: Color,
    },
    /// Polyline (open; repeat the first point to close the contour).
    StrokePolyline {
        points: Vec<Point>,
        width: f64,
        color: Color,
    },
    /// Filled polygon (closed automatically).
    FillPolygon { points: Vec<Point>, color: Color },
    /// Restricts subsequent commands to a rectangle (cumulative).
    PushClip { rect: Rect },
    /// Restricts subsequent commands to a **rounded** rectangle (cumulatively).
    PushClipRounded { rect: Rect, radius: f64 },
    /// Removes the last restriction.
    PopClip,
    /// Text.
    Text(TextRun),
    /// Image (e.g. a window buffer) fitted into the target rectangle.
    Image { rect: Rect, data: Arc<ImageData> },
    /// GPU client `dmabuf` buffer; import is performed by the backend.
    ImageDmabuf { rect: Rect, data: Arc<DmabufImage> },
    /// Desktop background: a fullscreen, **opaque** image. The renderer copies pixels
    /// directly — blending 2 million pixels per frame cost ~10 ms at 1080p.
    Background { data: Arc<ImageData> },
}

/// Ordered list of drawing commands.
#[derive(Debug, Clone, Default)]
pub struct Scene {
    commands: Vec<DrawCommand>,
    /// Whether the glass backdrop was already applied in this frame (idempotent).
    glass_backdrop: bool,
}

impl Scene {
    pub fn new() -> Self {
        Self {
            commands: Vec::new(),
            glass_backdrop: false,
        }
    }

    /// Clears the scene for reuse (without freeing memory).
    pub fn clear(&mut self) {
        self.commands.clear();
        self.glass_backdrop = false;
    }

    /// Adds the soft glass backdrop (theme `effects.glass`) under the window content.
    ///
    /// The first full-window fill in the current theme's `window_bg` colour is replaced
    /// by the background colour followed by the aurora glow, so opaque window fills do not
    /// cover it. Safe to call more than once per frame; when the theme has no glass effect
    /// (or the backdrop was already applied) it does nothing.
    pub fn apply_glass_backdrop(&mut self, rect: Rect, theme: &libluna_core::Theme) {
        if self.glass_backdrop || theme.glass <= 0.01 {
            return;
        }
        let commands = crate::glass::backdrop_commands(rect, theme);
        if commands.is_empty() {
            return;
        }
        self.glass_backdrop = true;
        let covers = |r: Rect| {
            r.x() <= rect.x() + 0.5
                && r.y() <= rect.y() + 0.5
                && r.right() >= rect.right() - 0.5
                && r.bottom() >= rect.bottom() - 0.5
        };
        let bg_index = self.commands.iter().position(|command| match command {
            DrawCommand::FillRect { rect: r, color } => {
                covers(*r) && *color == theme.colors.window_bg
            }
            _ => false,
        });
        match bg_index {
            Some(index) => {
                // Keep the window background fill, then draw the glow right above it.
                self.commands.splice(index + 1..index + 1, commands);
            }
            None => {
                // No explicit background fill — insert at the very bottom.
                self.commands.splice(0..0, commands);
            }
        }
    }

    pub fn len(&self) -> usize {
        self.commands.len()
    }

    pub fn is_empty(&self) -> bool {
        self.commands.is_empty()
    }

    pub fn commands(&self) -> &[DrawCommand] {
        &self.commands
    }

    pub fn fill_rect(&mut self, rect: Rect, color: Color) -> &mut Self {
        self.commands.push(DrawCommand::FillRect { rect, color });
        self
    }

    pub fn fill_rounded_rect(&mut self, rect: Rect, radius: f64, color: Color) -> &mut Self {
        self.commands.push(DrawCommand::FillRoundedRect {
            rect,
            radius,
            color,
        });
        self
    }

    pub fn stroke_rounded_rect(
        &mut self,
        rect: Rect,
        radius: f64,
        width: f64,
        color: Color,
    ) -> &mut Self {
        self.commands.push(DrawCommand::StrokeRoundedRect {
            rect,
            radius,
            width,
            color,
        });
        self
    }

    pub fn stroke_line(&mut self, from: Point, to: Point, width: f64, color: Color) -> &mut Self {
        self.commands.push(DrawCommand::StrokeLine {
            from,
            to,
            width,
            color,
        });
        self
    }

    /// Filled circle.
    pub fn fill_circle(&mut self, center: Point, radius: f64, color: Color) -> &mut Self {
        self.commands.push(DrawCommand::FillCircle {
            center,
            radius,
            color,
        });
        self
    }

    /// Circle outline.
    pub fn stroke_circle(
        &mut self,
        center: Point,
        radius: f64,
        width: f64,
        color: Color,
    ) -> &mut Self {
        self.commands.push(DrawCommand::StrokeCircle {
            center,
            radius,
            width,
            color,
        });
        self
    }

    /// Polyline (icon skeleton); with rounded caps and joins.
    pub fn stroke_polyline(&mut self, points: &[Point], width: f64, color: Color) -> &mut Self {
        self.commands.push(DrawCommand::StrokePolyline {
            points: points.to_vec(),
            width,
            color,
        });
        self
    }

    /// Filled polygon (closed automatically).
    pub fn fill_polygon(&mut self, points: &[Point], color: Color) -> &mut Self {
        self.commands.push(DrawCommand::FillPolygon {
            points: points.to_vec(),
            color,
        });
        self
    }

    pub fn push_clip(&mut self, rect: Rect) -> &mut Self {
        self.commands.push(DrawCommand::PushClip { rect });
        self
    }

    /// Restricts subsequent commands to a rounded rectangle (e.g. window corners).
    pub fn push_clip_rounded(&mut self, rect: Rect, radius: f64) -> &mut Self {
        self.commands
            .push(DrawCommand::PushClipRounded { rect, radius });
        self
    }

    pub fn pop_clip(&mut self) -> &mut Self {
        self.commands.push(DrawCommand::PopClip);
        self
    }

    pub fn text(&mut self, run: TextRun) -> &mut Self {
        self.commands.push(DrawCommand::Text(run));
        self
    }

    /// Draws an image fitted into `rect` (scaled if the sizes differ).
    pub fn image(&mut self, rect: Rect, data: Arc<ImageData>) -> &mut Self {
        self.commands.push(DrawCommand::Image { rect, data });
        self
    }

    /// Draws a client `dmabuf` buffer (import on the GPU backend side).
    pub fn image_dmabuf(&mut self, rect: Rect, data: Arc<DmabufImage>) -> &mut Self {
        self.commands.push(DrawCommand::ImageDmabuf { rect, data });
        self
    }

    /// Sets the desktop background (fullscreen, opaque image).
    pub fn background(&mut self, data: Arc<ImageData>) -> &mut Self {
        self.commands.push(DrawCommand::Background { data });
        self
    }

    /// Do both scenes contain identical commands?
    ///
    /// Images (`Image`/`Background`) are compared by **the `Arc` pointer**, not by
    /// content — otherwise comparing a 1080p wallpaper every frame would cost more
    /// than drawing itself. Different `Arc` with the same content = "different" (safe
    /// false negative: we simply redraw).
    pub fn same_as(&self, other: &Scene) -> bool {
        self.commands.len() == other.commands.len()
            && self
                .commands
                .iter()
                .zip(&other.commands)
                .all(|(a, b)| same_command(a, b))
    }

    /// Conservative rectangle in which `self` and `next` may differ.
    ///
    /// `Some(Rect::ZERO)` = no differences, `None` = cannot be narrowed (background change
    /// or clip structure change) and the caller must assume the whole surface.
    ///
    /// The rectangles are **conservative**, never too small: excess costs reading a few
    /// extra pixels, while too narrow a rectangle would leave old pixels on screen.
    pub fn damage_bounds(&self, next: &Scene, text: &dyn TextLayout) -> Option<Rect> {
        let a = &self.commands;
        let b = &next.commands;
        let min_len = a.len().min(b.len());
        let mut prefix = 0;
        while prefix < min_len && same_command(&a[prefix], &b[prefix]) {
            prefix += 1;
        }
        if prefix == a.len() && prefix == b.len() {
            return Some(Rect::ZERO);
        }

        let mut suffix = 0;
        while suffix < min_len - prefix
            && same_command(&a[a.len() - 1 - suffix], &b[b.len() - 1 - suffix])
        {
            suffix += 1;
        }

        let a_mid = &a[prefix..a.len() - suffix];
        let b_mid = &b[prefix..b.len() - suffix];

        let mut acc: Option<Rect> = None;
        let mut push_area = |area: Rect| {
            acc = Some(match acc {
                Some(r) => r.union(&area),
                None => area,
            });
        };

        if a_mid.len() == b_mid.len() {
            let mut depth_a = 0i32;
            let mut depth_b = 0i32;
            for (ca, cb) in a_mid.iter().zip(b_mid.iter()) {
                if same_command(ca, cb) && depth_a == 0 && depth_b == 0 {
                    continue;
                }
                if !accumulate_slice_cmd(ca, text, &mut depth_a, &mut push_area)
                    || !accumulate_slice_cmd(cb, text, &mut depth_b, &mut push_area)
                {
                    return None;
                }
            }
            if depth_a != depth_b {
                return None;
            }
        } else {
            let mut depth_a = 0i32;
            for ca in a_mid {
                if !accumulate_slice_cmd(ca, text, &mut depth_a, &mut push_area) {
                    return None;
                }
            }
            let mut depth_b = 0i32;
            for cb in b_mid {
                if !accumulate_slice_cmd(cb, text, &mut depth_b, &mut push_area) {
                    return None;
                }
            }
            if depth_a != depth_b {
                return None;
            }
        }

        Some(acc.unwrap_or(Rect::ZERO))
    }
}

/// Accumulates the conservative area of a changed command while checking that clip
/// nesting never underflows (`PopClip` without a matching `PushClip` in the slice).
fn accumulate_slice_cmd(
    cmd: &DrawCommand,
    text: &dyn TextLayout,
    clip_depth: &mut i32,
    push_area: &mut impl FnMut(Rect),
) -> bool {
    match cmd {
        DrawCommand::PushClip { rect } | DrawCommand::PushClipRounded { rect, .. } => {
            *clip_depth += 1;
            push_area(*rect);
            true
        }
        DrawCommand::PopClip => {
            if *clip_depth <= 0 {
                return false;
            }
            *clip_depth -= 1;
            true
        }
        _ => match command_area(cmd, text) {
            Some(area) => {
                push_area(area);
                true
            }
            None => false,
        },
    }
}

fn same_command(a: &DrawCommand, b: &DrawCommand) -> bool {
    match (a, b) {
        (DrawCommand::Image { rect: ra, data: da }, DrawCommand::Image { rect: rb, data: db }) => {
            ra == rb && Arc::ptr_eq(da, db)
        }
        (
            DrawCommand::ImageDmabuf { rect: ra, data: da },
            DrawCommand::ImageDmabuf { rect: rb, data: db },
        ) => ra == rb && Arc::ptr_eq(da, db),
        (DrawCommand::Background { data: da }, DrawCommand::Background { data: db }) => {
            Arc::ptr_eq(da, db)
        }
        _ => a == b,
    }
}

/// Conservative rectangle occupied by a single command.
///
/// `None` = the command may change any pixel (desktop background, clip structure).
pub(crate) fn command_area(cmd: &DrawCommand, text: &dyn TextLayout) -> Option<Rect> {
    match cmd {
        DrawCommand::Background { .. } | DrawCommand::PopClip => None,
        DrawCommand::FillRect { rect, .. }
        | DrawCommand::FillRoundedRect { rect, .. }
        | DrawCommand::Image { rect, .. }
        | DrawCommand::ImageDmabuf { rect, .. }
        | DrawCommand::PushClip { rect }
        | DrawCommand::PushClipRounded { rect, .. } => Some(*rect),
        DrawCommand::StrokeRoundedRect { rect, width, .. } => {
            Some(pad_rect(*rect, width * 0.5 + 1.0))
        }
        DrawCommand::StrokeLine {
            from, to, width, ..
        } => {
            let pad = width * 0.5 + 2.0;
            let (x0, x1) = (from.x.min(to.x), from.x.max(to.x));
            let (y0, y1) = (from.y.min(to.y), from.y.max(to.y));
            Some(Rect::from_xywh(
                x0 - pad,
                y0 - pad,
                x1 - x0 + 2.0 * pad,
                y1 - y0 + 2.0 * pad,
            ))
        }
        DrawCommand::FillCircle { center, radius, .. } => Some(circle_rect(*center, *radius)),
        DrawCommand::StrokeCircle {
            center,
            radius,
            width,
            ..
        } => Some(circle_rect(*center, radius + width * 0.5 + 1.0)),
        DrawCommand::StrokePolyline { points, width, .. } => {
            points_bounds(points, width * 0.5 + 2.0)
        }
        DrawCommand::FillPolygon { points, .. } => points_bounds(points, 2.0),
        DrawCommand::Text(run) => {
            let m = text.measure(&run.text, run.size, run.weight);
            // `origin.y` to linia bazowa; zapas na akcenty, ogonki i podkreślenia.
            let top = run.origin.y - run.size * 1.5;
            let h = m.height.max(run.size) + run.size * 0.9;
            Some(Rect::from_xywh(run.origin.x - 3.0, top, m.width + 6.0, h))
        }
    }
}

fn pad_rect(r: Rect, pad: f64) -> Rect {
    Rect::from_xywh(
        r.x() - pad,
        r.y() - pad,
        r.width() + 2.0 * pad,
        r.height() + 2.0 * pad,
    )
}

fn circle_rect(center: Point, radius: f64) -> Rect {
    Rect::from_xywh(
        center.x - radius,
        center.y - radius,
        2.0 * radius,
        2.0 * radius,
    )
}

fn points_bounds(points: &[Point], pad: f64) -> Option<Rect> {
    let mut x0 = f64::INFINITY;
    let mut y0 = f64::INFINITY;
    let mut x1 = f64::NEG_INFINITY;
    let mut y1 = f64::NEG_INFINITY;
    for p in points {
        x0 = x0.min(p.x);
        y0 = y0.min(p.y);
        x1 = x1.max(p.x);
        y1 = y1.max(p.y);
    }
    if !x0.is_finite() {
        return None;
    }
    Some(Rect::from_xywh(
        x0 - pad,
        y0 - pad,
        x1 - x0 + 2.0 * pad,
        y1 - y0 + 2.0 * pad,
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::text::TextEngine;

    struct FixedLayout;

    impl TextLayout for FixedLayout {
        fn measure(&self, text: &str, size: f64, _weight: u16) -> luna_text::TextSize {
            luna_text::TextSize::new(text.chars().count() as f64 * size * 0.5, size * 1.2)
        }

        fn measure_style(
            &self,
            text: &str,
            size: f64,
            weight: u16,
            _italic: bool,
        ) -> luna_text::TextSize {
            self.measure(text, size, weight)
        }
    }

    #[test]
    fn builds_commands_in_order() {
        let mut s = Scene::new();
        s.fill_rect(Rect::from_xywh(0.0, 0.0, 10.0, 10.0), Color::BLACK)
            .push_clip(Rect::from_xywh(0.0, 0.0, 5.0, 5.0))
            .pop_clip();
        assert_eq!(s.len(), 3);
        assert!(matches!(s.commands()[0], DrawCommand::FillRect { .. }));
        assert!(matches!(s.commands()[1], DrawCommand::PushClip { .. }));
        assert!(matches!(s.commands()[2], DrawCommand::PopClip));
    }

    /// The scene is a reusable buffer: **without `clear()` commands accumulate**
    /// from frame to frame, so the renderer draws more and more and the application slows down
    /// every second. The platform clears the scene before each closure call;
    /// this test guards the contract this relies on.
    #[test]
    fn reused_scene_accumulates_until_cleared() {
        let mut s = Scene::new();
        let rect = Rect::from_xywh(0.0, 0.0, 4.0, 4.0);
        for _ in 0..100 {
            s.fill_rect(rect, Color::BLACK);
        }
        assert_eq!(s.len(), 100, "bez clear() komendy sumują się");
        s.clear();
        assert!(s.is_empty(), "clear() opróżnia scenę do reużycia");
    }

    #[test]
    fn same_as_compares_commands_and_images_by_pointer() {
        let rect = Rect::from_xywh(0.0, 0.0, 10.0, 10.0);
        let image = Arc::new(ImageData::empty(4, 4));

        let mut a = Scene::new();
        a.fill_rect(rect, Color::BLACK).image(rect, image.clone());
        let mut b = a.clone();
        assert!(a.same_as(&b));

        // Ta sama treść, inny `Arc` — traktujemy jako zmianę (bezpieczny false negative).
        b.image(rect, Arc::new(ImageData::empty(4, 4)));
        assert!(!a.same_as(&b));

        // Inna geometria/komenda.
        let mut c = a.clone();
        c.fill_rect(rect, Color::WHITE);
        assert!(!a.same_as(&c));

        // Tło również jest porównywane po wskaźniku.
        let mut d = Scene::new();
        d.background(image.clone());
        let mut e = Scene::new();
        e.background(image);
        assert!(d.same_as(&e));
    }

    #[test]
    fn damage_bounds_narrows_to_changed_commands() {
        let text = TextEngine::none();
        let scene = |second: Color| {
            let mut s = Scene::new();
            s.fill_rect(Rect::from_xywh(0.0, 0.0, 10.0, 10.0), Color::BLACK);
            s.fill_rect(Rect::from_xywh(50.0, 50.0, 10.0, 10.0), second);
            s
        };
        let a = scene(Color::BLACK);
        assert_eq!(a.damage_bounds(&a.clone(), &text), Some(Rect::ZERO));

        let b = scene(Color::WHITE);
        let d = a.damage_bounds(&b, &text).expect("zawężony prostokąt");
        assert_eq!(
            (d.x(), d.y(), d.width(), d.height()),
            (50.0, 50.0, 10.0, 10.0),
            "tylko zmienione polecenie"
        );

        // Dodanie/usunięcie komendy (np. mrugnięcie kursora lub hover) zawęża damage
        // do samego dodanego prostokąta dzięki dopasowaniu prefiksu i sufiksu.
        let mut c = a.clone();
        c.fill_rect(Rect::from_xywh(12.0, 24.0, 2.0, 16.0), Color::BLACK);
        let added = a
            .damage_bounds(&c, &text)
            .expect("dodana komenda powinna zawęzić damage");
        assert_eq!(
            (added.x(), added.y(), added.width(), added.height()),
            (12.0, 24.0, 2.0, 16.0)
        );
        let removed = c
            .damage_bounds(&a, &text)
            .expect("usunięta komenda powinna zawęzić damage");
        assert_eq!(
            (removed.x(), removed.y(), removed.width(), removed.height()),
            (12.0, 24.0, 2.0, 16.0)
        );

        // Wstawienie zbalansowanej pary PushClip/PopClip (np. tooltip/etykieta) również się zawęża.
        let mut with_clip = a.clone();
        with_clip
            .push_clip(Rect::from_xywh(80.0, 20.0, 40.0, 20.0))
            .fill_rect(Rect::from_xywh(82.0, 22.0, 10.0, 10.0), Color::WHITE)
            .pop_clip();
        let clipped = a
            .damage_bounds(&with_clip, &text)
            .expect("zbalansowany clip powinien zawęzić damage");
        assert_eq!(
            (clipped.x(), clipped.y(), clipped.width(), clipped.height()),
            (80.0, 20.0, 40.0, 20.0)
        );

        // Niezbalansowana zmiana struktury clipów musi spaść do pełnego ekranu (`None`).
        let mut unbalanced_a = Scene::new();
        unbalanced_a
            .push_clip(Rect::from_xywh(0.0, 0.0, 20.0, 20.0))
            .fill_rect(Rect::from_xywh(2.0, 2.0, 5.0, 5.0), Color::BLACK)
            .pop_clip();
        let mut unbalanced_b = Scene::new();
        unbalanced_b
            .push_clip(Rect::from_xywh(0.0, 0.0, 20.0, 20.0))
            .pop_clip()
            .fill_rect(Rect::from_xywh(2.0, 2.0, 5.0, 5.0), Color::BLACK);
        assert_eq!(unbalanced_a.damage_bounds(&unbalanced_b, &text), None);

        // Zmiana tła może zmienić dowolny piksel.
        let mut bg1 = Scene::new();
        bg1.background(Arc::new(ImageData::empty(4, 4)));
        let mut bg2 = Scene::new();
        bg2.background(Arc::new(ImageData::empty(4, 4)));
        assert_eq!(bg1.damage_bounds(&bg2, &text), None);
    }

    #[test]
    fn damage_bounds_accepts_a_text_layout_trait_object() {
        let mut a = Scene::new();
        a.text(TextRun::new(Point::new(0.0, 20.0), "Hello", 14.0));
        let mut b = Scene::new();
        b.text(TextRun::new(Point::new(10.0, 20.0), "Hello", 14.0));
        let damage = a
            .damage_bounds(&b, &FixedLayout)
            .expect("damage for moved text");
        assert!(damage.width() >= 10.0);
        assert!(damage.height() > 0.0);
    }
}
