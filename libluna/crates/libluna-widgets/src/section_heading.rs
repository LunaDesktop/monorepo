//! `SectionHeading` — accent bar + section title (optional right-aligned subtitle).
//!
//! Shared heading used by documentation pages, settings sections and welcome screens so the
//! accent marker and typography stay consistent across libLuna applications.
//!
//! Immediate widget: [`SectionHeading::paint`] draws into the given rectangle.

use libluna_core::style::weight;
use libluna_core::{Rect, Theme};

use crate::ctx::PaintCtx;

/// Heading with a short accent bar on the left and optional muted subtitle on the right.
#[derive(Debug, Clone, Default)]
pub struct SectionHeading {
    title: String,
    subtitle: Option<String>,
}

impl SectionHeading {
    pub fn new(title: impl Into<String>) -> Self {
        Self {
            title: title.into(),
            subtitle: None,
        }
    }

    /// Optional secondary text shown right-aligned in the caption style.
    pub fn subtitle(mut self, subtitle: impl Into<String>) -> Self {
        self.subtitle = Some(subtitle.into());
        self
    }

    pub fn title(&self) -> &str {
        &self.title
    }

    pub fn subtitle_text(&self) -> Option<&str> {
        self.subtitle.as_deref()
    }

    /// Height needed for the heading row.
    pub fn height(&self, theme: &Theme) -> f64 {
        (theme.typography.heading.size * 1.7).max(24.0)
    }

    /// Paints the accent bar, title and optional subtitle.
    pub fn paint(&self, ctx: &mut PaintCtx, rect: Rect) {
        let theme = *ctx.theme;
        let bar_h = (theme.typography.heading.size * 0.9).clamp(12.0, 18.0);
        let bar = Rect::from_xywh(rect.x(), rect.center().y - bar_h / 2.0, 4.0, bar_h);
        ctx.scene.fill_rounded_rect(bar, 2.0, theme.colors.accent);
        let title_x = rect.x() + 14.0;
        let subtitle_w = self.subtitle.as_deref().map_or(0.0, |subtitle| {
            ctx.measure(subtitle, theme.typography.caption.size, weight::NORMAL) + 12.0
        });
        let title_max = (rect.right() - title_x - subtitle_w).max(20.0);
        ctx.label_left_fit(
            title_x,
            rect.center().y,
            &self.title,
            theme.typography.heading.size,
            weight::BOLD,
            theme.colors.text,
            title_max,
        );
        if let Some(subtitle) = self.subtitle.as_deref() {
            let avail = (rect.right() - title_x).max(0.0);
            ctx.label_right_fit(
                rect.right(),
                rect.center().y,
                subtitle,
                theme.typography.caption.size,
                weight::NORMAL,
                theme.colors.dim_text,
                avail.min(subtitle_w),
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use libluna_render::{Scene, TextEngine};

    #[test]
    fn stores_title_and_subtitle() {
        let heading = SectionHeading::new("Preview").subtitle("live");
        assert_eq!(heading.title(), "Preview");
        assert_eq!(heading.subtitle_text(), Some("live"));
        assert!(heading.height(&Theme::dark()) >= 24.0);
    }

    #[test]
    fn paints_bar_and_text() {
        let theme = Theme::light();
        let text = TextEngine::none();
        let mut scene = Scene::new();
        let mut ctx = PaintCtx::new(&mut scene, &theme, &text);
        SectionHeading::new("How to use")
            .subtitle("immediate")
            .paint(&mut ctx, Rect::from_xywh(0.0, 0.0, 300.0, 28.0));
        assert!(!scene.is_empty());
    }
}
