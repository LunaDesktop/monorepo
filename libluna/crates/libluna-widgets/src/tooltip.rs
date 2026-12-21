//! `Tooltip` — tooltip bubble placed above an element (overlay).
//!
//! Immediate widget: [`Tooltip::rect`] computes the rectangle above the anchor, [`Tooltip::paint`] draws
//! a high-contrast surface with the text.

use libluna_core::style::{weight, Appearance};
use libluna_core::{Rect, Theme};
use libluna_render::TextLayout;
#[cfg(test)]
use libluna_render::TextEngine;

use crate::ctx::PaintCtx;
use crate::display::ellipsize_weighted;

/// Tooltip bubble.
#[derive(Debug, Clone, Default)]
pub struct Tooltip {
    text: String,
}

impl Tooltip {
    pub fn new(text: impl Into<String>) -> Self {
        Self { text: text.into() }
    }

    pub fn set_text(&mut self, text: impl Into<String>) {
        self.text = text.into();
    }

    pub fn text(&self) -> &str {
        &self.text
    }

    /// Bubble rectangle above the `anchor` (centered, offset by `gap`).
    pub fn rect(&self, anchor: Rect, theme: &Theme, text: &dyn TextLayout) -> Rect {
        let m = theme.metrics.tooltip;
        let caption = theme.typography.caption;
        let width = m.pad_x * 2.0 + text.measure(&self.text, caption.size, weight::NORMAL).width;
        let height = m.pad_y * 2.0 + caption.line_height;
        Rect::from_xywh(
            anchor.center().x - width / 2.0,
            anchor.y() - m.gap - height,
            width,
            height,
        )
    }

    /// Like [`Tooltip::rect`], but clamped to `viewport`: limits the width and flips below
    /// the anchor when there is no room above.
    pub fn place(&self, anchor: Rect, viewport: Rect, theme: &Theme, text: &dyn TextLayout) -> Rect {
        let m = theme.metrics.tooltip;
        let caption = theme.typography.caption;
        let margin = theme.spacing.sm;
        let natural = m.pad_x * 2.0 + text.measure(&self.text, caption.size, weight::NORMAL).width;
        let max_w = (viewport.width() - 2.0 * margin).max(m.pad_x * 2.0);
        let width = natural.min(max_w);
        let height = m.pad_y * 2.0 + caption.line_height;
        let max_x = (viewport.right() - margin - width).max(viewport.x() + margin);
        let x = (anchor.center().x - width / 2.0).clamp(viewport.x() + margin, max_x);
        let mut y = anchor.y() - m.gap - height;
        if y < viewport.y() + margin {
            y = anchor.bottom() + m.gap;
        }
        let max_y = (viewport.bottom() - margin - height).max(viewport.y() + margin);
        let y = y.clamp(viewport.y() + margin, max_y);
        Rect::from_xywh(x, y, width, height)
    }

    /// Draws the bubble (overlay — on top of the scene).
    pub fn paint(&self, ctx: &mut PaintCtx, rect: Rect) {
        let theme = *ctx.theme;
        let m = theme.metrics.tooltip;
        let (bg, fg) = match theme.appearance {
            Appearance::Light => (theme.colors.text, theme.colors.view_bg),
            Appearance::Dark => (theme.colors.card_bg, theme.colors.text),
        };
        ctx.scene.fill_rounded_rect(rect, m.radius, bg);
        ctx.scene.stroke_rounded_rect(
            rect,
            m.radius,
            1.0,
            theme.colors.border.scale_alpha(0.65),
        );
        let caption = theme.typography.caption.size;
        let label = ellipsize_weighted(
            &self.text,
            (rect.width() - 2.0 * m.pad_x).max(0.0),
            caption,
            weight::NORMAL,
            ctx.text,
        );
        ctx.scene.push_clip(rect);
        ctx.label_center(
            rect.center().x,
            rect.center().y,
            &label,
            caption,
            weight::NORMAL,
            fg,
        );
        ctx.scene.pop_clip();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rect_sits_above_anchor_and_is_centered() {
        let theme = Theme::light();
        let text = TextEngine::system();
        let tooltip = Tooltip::new("Zapisz zmiany");
        let anchor = Rect::from_xywh(100.0, 200.0, 40.0, 20.0);
        let r = tooltip.rect(anchor, &theme, &text);
        assert!((r.center().x - anchor.center().x).abs() < 1e-9);
        assert!(r.bottom() <= anchor.y());
        assert!((anchor.y() - r.bottom() - theme.metrics.tooltip.gap).abs() < 1e-9);
    }

    #[test]
    fn place_clamps_and_flips_inside_viewport() {
        let theme = Theme::light();
        let text = TextEngine::system();
        let viewport = Rect::from_xywh(0.0, 0.0, 200.0, 100.0);
        let anchor = Rect::from_xywh(90.0, 16.0, 20.0, 10.0);
        let tip = Tooltip::new("Bardzo długi dymek, który nie mieści się nad kotwicą");
        let r = tip.place(anchor, viewport, &theme, &text);
        let margin = theme.spacing.sm;
        assert!(r.x() >= margin - 1e-6);
        assert!(r.right() <= viewport.right() - margin + 1e-6);
        assert!(r.y() >= margin - 1e-6);
        assert!(r.bottom() <= viewport.bottom() - margin + 1e-6);
        assert!(
            r.y() >= anchor.bottom(),
            "brak miejsca u góry = dymek pod kotwicą"
        );
    }

    #[test]
    fn width_grows_with_text() {
        let theme = Theme::light();
        let text = TextEngine::system();
        let anchor = Rect::from_xywh(0.0, 100.0, 10.0, 10.0);
        let short = Tooltip::new("a").rect(anchor, &theme, &text);
        let long = Tooltip::new("znacznie dłuższy napis").rect(anchor, &theme, &text);
        assert!(long.width() > short.width());
    }
}
