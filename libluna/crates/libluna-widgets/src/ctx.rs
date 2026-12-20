//! Shared widget drawing context: scene + theme + text engine.
//!
//! Widgets do not create their own scene — they draw into the provided [`Scene`]. `PaintCtx`
//! provides convenient shortcuts for doing so (text measurement and output).

use libluna_core::style::{weight, FontStyle};
use libluna_core::{Color, Point, Rect, Theme};
use libluna_render::{Scene, TextLayout, TextRun};

use crate::display::{ellipsize_weighted, wrap_text};

/// Context passed to widget `paint`.
pub struct PaintCtx<'a> {
    pub scene: &'a mut Scene,
    pub theme: &'a Theme,
    pub text: &'a dyn TextLayout,
}

impl<'a> PaintCtx<'a> {
    pub fn new(scene: &'a mut Scene, theme: &'a Theme, text: &'a dyn TextLayout) -> Self {
        Self { scene, theme, text }
    }

    /// String width in logical pixels.
    pub fn measure(&self, s: &str, size: f64, weight: u16) -> f64 {
        self.text.measure(s, size, weight).width
    }

    /// String width for a style from the theme.
    pub fn measure_style(&self, s: &str, style: FontStyle) -> f64 {
        self.measure(s, style.size, style.weight)
    }

    /// Draws a string; `baseline_y` is the baseline.
    pub fn label(
        &mut self,
        x: f64,
        baseline_y: f64,
        s: &str,
        size: f64,
        weight: u16,
        color: Color,
    ) {
        self.scene.text(
            TextRun::new(Point::new(x, baseline_y), s, size)
                .with_weight(weight)
                .with_color(color),
        );
    }

    /// String left-aligned, vertically centered at `cy`.
    pub fn label_left(&mut self, x: f64, cy: f64, s: &str, size: f64, weight: u16, color: Color) {
        self.label(x, cy + size * 0.35, s, size, weight, color);
    }

    /// Like [`PaintCtx::label`], with selection of italic variant.
    #[allow(clippy::too_many_arguments)]
    pub fn label_styled(
        &mut self,
        x: f64,
        baseline_y: f64,
        s: &str,
        size: f64,
        weight: u16,
        italic: bool,
        color: Color,
    ) {
        self.scene.text(
            TextRun::new(Point::new(x, baseline_y), s, size)
                .with_weight(weight)
                .with_italic(italic)
                .with_color(color),
        );
    }

    /// String left-aligned, vertically centered at `cy`, and with italic variant.
    #[allow(clippy::too_many_arguments)]
    pub fn label_left_styled(
        &mut self,
        x: f64,
        cy: f64,
        s: &str,
        size: f64,
        weight: u16,
        italic: bool,
        color: Color,
    ) {
        self.label_styled(x, cy + size * 0.35, s, size, weight, italic, color);
    }

    /// String centered horizontally at `cx` and vertically at `cy`.
    pub fn label_center(
        &mut self,
        cx: f64,
        cy: f64,
        s: &str,
        size: f64,
        weight: u16,
        color: Color,
    ) {
        let w = self.measure(s, size, weight);
        self.label(cx - w / 2.0, cy + size * 0.35, s, size, weight, color);
    }

    /// String right-aligned (end at `right_x`), centered at `cy`.
    pub fn label_right(
        &mut self,
        right_x: f64,
        cy: f64,
        s: &str,
        size: f64,
        weight: u16,
        color: Color,
    ) {
        let w = self.measure(s, size, weight);
        self.label_left(right_x - w, cy, s, size, weight, color);
    }

    /// Like [`PaintCtx::label_left`], but the string is truncated with an ellipsis to
    /// `max_width`. Returns the actual width.
    pub fn label_left_fit(
        &mut self,
        x: f64,
        cy: f64,
        s: &str,
        size: f64,
        font_weight: u16,
        color: Color,
        max_width: f64,
    ) -> f64 {
        let fitted = ellipsize_weighted(s, max_width, size, font_weight, self.text);
        let width = self.measure(&fitted, size, font_weight);
        self.label_left(x, cy, &fitted, size, font_weight, color);
        width
    }

    /// Like [`PaintCtx::label_right`], but the string is truncated with an ellipsis to
    /// `max_width`. Returns the actual width.
    pub fn label_right_fit(
        &mut self,
        right_x: f64,
        cy: f64,
        s: &str,
        size: f64,
        font_weight: u16,
        color: Color,
        max_width: f64,
    ) -> f64 {
        let fitted = ellipsize_weighted(s, max_width, size, font_weight, self.text);
        let width = self.measure(&fitted, size, font_weight);
        self.label_right(right_x, cy, &fitted, size, font_weight, color);
        width
    }

    /// Draws a paragraph wrapped to the width of `rect` and clipped to its bounds.
    ///
    /// Long words (paths, URLs) are broken by characters. When the text does not fit
    /// within `max_lines` or the height, the last line gets an ellipsis.
    /// Returns the height occupied by the drawn lines.
    pub fn paragraph(
        &mut self,
        rect: Rect,
        text: &str,
        size: f64,
        line_height: f64,
        font_weight: u16,
        color: Color,
        max_lines: usize,
    ) -> f64 {
        if text.is_empty()
            || rect.width() <= 0.0
            || rect.height() <= 0.0
            || line_height <= 0.0
            || max_lines == 0
        {
            return 0.0;
        }
        let lines = wrap_text(text, rect.width(), size, font_weight, self.text);
        if lines.is_empty() {
            return 0.0;
        }
        let by_height = (rect.height() / line_height).floor().max(1.0) as usize;
        let limit = max_lines.min(by_height).max(1);
        let truncated = lines.len() > limit;

        // Clip jest częścią kontraktu: nawet pojedynczy znak szerszy od ramki
        // nie może wyjść na zewnątrz.
        self.scene.push_clip(rect);
        let mut drawn = 0;
        for (index, line) in lines.iter().take(limit).enumerate() {
            let line = if truncated && index + 1 == limit {
                ellipsize_weighted(
                    &format!("{line}…"),
                    rect.width(),
                    size,
                    font_weight,
                    self.text,
                )
            } else {
                line.clone()
            };
            self.label_left(
                rect.x(),
                rect.y() + line_height * (index as f64 + 0.5),
                &line,
                size,
                font_weight,
                color,
            );
            drawn += 1;
        }
        self.scene.pop_clip();
        drawn as f64 * line_height
    }

    /// Default theme text color.
    pub fn text_color(&self) -> Color {
        self.theme.colors.text
    }

    /// Theme accent color.
    pub fn accent(&self) -> Color {
        self.theme.colors.accent
    }

    /// Secondary text color.
    pub fn dim_text(&self) -> Color {
        self.theme.colors.dim_text
    }

    /// Default body text style.
    pub fn body(&self) -> FontStyle {
        self.theme.typography.body
    }

    /// Default “active” weight.
    pub fn medium_weight(&self) -> u16 {
        weight::MEDIUM
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use libluna_render::{TextLayout, TextSize};

    struct FixedLayout;

    impl TextLayout for FixedLayout {
        fn measure(&self, text: &str, size: f64, _weight: u16) -> TextSize {
            TextSize::new(text.chars().count() as f64 * size * 0.5, size * 1.2)
        }

        fn measure_style(&self, text: &str, size: f64, weight: u16, _italic: bool) -> TextSize {
            self.measure(text, size, weight)
        }
    }

    #[test]
    fn paint_ctx_and_widgets_work_with_abstract_text_layout() {
        let theme = Theme::light();
        let layout = FixedLayout;
        let mut scene = Scene::new();
        let mut ctx = PaintCtx::new(&mut scene, &theme, &layout);
        assert_eq!(ctx.measure("abcd", 10.0, 400), 20.0);
        ctx.label_left(0.0, 10.0, "Save", 12.0, 400, theme.colors.text);
        assert!(!scene.is_empty());

        let button = crate::Button::new("Save");
        let width = button.width(&layout, &theme);
        assert!(width > 0.0);
        let mut scene = Scene::new();
        let mut ctx = PaintCtx::new(&mut scene, &theme, &layout);
        button.paint(
            &mut ctx,
            Rect::from_xywh(0.0, 0.0, width, theme.metrics.button.height),
        );
        assert!(!scene.is_empty());
    }
}
