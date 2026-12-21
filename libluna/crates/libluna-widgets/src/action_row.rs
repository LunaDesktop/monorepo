//! `ActionRow` — settings row: title (and subtitle) on the left, control area on the right.
//!
//! Immediate widget: draws the row text and returns the [`Rect`] for the control (`suffix`), which
//! the application places. Padding comes from theme tokens ([`ActionRowMetrics`](libluna_core::ActionRowMetrics)).

use libluna_core::style::weight;
use libluna_core::{Rect, Theme};

use crate::ctx::PaintCtx;

/// Action row (setting).
#[derive(Debug, Clone, Default)]
pub struct ActionRow {
    title: String,
    subtitle: Option<String>,
    /// Extra space on the left (for a leading icon tile).
    leading: f64,
}

impl ActionRow {
    pub fn new(title: impl Into<String>) -> Self {
        Self {
            title: title.into(),
            subtitle: None,
            leading: 0.0,
        }
    }

    pub fn subtitle(mut self, subtitle: impl Into<String>) -> Self {
        self.subtitle = Some(subtitle.into());
        self
    }

    /// Reserves `width` logical pixels on the left for a leading graphic (icon tile, avatar…).
    pub fn leading(mut self, width: f64) -> Self {
        self.leading = width.max(0.0);
        self
    }

    pub fn leading_width(&self) -> f64 {
        self.leading
    }

    pub fn title(&self) -> &str {
        &self.title
    }

    pub fn subtitle_text(&self) -> Option<&str> {
        self.subtitle.as_deref()
    }

    /// Control area (right side) of the given width.
    pub fn suffix_rect(&self, rect: Rect, theme: &Theme, suffix_width: f64) -> Rect {
        let pad = theme.metrics.row.pad_x;
        Rect::from_xywh(
            rect.right() - pad - suffix_width,
            rect.y(),
            suffix_width,
            rect.height(),
        )
    }

    /// Draws the title (and subtitle); returns the area for the control.
    pub fn paint(&self, ctx: &mut PaintCtx, rect: Rect, suffix_width: f64) -> Rect {
        let theme = *ctx.theme;
        let pad = theme.metrics.row.pad_x;
        let x = rect.x() + pad + self.leading;
        match &self.subtitle {
            Some(subtitle) => {
                // Odstęp zależy od rozmiaru tekstu — przy skali dostępności (150 %)
                // stały `gap` powodowałby nachodzenie tytułu na podtytuł.
                let title_size = theme.typography.body.size;
                let subtitle_size = theme.typography.caption.size;
                let gap = theme
                    .metrics
                    .row
                    .gap
                    .max((title_size + subtitle_size) * 0.12);
                ctx.label_left(
                    x,
                    rect.center().y - (subtitle_size + gap) / 2.0,
                    &self.title,
                    title_size,
                    weight::NORMAL,
                    theme.colors.text,
                );
                ctx.label_left(
                    x,
                    rect.center().y + (title_size + gap) / 2.0,
                    subtitle,
                    subtitle_size,
                    weight::NORMAL,
                    theme.colors.dim_text,
                );
            }
            None => ctx.label_left(
                x,
                rect.center().y,
                &self.title,
                theme.typography.body.size,
                weight::NORMAL,
                theme.colors.text,
            ),
        }
        self.suffix_rect(rect, &theme, suffix_width)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn suffix_is_right_aligned_with_padding() {
        let theme = Theme::light();
        let row = ActionRow::new("Motyw");
        let rect = Rect::from_xywh(0.0, 0.0, 300.0, 56.0);
        let s = row.suffix_rect(rect, &theme, 120.0);
        assert!((s.right() - (rect.right() - theme.metrics.row.pad_x)).abs() < 1e-9);
        assert!((s.width() - 120.0).abs() < 1e-9);
        assert!((s.height() - rect.height()).abs() < 1e-9);
    }

    #[test]
    fn subtitle_builder() {
        let row = ActionRow::new("Sieć").subtitle("Włączone");
        assert_eq!(row.title(), "Sieć");
        assert_eq!(row.subtitle_text(), Some("Włączone"));
    }
}
