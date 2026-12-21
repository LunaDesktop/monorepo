//! `Badge` — small pill/badge with a semantic tone and optional dot.
//!
//! Useful for states in lists and cards (available / installed / update / error)
//! without drawing pills manually in every application.
//!
//! Immediate widget: the application asks for [`Badge::width`] / [`Badge::height`]
//! and calls [`Badge::paint`] in the allocated rectangle.

use libluna_core::style::weight;
use libluna_core::{Color, Rect, Theme};
use libluna_render::TextLayout;
#[cfg(test)]
use libluna_render::TextEngine;

use crate::ctx::PaintCtx;
use crate::display::ellipsize_weighted;

const PAD_X: f64 = 8.0;
const DOT: f64 = 6.0;
const GAP: f64 = 5.0;

/// Semantic color of a badge.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum BadgeTone {
    /// Muted/neutral (secondary information).
    #[default]
    Neutral,
    /// Accent color (highlighted).
    Accent,
    /// Success/installed state.
    Success,
    /// Warning/update available.
    Warning,
    /// Error/failed state.
    Error,
}

/// Small status pill.
#[derive(Debug, Clone, Default)]
pub struct Badge {
    label: String,
    tone: BadgeTone,
    dot: bool,
}

impl Badge {
    pub fn new(label: impl Into<String>) -> Self {
        Self {
            label: label.into(),
            tone: BadgeTone::Neutral,
            dot: false,
        }
    }

    pub fn tone(mut self, tone: BadgeTone) -> Self {
        self.tone = tone;
        self
    }

    /// Shows a small colored dot before the label.
    pub fn dot(mut self, dot: bool) -> Self {
        self.dot = dot;
        self
    }

    pub fn label(&self) -> &str {
        &self.label
    }

    pub fn tone_kind(&self) -> BadgeTone {
        self.tone
    }

    pub fn has_dot(&self) -> bool {
        self.dot
    }

    /// Badge height derived from the caption text height (scales with accessibility).
    pub fn height(&self, theme: &Theme) -> f64 {
        (theme.typography.caption.line_height + 6.0).max(18.0)
    }

    /// Width fitted to the content.
    pub fn width(&self, text: &dyn TextLayout, theme: &Theme) -> f64 {
        let caption = theme.typography.caption;
        let label_w = if self.label.is_empty() {
            0.0
        } else {
            text.measure(&self.label, caption.size, weight::MEDIUM)
                .width
        };
        let mut w = PAD_X * 2.0;
        if self.dot {
            w += DOT;
            if label_w > 0.0 {
                w += GAP + label_w;
            }
        } else {
            w += label_w;
        }
        w
    }

    /// Foreground/accent color for the tone.
    pub fn color(&self, theme: &Theme) -> Color {
        match self.tone {
            BadgeTone::Neutral => theme.colors.dim_text,
            BadgeTone::Accent => theme.colors.accent,
            BadgeTone::Success => theme.colors.success,
            BadgeTone::Warning => theme.colors.warning,
            BadgeTone::Error => theme.colors.error,
        }
    }

    /// Draws the badge inside `rect`.
    pub fn paint(&self, ctx: &mut PaintCtx, rect: Rect) {
        let theme = *ctx.theme;
        let caption = theme.typography.caption;
        let color = self.color(&theme);
        ctx.scene
            .fill_rounded_rect(rect, theme.radius.pill, color.scale_alpha(0.14));
        ctx.scene.stroke_rounded_rect(
            rect,
            theme.radius.pill,
            1.0,
            color.scale_alpha(0.24),
        );

        let cy = rect.center().y;
        let mut x = rect.x() + PAD_X;
        if self.dot {
            let dot = Rect::from_xywh(x, cy - DOT / 2.0, DOT, DOT);
            ctx.scene.fill_rounded_rect(dot, DOT / 2.0, color);
            x += DOT + if self.label.is_empty() { 0.0 } else { GAP };
        }
        if !self.label.is_empty() {
            let avail = (rect.right() - PAD_X - x).max(0.0);
            if avail > 1.0 {
                let label =
                    ellipsize_weighted(&self.label, avail, caption.size, weight::MEDIUM, ctx.text);
                ctx.label_left(x, cy, &label, caption.size, weight::MEDIUM, color);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use libluna_render::Scene;

    fn theme() -> Theme {
        Theme::light()
    }

    #[test]
    fn width_grows_with_dot_and_label() {
        let theme = theme();
        let text = TextEngine::system();
        let plain = Badge::new("OK");
        let with_dot = Badge::new("OK").dot(true);
        assert!(with_dot.width(&text, &theme) > plain.width(&text, &theme));
        assert!(Badge::new("").dot(true).width(&text, &theme) < plain.width(&text, &theme));
        let small = Badge::new("");
        assert_eq!(small.width(&text, &theme), PAD_X * 2.0);
    }

    #[test]
    fn height_follows_caption_metrics() {
        let mut theme = theme();
        let base = Badge::new("X").height(&theme);
        theme.typography.caption.line_height += 8.0;
        assert!(Badge::new("X").height(&theme) > base);
    }

    #[test]
    fn tones_use_semantic_colors() {
        let theme = theme();
        assert_eq!(
            Badge::new("A").tone(BadgeTone::Accent).color(&theme),
            theme.colors.accent
        );
        assert_eq!(
            Badge::new("A").tone(BadgeTone::Success).color(&theme),
            theme.colors.success
        );
        assert_eq!(
            Badge::new("A").tone(BadgeTone::Warning).color(&theme),
            theme.colors.warning
        );
        assert_eq!(
            Badge::new("A").tone(BadgeTone::Error).color(&theme),
            theme.colors.error
        );
        assert_eq!(Badge::new("A").color(&theme), theme.colors.dim_text);
    }

    #[test]
    fn paint_handles_empty_and_long_labels() {
        let theme = theme();
        let text = TextEngine::system();
        for badge in [
            Badge::new("Gotowe").tone(BadgeTone::Success).dot(true),
            Badge::new("").dot(true),
            Badge::new("Bardzo długi stan pakietu, który trzeba skrócić")
                .tone(BadgeTone::Warning)
                .dot(true),
        ] {
            let mut scene = Scene::new();
            let mut ctx = PaintCtx::new(&mut scene, &theme, &text);
            let rect = Rect::from_xywh(0.0, 0.0, 80.0, badge.height(&theme));
            badge.paint(&mut ctx, rect);
        }
    }
}
