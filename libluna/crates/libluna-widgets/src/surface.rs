//! Common libLuna surface for cards, popups and side panels.
//!
//! `Surface` does not impose content layout — it only provides a consistent background, radius
//! and border. Thanks to this, applications do not have to manually repeat theme tokens.

use libluna_core::{Insets, Rect, Theme};

use crate::ctx::PaintCtx;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SurfaceTone {
    View,
    Card,
    Elevated,
}

#[derive(Debug, Clone, Copy)]
pub struct Surface {
    tone: SurfaceTone,
    bordered: bool,
}

impl Surface {
    pub fn new(tone: SurfaceTone) -> Self {
        Self {
            tone,
            bordered: true,
        }
    }

    pub fn view() -> Self {
        Self::new(SurfaceTone::View)
    }

    pub fn card() -> Self {
        Self::new(SurfaceTone::Card)
    }

    pub fn elevated() -> Self {
        Self::new(SurfaceTone::Elevated)
    }

    pub fn bordered(mut self, bordered: bool) -> Self {
        self.bordered = bordered;
        self
    }

    pub fn tone(&self) -> SurfaceTone {
        self.tone
    }

    pub fn paint(&self, ctx: &mut PaintCtx, rect: Rect) {
        self.paint_with_alpha(ctx, rect, 1.0);
    }

    pub fn paint_with_alpha(&self, ctx: &mut PaintCtx, rect: Rect, alpha: f32) {
        let theme = *ctx.theme;
        let alpha = alpha.clamp(0.0, 1.0);
        let (color, radius) = match self.tone {
            SurfaceTone::View => (theme.colors.view_bg, theme.radius.medium),
            SurfaceTone::Card => (theme.colors.card_bg, theme.radius.large),
            SurfaceTone::Elevated => (theme.colors.card_bg, theme.radius.large),
        };
        ctx.scene
            .fill_rounded_rect(rect, radius, color.scale_alpha(alpha));
        if self.bordered {
            ctx.scene.stroke_rounded_rect(
                rect,
                radius,
                1.0,
                theme.colors.border.scale_alpha(alpha),
            );
        }
    }

    pub fn content_rect(&self, rect: Rect, theme: &Theme) -> Rect {
        rect.deflate(Insets::symmetric(theme.spacing.md, theme.spacing.md))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn content_rect_keeps_surface_padding() {
        let theme = Theme::light();
        let rect = Rect::from_xywh(0.0, 0.0, 200.0, 100.0);
        let content = Surface::card().content_rect(rect, &theme);
        assert_eq!(content.x(), theme.spacing.md);
        assert_eq!(content.width(), 200.0 - 2.0 * theme.spacing.md);
    }
}
