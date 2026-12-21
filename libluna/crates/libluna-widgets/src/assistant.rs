//! `Assistant` — step wizard (GTK4): header with title and indicator, content, footer with actions.
//!
//! Immediate widget: it holds the list of steps and the current index. It draws the chrome (header, progress
//! dots, footer with buttons); the application draws the step content in [`Assistant::content_rect`].

use libluna_core::style::weight;
use libluna_core::{Rect, Theme};
#[cfg(test)]
use libluna_render::TextEngine;
use libluna_render::TextLayout;

use crate::button::{Button, ButtonVariant};
use crate::ctx::PaintCtx;

/// Step wizard.
#[derive(Debug, Clone, Default)]
pub struct Assistant {
    steps: Vec<String>,
    current: usize,
}

impl Assistant {
    pub fn new<I, S>(steps: I) -> Self
    where
        I: IntoIterator<Item = S>,
        S: Into<String>,
    {
        Self {
            steps: steps.into_iter().map(Into::into).collect(),
            current: 0,
        }
    }

    pub fn count(&self) -> usize {
        self.steps.len()
    }

    pub fn current(&self) -> usize {
        self.current
    }

    pub fn title(&self) -> &str {
        self.steps
            .get(self.current)
            .map(String::as_str)
            .unwrap_or("")
    }

    pub fn set_current(&mut self, index: usize) {
        if !self.steps.is_empty() {
            self.current = index.min(self.steps.len() - 1);
        }
    }

    pub fn next(&mut self) {
        self.set_current(self.current + 1);
    }

    pub fn prev(&mut self) {
        self.current = self.current.saturating_sub(1);
    }

    pub fn is_first(&self) -> bool {
        self.current == 0
    }

    pub fn is_last(&self) -> bool {
        self.steps.is_empty() || self.current + 1 >= self.steps.len()
    }

    pub fn header_height(&self, theme: &Theme) -> f64 {
        theme.typography.body.line_height + theme.spacing.md * 2.0
    }

    pub fn footer_height(&self, theme: &Theme) -> f64 {
        theme.metrics.button.height + theme.spacing.md * 2.0
    }

    /// Header rectangle (top part).
    pub fn header_rect(&self, rect: Rect, theme: &Theme) -> Rect {
        Rect::from_xywh(rect.x(), rect.y(), rect.width(), self.header_height(theme))
    }

    /// Footer rectangle (bottom part).
    pub fn footer_rect(&self, rect: Rect, theme: &Theme) -> Rect {
        let h = self.footer_height(theme);
        Rect::from_xywh(rect.x(), rect.bottom() - h, rect.width(), h)
    }

    /// Step content area (between the header and footer).
    pub fn content_rect(&self, rect: Rect, theme: &Theme) -> Rect {
        let top = self.header_height(theme);
        let bottom = self.footer_height(theme);
        Rect::from_xywh(
            rect.x(),
            rect.y() + top,
            rect.width(),
            (rect.height() - top - bottom).max(0.0),
        )
    }

    /// Progress dot rectangles (centered in the header).
    pub fn indicator_rects(&self, rect: Rect, theme: &Theme) -> Vec<Rect> {
        let w = self.header_rect(rect, theme);
        let d = 8.0;
        let gap = theme.spacing.sm;
        let n = self.steps.len();
        if n == 0 {
            return Vec::new();
        }
        let total = n as f64 * d + (n as f64 - 1.0) * gap;
        let mut x = w.center().x - total / 2.0;
        (0..n)
            .map(|_| {
                let r = Rect::from_xywh(x, w.bottom() - theme.spacing.sm - d, d, d);
                x += d + gap;
                r
            })
            .collect()
    }

    /// `[cancel, next/finish]` rectangles in the footer (according to button widths).
    pub fn buttons(
        &self,
        rect: Rect,
        text: &dyn TextLayout,
        theme: &Theme,
        cancel_label: &str,
        next_label: &str,
    ) -> [Rect; 2] {
        let f = self.footer_rect(rect, theme);
        let cy = f.center().y;
        let h = theme.metrics.button.height;
        let pad = (theme.spacing.lg * 1.5).max(24.0);
        let next_w = Button::new(next_label).width(text, theme);
        let cancel_w = Button::new(cancel_label).width(text, theme);
        let next = Rect::from_xywh(f.right() - pad - next_w, cy - h / 2.0, next_w, h);
        let cancel = Rect::from_xywh(
            next.x() - theme.spacing.sm - cancel_w,
            cy - h / 2.0,
            cancel_w,
            h,
        );
        [cancel, next]
    }

    /// Draws the wizard chrome and footer buttons.
    pub fn paint(&self, ctx: &mut PaintCtx, rect: Rect, cancel_label: &str, next_label: &str) {
        let theme = *ctx.theme;
        let colors = theme.colors;
        let header = self.header_rect(rect, &theme);
        let pad = 20.0;

        // Tytuł kroku po lewej.
        ctx.label_left_fit(
            header.x() + pad,
            header.center().y,
            self.title(),
            theme.typography.heading.size,
            weight::BOLD,
            colors.text,
            (header.width() * 0.5).max(80.0),
        );

        // Postęp po prawej: licznik i kawałki paska.
        let n = self.steps.len();
        if n > 0 {
            let seg_w = 14.0;
            let seg_h = 4.0;
            let gap = 4.0;
            let total = n as f64 * seg_w + (n as f64 - 1.0) * gap;
            let right = header.right() - pad;
            let mut x = right - total;
            let cy = header.center().y;
            for i in 0..n {
                let color = if i == self.current {
                    colors.accent
                } else if i < self.current {
                    colors.accent.scale_alpha(0.45)
                } else {
                    colors.border
                };
                ctx.scene.fill_rounded_rect(
                    Rect::from_xywh(x, cy - seg_h / 2.0, seg_w, seg_h),
                    seg_h / 2.0,
                    color,
                );
                x += seg_w + gap;
            }
            let counter = format!("{} / {}", self.current + 1, n);
            ctx.label_right(
                right - total - 12.0,
                cy,
                &counter,
                theme.typography.caption.size,
                weight::NORMAL,
                colors.dim_text,
            );
        }

        // Stopka.
        let footer = self.footer_rect(rect, &theme);
        ctx.scene.fill_rect(footer, colors.shade);
        ctx.scene.fill_rect(
            Rect::from_xywh(footer.x(), footer.y(), footer.width(), 1.0),
            colors.border,
        );

        let text = ctx.text;
        let [cancel, next] = self.buttons(rect, text, &theme, cancel_label, next_label);
        Button::new(cancel_label).paint(ctx, cancel);
        Button::new(next_label)
            .variant(ButtonVariant::Suggested)
            .paint(ctx, next);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rect() -> Rect {
        Rect::from_xywh(0.0, 0.0, 400.0, 300.0)
    }

    #[test]
    fn navigation_is_clamped() {
        let mut a = Assistant::new(["Jeden", "Dwa", "Trzy"]);
        assert!(a.is_first());
        assert_eq!(a.title(), "Jeden");
        a.prev();
        assert_eq!(a.current(), 0);
        a.next();
        a.next();
        assert!(a.is_last());
        assert_eq!(a.title(), "Trzy");
        a.next();
        assert_eq!(a.current(), 2);
    }

    #[test]
    fn regions_stack_without_overlap() {
        let theme = Theme::light();
        let a = Assistant::new(["A", "B"]);
        let header = a.header_rect(rect(), &theme);
        let content = a.content_rect(rect(), &theme);
        let footer = a.footer_rect(rect(), &theme);
        assert_eq!(content.y(), header.bottom());
        assert_eq!(content.bottom(), footer.y());
        assert!((footer.bottom() - 300.0).abs() < 1e-9);
    }

    #[test]
    fn indicator_has_one_dot_per_step_centered() {
        let theme = Theme::light();
        let a = Assistant::new(["A", "B", "C"]);
        let dots = a.indicator_rects(rect(), &theme);
        assert_eq!(dots.len(), 3);
        let center = (dots[0].center().x + dots[2].center().x) / 2.0;
        assert!((center - 200.0).abs() < 1e-9);
    }

    #[test]
    fn buttons_sit_at_footer_right() {
        let theme = Theme::light();
        let text = TextEngine::system();
        let a = Assistant::new(["A"]);
        let [cancel, next] = a.buttons(rect(), &text, &theme, "Anuluj", "Dalej");
        assert!(next.right() <= 400.0);
        assert!(cancel.right() < next.x());
        assert_eq!(next.height(), theme.metrics.button.height);
    }
}
