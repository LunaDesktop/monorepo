//! `BottomSheet` — bottom sheet (modal), sliding up from the bottom of the window.
//!
//! Immediate widget: holds the open state, optional title, and drag offset.
//! The application calls [`BottomSheet::paint`] and hit-test methods ([`BottomSheet::close_at`],
//! [`BottomSheet::scrim_at`]) and drag handling
//! ([`BottomSheet::begin_drag`] / [`BottomSheet::update_drag`] / [`BottomSheet::end_drag`]).
//! The application draws the sheet content in [`BottomSheet::content_rect`].

use libluna_core::style::weight;
use libluna_core::{Animation, Color, Easing, Point, Rect, Size, Theme};

use crate::ctx::PaintCtx;
use crate::icon;

/// Side of the close button area.
const CLOSE: f64 = 24.0;
/// Gap of the “grabber” from the top edge.
const HANDLE_TOP: f64 = 8.0;

/// Bottom sheet.
#[derive(Debug, Clone, Default)]
pub struct BottomSheet {
    title: Option<String>,
    open: bool,
    height: Option<f64>,
    /// Current downward offset during dragging (px).
    drag: f64,
    /// Pointer position (y) at the start of dragging.
    drag_from: Option<f64>,
    hover_close: bool,
    /// Slide progress (0 = hidden, 1 = fully open).
    animation: Animation,
}

impl BottomSheet {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn title(mut self, title: impl Into<String>) -> Self {
        self.title = Some(title.into());
        self
    }

    pub fn set_title(&mut self, title: Option<String>) {
        self.title = title;
    }

    /// Sheet height (by default from theme tokens).
    pub fn set_height(&mut self, height: f64) {
        self.height = Some(height);
    }

    pub fn set_open(&mut self, open: bool) {
        self.open = open;
        self.animation.jump_to(if open { 1.0 } else { 0.0 });
        if !open {
            self.drag = 0.0;
            self.drag_from = None;
        }
    }

    /// Opens/closes the sheet with slide animation.
    pub fn set_open_animated(&mut self, open: bool) {
        self.set_open_animated_eased(open, Easing::EaseOut);
    }

    /// Like [`BottomSheet::set_open_animated`], with a choice of curve.
    pub fn set_open_animated_eased(&mut self, open: bool, easing: Easing) {
        self.open = open;
        self.animation.set_easing(easing);
        self.animation.animate_to(if open { 1.0 } else { 0.0 });
    }

    /// Slide animation step; returns `true` while it continues.
    pub fn advance(&mut self, dt: f64, duration: f64) -> bool {
        self.animation.advance(dt, duration)
    }

    pub fn is_animating(&self) -> bool {
        self.animation.is_animating()
    }

    /// Slide progress (0..1).
    pub fn progress(&self) -> f64 {
        self.animation.value()
    }

    pub fn is_open(&self) -> bool {
        self.open
    }

    pub fn set_hover_close(&mut self, hovered: bool) {
        self.hover_close = hovered;
    }

    pub fn height(&self, theme: &Theme) -> f64 {
        self.height.unwrap_or(theme.metrics.sheet.height)
    }

    /// Sheet rectangle (anchored to the bottom, accounting for dragging).
    ///
    /// This is the **target** (stabilized) geometry — used by hit tests and content layout.
    /// Visual sliding adds [`BottomSheet::slide_offset`] only in `paint`.
    pub fn sheet_rect(&self, size: Size, theme: &Theme) -> Rect {
        let h = self.height(theme);
        Rect::from_xywh(0.0, size.height - h + self.drag, size.width, h)
    }

    /// Additional downward offset during sliding (0 when fully open).
    fn slide_offset(&self, theme: &Theme) -> f64 {
        (1.0 - self.animation.value().clamp(0.0, 1.0)) * self.height(theme)
    }

    /// Full-screen dimming scrim.
    pub fn scrim_rect(&self, size: Size) -> Rect {
        Rect::from_xywh(0.0, 0.0, size.width, size.height)
    }

    /// Drag handle zone (header with the “grabber”).
    pub fn drag_zone(&self, size: Size, theme: &Theme) -> Rect {
        let s = self.sheet_rect(size, theme);
        Rect::from_xywh(s.x(), s.y(), s.width(), theme.metrics.sheet.header)
    }

    /// “Grabber” rectangle (for the given sheet geometry).
    fn grabber_in(&self, sheet: Rect, theme: &Theme) -> Rect {
        let m = theme.metrics.sheet;
        Rect::from_xywh(
            sheet.center().x - m.handle_width / 2.0,
            sheet.y() + HANDLE_TOP,
            m.handle_width,
            m.handle_height,
        )
    }

    /// “Grabber” rectangle.
    pub fn grabber_rect(&self, size: Size, theme: &Theme) -> Rect {
        self.grabber_in(self.sheet_rect(size, theme), theme)
    }

    /// Close button rectangle (for the given sheet geometry).
    fn close_in(&self, sheet: Rect, theme: &Theme) -> Rect {
        let md = theme.spacing.md;
        let cy = sheet.y() + theme.metrics.sheet.header / 2.0;
        Rect::from_xywh(sheet.right() - md - CLOSE, cy - CLOSE / 2.0, CLOSE, CLOSE)
    }

    /// Close button rectangle.
    pub fn close_rect(&self, size: Size, theme: &Theme) -> Rect {
        self.close_in(self.sheet_rect(size, theme), theme)
    }

    /// Content area (below the header).
    pub fn content_rect(&self, size: Size, theme: &Theme) -> Rect {
        let s = self.sheet_rect(size, theme);
        let header = theme.metrics.sheet.header;
        Rect::from_xywh(
            s.x(),
            s.y() + header,
            s.width(),
            (s.height() - header).max(0.0),
        )
    }

    /// Whether the point hits the close button.
    pub fn close_at(&self, size: Size, theme: &Theme, p: Point) -> bool {
        self.open && self.close_rect(size, theme).contains(p)
    }

    /// Whether the point hits the scrim outside the sheet (closing click).
    pub fn scrim_at(&self, size: Size, theme: &Theme, p: Point) -> bool {
        self.open && !self.sheet_rect(size, theme).contains(p)
    }

    /// Whether the point hits the sheet's drag zone.
    pub fn drag_zone_at(&self, size: Size, theme: &Theme, p: Point) -> bool {
        self.open && self.drag_zone(size, theme).contains(p)
    }

    /// Starts dragging from pointer position `y`.
    pub fn begin_drag(&mut self, y: f64) {
        self.drag_from = Some(y);
    }

    /// Updates the drag (downward).
    pub fn update_drag(&mut self, y: f64) {
        if let Some(from) = self.drag_from {
            self.drag = (y - from).max(0.0);
        }
    }

    /// Ends dragging; returns `true` if the sheet was closed.
    pub fn end_drag(&mut self, theme: &Theme) -> bool {
        let dismissed = self.drag > theme.metrics.sheet.dismiss;
        if dismissed {
            self.open = false;
            self.animation.jump_to(0.0);
        }
        self.drag = 0.0;
        self.drag_from = None;
        dismissed
    }

    /// Draws the scrim and sheet (on top of the scene).
    pub fn paint(&self, ctx: &mut PaintCtx, size: Size) {
        let progress = self.animation.value();
        if progress <= 0.001 {
            return;
        }
        let theme = *ctx.theme;
        let m = theme.metrics.sheet;
        let colors = theme.colors;

        ctx.scene.fill_rect(
            self.scrim_rect(size),
            Color::rgba(
                0.0,
                0.0,
                0.0,
                m.scrim as f32 * progress.clamp(0.0, 1.0) as f32,
            ),
        );

        let settled = self.sheet_rect(size, &theme);
        let sheet = Rect::from_xywh(
            settled.x(),
            settled.y() + self.slide_offset(&theme),
            settled.width(),
            settled.height(),
        );
        // Panel: zaokrąglone górne narożniki, dolne „przycięte” do krawędzi.
        let sheet_bg = crate::glass::frosted_bg(&theme, colors.card_bg);
        if crate::glass::enabled(&theme) {
            crate::glass::paint_panel_shadow(ctx, sheet, m.radius);
        }
        ctx.scene.fill_rounded_rect(sheet, m.radius, sheet_bg);
        ctx.scene.fill_rect(
            Rect::from_xywh(
                sheet.x(),
                sheet.y() + m.radius,
                sheet.width(),
                (sheet.height() - m.radius).max(0.0),
            ),
            sheet_bg,
        );
        ctx.scene.fill_rect(
            Rect::from_xywh(sheet.x(), sheet.y(), sheet.width(), 1.0),
            colors.border,
        );

        let g = self.grabber_in(sheet, &theme);
        ctx.scene
            .fill_rounded_rect(g, g.height() / 2.0, colors.dim_text.scale_alpha(0.5));

        if let Some(title) = &self.title {
            ctx.label_center(
                sheet.center().x,
                sheet.y() + m.header / 2.0,
                title,
                theme.typography.body.size,
                weight::BOLD,
                colors.text,
            );
        }

        let c = self.close_in(sheet, &theme);
        if self.hover_close {
            ctx.scene
                .fill_rounded_rect(c, theme.radius.small, colors.shade);
        }
        icon::close(ctx, colors.dim_text, c, 5.0);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn size() -> Size {
        Size::new(900.0, 820.0)
    }

    #[test]
    fn sheet_is_bottom_anchored() {
        let theme = Theme::light();
        let mut s = BottomSheet::new();
        s.set_open(true);
        let r = s.sheet_rect(size(), &theme);
        assert!((r.bottom() - 820.0).abs() < 1e-9);
        assert!((r.height() - theme.metrics.sheet.height).abs() < 1e-9);
    }

    #[test]
    fn scrim_hit_is_above_sheet_only() {
        let theme = Theme::light();
        let mut s = BottomSheet::new();
        s.set_open(true);
        let sheet = s.sheet_rect(size(), &theme);
        assert!(s.scrim_at(size(), &theme, Point::new(450.0, sheet.y() - 20.0)));
        assert!(!s.scrim_at(size(), &theme, Point::new(450.0, sheet.y() + 20.0)));
    }

    #[test]
    fn close_hit_and_content_below_header() {
        let theme = Theme::light();
        let mut s = BottomSheet::new().title("O aplikacji");
        s.set_open(true);
        assert!(s.close_at(size(), &theme, s.close_rect(size(), &theme).center()));
        let c = s.content_rect(size(), &theme);
        assert!(c.y() >= s.sheet_rect(size(), &theme).y() + theme.metrics.sheet.header);
    }

    #[test]
    fn closed_sheet_ignores_hits() {
        let theme = Theme::light();
        let s = BottomSheet::new();
        assert!(!s.scrim_at(size(), &theme, Point::new(10.0, 10.0)));
        assert!(!s.close_at(size(), &theme, Point::new(880.0, 520.0)));
    }

    #[test]
    fn drag_past_threshold_dismisses() {
        let theme = Theme::light();
        let mut s = BottomSheet::new();
        s.set_open(true);
        s.begin_drag(500.0);
        s.update_drag(500.0 + theme.metrics.sheet.dismiss + 5.0);
        assert!(s.end_drag(&theme));
        assert!(!s.is_open());
    }

    #[test]
    fn small_drag_keeps_open() {
        let theme = Theme::light();
        let mut s = BottomSheet::new();
        s.set_open(true);
        s.begin_drag(500.0);
        s.update_drag(500.0 + 10.0);
        assert!(!s.end_drag(&theme));
        assert!(s.is_open());
    }

    #[test]
    fn animated_open_ramps_and_settles() {
        let theme = Theme::light();
        let mut s = BottomSheet::new();
        s.set_open_animated(true);
        assert!(s.is_animating());
        assert!(s.progress() < 1.0);
        // Geometria (trafienia) jest ustabilizowana niezależnie od postępu.
        assert!((s.sheet_rect(size(), &theme).bottom() - size().height).abs() < 1e-9);
        while s.is_animating() {
            s.advance(0.1, 0.3);
        }
        assert_eq!(s.progress(), 1.0);
        assert!((s.sheet_rect(size(), &theme).bottom() - size().height).abs() < 1e-9);
    }
}
