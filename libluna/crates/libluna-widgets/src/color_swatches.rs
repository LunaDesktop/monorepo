//! `ColorSwatches` — a row of circular color swatches with a selected ring.
//!
//! Immediate widget: [`ColorSwatches::paint`] draws the swatches; [`ColorSwatches::index_at`]
//! and [`ColorSwatches::click_at`] handle pointer input. The application owns the color list
//! (for example `Accent::ALL`) and applies the change.

use libluna_core::{Color, Point, Rect};

use crate::ctx::PaintCtx;

/// Row of selectable color circles.
#[derive(Debug, Clone)]
pub struct ColorSwatches {
    colors: Vec<Color>,
    selected: Option<usize>,
    hovered: Option<usize>,
    dot: f64,
    gap: f64,
}

impl ColorSwatches {
    pub fn new(colors: impl IntoIterator<Item = Color>) -> Self {
        Self {
            colors: colors.into_iter().collect(),
            selected: None,
            hovered: None,
            dot: 24.0,
            gap: 12.0,
        }
    }

    pub fn selected(mut self, selected: Option<usize>) -> Self {
        self.selected = selected;
        self
    }

    pub fn set_selected(&mut self, selected: Option<usize>) {
        self.selected = selected;
    }

    pub fn set_hovered(&mut self, hovered: Option<usize>) {
        self.hovered = hovered;
    }

    pub fn dot(mut self, dot: f64) -> Self {
        self.dot = dot.clamp(8.0, 64.0);
        self
    }

    pub fn gap(mut self, gap: f64) -> Self {
        self.gap = gap.clamp(0.0, 64.0);
        self
    }

    pub fn dot_size(&self) -> f64 {
        self.dot
    }

    pub fn gap_size(&self) -> f64 {
        self.gap
    }

    /// Width of the whole strip.
    pub fn width(&self) -> f64 {
        let n = self.colors.len() as f64;
        if n == 0.0 {
            0.0
        } else {
            n * self.dot + (n - 1.0) * self.gap
        }
    }

    /// Hit area for the strip (the circles plus a small touch margin).
    pub fn size(&self) -> (f64, f64) {
        (self.width().max(self.dot), self.dot + 12.0)
    }

    /// Swatch rectangles laid out right-aligned within `rect`.
    pub fn rects(&self, rect: Rect) -> Vec<Rect> {
        let width = self.width();
        let left = rect.right() - width;
        let cy = rect.center().y;
        (0..self.colors.len())
            .map(|index| {
                Rect::from_xywh(
                    left + index as f64 * (self.dot + self.gap),
                    cy - self.dot / 2.0,
                    self.dot,
                    self.dot,
                )
            })
            .collect()
    }

    /// Index of the swatch under point `p`.
    pub fn index_at(&self, rect: Rect, p: Point) -> Option<usize> {
        self.rects(rect).iter().position(|swatch| {
            let expanded = Rect::from_xywh(
                swatch.x() - self.gap / 2.0,
                swatch.y() - 6.0,
                swatch.width() + self.gap,
                swatch.height() + 12.0,
            );
            expanded.contains(p)
        })
    }

    /// Handles a click; returns the newly selected index.
    pub fn click_at(&mut self, rect: Rect, p: Point) -> Option<usize> {
        let index = self.index_at(rect, p)?;
        self.selected = Some(index);
        Some(index)
    }

    pub fn paint(&self, ctx: &mut PaintCtx, rect: Rect) {
        let theme = *ctx.theme;
        for (index, (swatch, color)) in self.rects(rect).into_iter().zip(&self.colors).enumerate() {
            let radius = swatch.width() / 2.0;
            ctx.scene.fill_rounded_rect(swatch, radius, *color);
            if self.hovered == Some(index) && self.selected != Some(index) {
                let ring = Rect::from_xywh(
                    swatch.x() - 3.0,
                    swatch.y() - 3.0,
                    swatch.width() + 6.0,
                    swatch.height() + 6.0,
                );
                ctx.scene.stroke_rounded_rect(
                    ring,
                    ring.width() / 2.0,
                    1.5,
                    theme.colors.text.scale_alpha(0.45),
                );
            }
            if self.selected == Some(index) {
                let ring = Rect::from_xywh(
                    swatch.x() - 4.0,
                    swatch.y() - 4.0,
                    swatch.width() + 8.0,
                    swatch.height() + 8.0,
                );
                ctx.scene
                    .stroke_rounded_rect(ring, ring.width() / 2.0, 2.0, theme.colors.text);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn colors() -> Vec<Color> {
        vec![
            Color::from_rgba8(0x35, 0x84, 0xe4, 0xff),
            Color::from_rgba8(0xed, 0x5b, 0x00, 0xff),
        ]
    }

    #[test]
    fn rects_are_right_aligned_and_hit_testable() {
        let swatches = ColorSwatches::new(colors()).dot(20.0).gap(10.0);
        let rect = Rect::from_xywh(0.0, 0.0, 200.0, 32.0);
        let rects = swatches.rects(rect);
        assert_eq!(rects.len(), 2);
        assert!((rects[1].right() - rect.right()).abs() < 1e-9);
        assert_eq!(swatches.index_at(rect, rects[0].center()), Some(0));
        assert_eq!(swatches.index_at(rect, rects[1].center()), Some(1));
        assert_eq!(swatches.index_at(rect, Point::new(10.0, 16.0)), None);
    }

    #[test]
    fn click_selects_a_swatch() {
        let mut swatches = ColorSwatches::new(colors());
        let rect = Rect::from_xywh(0.0, 0.0, 200.0, 32.0);
        let second = swatches.rects(rect)[1].center();
        assert_eq!(swatches.click_at(rect, second), Some(1));
        assert_eq!(swatches.selected, Some(1));
    }
}
