//! `CodeBlock` — read-only code snippet with line numbers and light token coloring.
//!
//! Used by documentation, demo pages and about screens. The block handles its own background,
//! border, clipping, line wrapping to the available width and basic syntax coloring, so
//! applications do not duplicate code rendering.
//!
//! Immediate widget: [`CodeBlock::height`] computes the required height and [`CodeBlock::paint`]
//! draws it in the given rectangle.

use libluna_core::style::weight;
use libluna_core::{Color, Rect, Theme};

use crate::ctx::PaintCtx;
use crate::display::ellipsize_weighted;

/// Inner padding of a code block (logical pixels).
pub const CODE_BLOCK_PAD: f64 = 14.0;

/// Read-only code block.
#[derive(Debug, Clone)]
pub struct CodeBlock {
    code: String,
    line_numbers: bool,
}

impl CodeBlock {
    pub fn new(code: impl Into<String>) -> Self {
        Self {
            code: code.into(),
            line_numbers: true,
        }
    }

    pub fn line_numbers(mut self, line_numbers: bool) -> Self {
        self.line_numbers = line_numbers;
        self
    }

    pub fn code(&self) -> &str {
        &self.code
    }

    pub fn has_line_numbers(&self) -> bool {
        self.line_numbers
    }

    /// Height of one code line from the theme typography.
    pub fn line_height(&self, theme: &Theme) -> f64 {
        (theme.typography.caption.size + 5.0).max(16.0)
    }

    /// Height needed for the whole snippet (including padding).
    pub fn height(&self, theme: &Theme) -> f64 {
        let lines = self.line_count();
        lines as f64 * self.line_height(theme) + 2.0 * CODE_BLOCK_PAD
    }

    fn line_count(&self) -> usize {
        self.code.lines().count().max(1)
    }

    /// Paints the block: surface, border, clipped code with line numbers and token colors.
    pub fn paint(&self, ctx: &mut PaintCtx, rect: Rect) {
        if rect.width() < 4.0 || rect.height() < 4.0 {
            return;
        }
        let theme = *ctx.theme;
        let radius = theme.radius.medium;
        ctx.scene
            .fill_rounded_rect(rect, radius, theme.colors.shade.scale_alpha(0.7));
        ctx.scene
            .stroke_rounded_rect(rect, radius, 1.0, theme.colors.border);
        ctx.scene.push_clip(rect);

        let size = (theme.typography.caption.size - 0.5).max(10.0);
        let line_h = self.line_height(&theme);
        let number_w = if self.line_numbers { 26.0 } else { 0.0 };
        let number_x = rect.x() + CODE_BLOCK_PAD + number_w - 8.0;
        let code_x = rect.x() + CODE_BLOCK_PAD + number_w;
        let max_w = (rect.right() - CODE_BLOCK_PAD - code_x).max(20.0);

        for (index, line) in self.code.lines().enumerate() {
            let cy = rect.y() + CODE_BLOCK_PAD + line_h / 2.0 + index as f64 * line_h;
            if cy + line_h / 2.0 > rect.bottom() + 0.5 {
                break;
            }
            if self.line_numbers {
                ctx.label_right(
                    number_x,
                    cy,
                    &(index + 1).to_string(),
                    (size - 1.0).max(9.0),
                    weight::NORMAL,
                    theme.colors.dim_text.scale_alpha(0.55),
                );
            }
            paint_code_line(ctx, code_x, cy, line, size, max_w);
        }
        ctx.scene.pop_clip();
    }
}

fn paint_code_line(ctx: &mut PaintCtx, x: f64, cy: f64, line: &str, size: f64, max_w: f64) {
    let theme = *ctx.theme;
    if line.trim_start().starts_with("//") {
        let text = ellipsize_weighted(line, max_w, size, weight::NORMAL, ctx.text);
        ctx.label_left(x, cy, &text, size, weight::NORMAL, theme.colors.dim_text);
        return;
    }
    let mut cx = x;
    for token in line.split_inclusive(' ') {
        if cx >= x + max_w {
            break;
        }
        let full_w = ctx.measure(token, size, weight::NORMAL);
        let trimmed = token.trim_end();
        let color = if is_keyword(trimmed.trim()) {
            theme.colors.accent
        } else if trimmed.trim().starts_with('"') {
            theme.colors.success
        } else {
            theme.colors.text
        };
        let remaining = x + max_w - cx;
        let shown = ellipsize_weighted(trimmed, remaining, size, weight::NORMAL, ctx.text);
        let shown_w = ctx.measure(&shown, size, weight::NORMAL);
        ctx.label_left(cx, cy, &shown, size, weight::NORMAL, color);
        cx += if shown == trimmed { full_w } else { shown_w };
        if shown != trimmed {
            break;
        }
    }
}

fn is_keyword(token: &str) -> bool {
    matches!(
        token,
        "let"
            | "mut"
            | "if"
            | "else"
            | "for"
            | "in"
            | "use"
            | "fn"
            | "match"
            | "impl"
            | "pub"
            | "true"
            | "false"
            | "self"
            | "Some"
            | "None"
            | "new"
            | "return"
            | "struct"
            | "enum"
    )
}

/// Token color helper exposed for callers that want to reuse the same palette.
pub fn code_token_color(token: &str, theme: &Theme) -> Color {
    let trimmed = token.trim();
    if trimmed.starts_with("//") {
        theme.colors.dim_text
    } else if is_keyword(trimmed) {
        theme.colors.accent
    } else if trimmed.starts_with('"') {
        theme.colors.success
    } else {
        theme.colors.text
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use libluna_render::{Scene, TextEngine};

    #[test]
    fn height_matches_line_count() {
        let theme = Theme::dark();
        let block = CodeBlock::new("let a = 1;\nlet b = 2;");
        let line_h = block.line_height(&theme);
        assert!((block.height(&theme) - (2.0 * line_h + 2.0 * CODE_BLOCK_PAD)).abs() < 1e-9);
    }

    #[test]
    fn paints_code_and_line_numbers() {
        let theme = Theme::light();
        let text = TextEngine::none();
        let mut scene = Scene::new();
        let mut ctx = PaintCtx::new(&mut scene, &theme, &text);
        let block = CodeBlock::new("// comment\nlet button = Button::new(\"OK\");");
        let rect = Rect::from_xywh(0.0, 0.0, 320.0, 80.0);
        block.paint(&mut ctx, rect);
        assert!(!scene.is_empty());
        assert_eq!(block.line_count(), 2);
        assert!(block.has_line_numbers());
    }

    #[test]
    fn token_colors_are_consistent() {
        let theme = Theme::dark();
        assert_eq!(code_token_color("let", &theme), theme.colors.accent);
        assert_eq!(code_token_color("\"text\"", &theme), theme.colors.success);
        assert_eq!(code_token_color("// x", &theme), theme.colors.dim_text);
        assert_eq!(code_token_color("value", &theme), theme.colors.text);
    }
}
