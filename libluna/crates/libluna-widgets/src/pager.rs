//! `Pager` — page carousel (horizontal scrolling/"swipe" with dot indicators).
//!
//! Immediate widget: holds the page count and current position (fractional, in page units).
//! Page content is drawn by the application, computing rects via [`Pager::page_rect`];
//! the widget itself only draws the dot indicators ([`Pager::paint`]), handles clicks on them
//! ([`Pager::indicator_at`]) and dragging ([`Pager::begin_drag`] →
//! [`Pager::update_drag`] → [`Pager::end_drag`], which "snaps" to the nearest page).

use libluna_core::{Animation, Easing, Insets, Point, Rect, Theme};

use crate::ctx::PaintCtx;

/// Page carousel.
#[derive(Debug, Clone, Default)]
pub struct Pager {
    count: usize,
    /// Current position: 0..count-1 (fractional while dragging).
    position: f64,
    /// Pointer position (x) at the start of a drag.
    drag_from: Option<f64>,
    /// Carousel position at the start of a drag.
    drag_pos: f64,
    /// Animated "snap" to a page (after release / jump from dots).
    snap: Animation,
}

impl Pager {
    pub fn new(count: usize) -> Self {
        Self {
            count,
            ..Self::default()
        }
    }

    pub fn count(&self) -> usize {
        self.count
    }

    pub fn position(&self) -> f64 {
        self.position
    }

    /// Sets the position (clamped to the page range).
    pub fn set_position(&mut self, position: f64) {
        self.position = position.clamp(0.0, self.max_position());
    }

    /// Active page (nearest to the position).
    pub fn active(&self) -> usize {
        self.position.round().clamp(0.0, self.max_position()) as usize
    }

    /// Sets the active page.
    pub fn set_active(&mut self, index: usize) {
        let max = self.max_position();
        self.position = (index as f64).clamp(0.0, max);
    }

    pub fn next(&mut self) {
        self.set_active(self.active() + 1);
    }

    pub fn prev(&mut self) {
        self.set_active(self.active().saturating_sub(1));
    }

    /// Rect of page `i` at the current position (adjacent pages are outside the area).
    pub fn page_rect(&self, rect: Rect, i: usize) -> Rect {
        let x = rect.x() + (i as f64 - self.position) * rect.width();
        Rect::from_xywh(x, rect.y(), rect.width(), rect.height())
    }

    /// Dot indicator rects (centered at the bottom edge).
    pub fn indicator_rects(&self, rect: Rect, theme: &Theme) -> Vec<Rect> {
        let m = theme.metrics.pager;
        let n = self.count;
        if n == 0 {
            return Vec::new();
        }
        let total = n as f64 * m.dot + (n as f64 - 1.0) * m.gap;
        let mut x = rect.center().x - total / 2.0;
        let y = rect.bottom() - m.pad - m.dot;
        let mut out = Vec::with_capacity(n);
        for _ in 0..n {
            out.push(Rect::from_xywh(x, y, m.dot, m.dot));
            x += m.dot + m.gap;
        }
        out
    }

    /// Index of the dot under point `p` (with hit tolerance).
    pub fn indicator_at(&self, rect: Rect, theme: &Theme, p: Point) -> Option<usize> {
        self.indicator_rects(rect, theme).into_iter().position(|r| {
            r.inflate(Insets::splat(theme.metrics.pager.gap / 2.0))
                .contains(p)
        })
    }

    /// Click on a dot: sets the page. Returns `true` if hit.
    pub fn click_indicator(&mut self, rect: Rect, theme: &Theme, p: Point) -> bool {
        match self.indicator_at(rect, theme, p) {
            Some(i) => {
                self.set_active(i);
                true
            }
            None => false,
        }
    }

    /// Starts dragging from pointer position `x`.
    pub fn begin_drag(&mut self, x: f64) {
        self.drag_from = Some(x);
        self.drag_pos = self.position;
    }

    /// Updates the drag in `rect`.
    pub fn update_drag(&mut self, x: f64, rect: Rect) {
        if let Some(from) = self.drag_from {
            if rect.width() > 0.0 {
                self.set_position(self.drag_pos - (x - from) / rect.width());
            }
        }
    }

    /// Ends the drag, "snapping" to the nearest page. Returns the active index.
    pub fn end_drag(&mut self) -> usize {
        self.drag_from = None;
        let active = self.active();
        self.set_active(active);
        active
    }

    /// Ends the drag with **animated** snapping to the nearest page.
    pub fn end_drag_animated(&mut self) -> usize {
        self.drag_from = None;
        let active = self.active();
        self.snap.jump_to(self.position);
        self.snap.animate_to(active as f64);
        active
    }

    /// Jump to a page with animation (e.g. dot click).
    pub fn set_active_animated(&mut self, index: usize) {
        let target = (index as f64).clamp(0.0, self.max_position());
        self.snap.jump_to(self.position);
        self.snap.animate_to(target);
    }

    pub fn is_animating(&self) -> bool {
        self.snap.is_animating()
    }

    /// Sets the snapping easing curve.
    pub fn set_snap_easing(&mut self, easing: Easing) {
        self.snap.set_easing(easing);
    }

    /// Snapping animation step; returns `true` while still running.
    pub fn advance(&mut self, dt: f64, duration: f64) -> bool {
        if !self.snap.is_animating() {
            return false;
        }
        let animating = self.snap.advance(dt, duration);
        self.position = self.snap.value().clamp(0.0, self.max_position());
        animating
    }

    /// Draws the dot indicators.
    pub fn paint(&self, ctx: &mut PaintCtx, rect: Rect) {
        let theme = *ctx.theme;
        let active = self.active();
        for (i, r) in self.indicator_rects(rect, &theme).iter().enumerate() {
            let color = if i == active {
                ctx.theme.colors.accent
            } else {
                ctx.theme.colors.dim_text.scale_alpha(0.6)
            };
            ctx.scene.fill_rounded_rect(*r, r.width() / 2.0, color);
        }
    }

    fn max_position(&self) -> f64 {
        self.count.saturating_sub(1) as f64
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rect() -> Rect {
        Rect::from_xywh(0.0, 0.0, 300.0, 200.0)
    }

    #[test]
    fn pages_are_offset_by_position() {
        let p = Pager::new(3);
        assert_eq!(p.page_rect(rect(), 0), rect());
        let second = p.page_rect(rect(), 1);
        assert!((second.x() - 300.0).abs() < 1e-9);
        let mut p = Pager::new(3);
        p.set_active(1);
        let first = p.page_rect(rect(), 0);
        assert!((first.x() + 300.0).abs() < 1e-9);
    }

    #[test]
    fn position_and_active_clamp() {
        let mut p = Pager::new(3);
        p.set_position(9.0);
        assert_eq!(p.active(), 2);
        p.set_active(0);
        assert_eq!(p.active(), 0);
        p.prev();
        assert_eq!(p.active(), 0); // nie schodzi poniżej zera
        p.next();
        assert_eq!(p.active(), 1);
    }

    #[test]
    fn indicator_hit_selects_page() {
        let theme = Theme::light();
        let mut p = Pager::new(3);
        let dots = p.indicator_rects(rect(), &theme);
        assert_eq!(dots.len(), 3);
        assert!(p.click_indicator(rect(), &theme, dots[2].center()));
        assert_eq!(p.active(), 2);
    }

    #[test]
    fn drag_snaps_to_nearest_page() {
        let mut p = Pager::new(3);
        p.begin_drag(0.0);
        // Przeciągnięcie w lewo o 1.4 szerokości → pozycja 1.4 → snap do 1.
        p.update_drag(-420.0, rect());
        assert!((p.position() - 1.4).abs() < 1e-9);
        assert_eq!(p.end_drag(), 1);
        assert!((p.position() - 1.0).abs() < 1e-9);
    }

    #[test]
    fn animated_snap_settles_on_target() {
        let mut p = Pager::new(3);
        p.begin_drag(0.0);
        p.update_drag(-420.0, rect());
        assert_eq!(p.end_drag_animated(), 1);
        assert!(p.is_animating());
        assert!(p.advance(0.5, 1.0));
        assert!(!p.advance(0.5, 1.0));
        assert!((p.position() - 1.0).abs() < 1e-9);
    }

    #[test]
    fn dot_jump_animates() {
        let mut p = Pager::new(4);
        p.set_active_animated(3);
        assert!(p.is_animating());
        while p.is_animating() {
            p.advance(0.1, 1.0);
        }
        assert_eq!(p.active(), 3);
    }
}
