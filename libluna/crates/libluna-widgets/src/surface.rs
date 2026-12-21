//! Common libLuna surface for cards, popups and side panels.
//!
//! `Surface` does not impose content layout — it only provides a consistent background, radius
//! and border. Thanks to this, applications do not have to manually repeat theme tokens.

use libluna_core::{Color, Insets, Rect, Size, Theme};

use crate::ctx::PaintCtx;

/// Color of an inner panel inside a card.
///
/// Uses the card background with a subtle shade overlay instead of `view_bg`: in dark
/// themes `view_bg` is darker than cards and turns inner groups into black holes, while
/// this stays slightly lifted (dark) or slightly recessed (light) in both modes.
fn inner_surface_color(theme: &Theme) -> Color {
    let base = theme.colors.card_bg;
    let shade = theme.colors.shade;
    let t = (shade.a * 0.65).clamp(0.0, 1.0);
    let fill = Color::rgba(
        base.r + (shade.r - base.r) * t,
        base.g + (shade.g - base.g) * t,
        base.b + (shade.b - base.b) * t,
        base.a,
    );
    if crate::glass::enabled(theme) {
        crate::glass::frosted_bg(theme, fill)
    } else {
        fill
    }
}

/// Inner panel surface used inside cards (form groups, list boxes, callouts).
///
/// Subtle card-relative fill with a soft border; frosted on glass themes.
pub fn paint_inner_surface(ctx: &mut PaintCtx, rect: Rect, radius: f64) {
    let theme = *ctx.theme;
    let fill = inner_surface_color(&theme);
    ctx.scene.fill_rounded_rect(rect, radius, fill);
    ctx.scene
        .stroke_rounded_rect(rect, radius, 1.0, theme.colors.border.scale_alpha(0.65));
}

/// Dimming scrim behind modal dialogs.
pub fn paint_scrim(ctx: &mut PaintCtx, size: Size) {
    let theme = *ctx.theme;
    ctx.scene.fill_rect(
        Rect::from_size(size),
        Color::rgba(0.0, 0.0, 0.0, theme.metrics.sheet.scrim as f32),
    );
}

/// Centered modal rectangle clamped to the window with a 16 px margin.
pub fn centered_modal(size: Size, width: f64, height: f64) -> Rect {
    let width = width.min((size.width - 32.0).max(0.0)).max(0.0);
    let height = height.min((size.height - 32.0).max(0.0)).max(0.0);
    Rect::from_xywh(
        (size.width - width) / 2.0,
        (size.height - height) / 2.0,
        width,
        height,
    )
}

/// Paints the scrim and a centered frosted modal card; returns the card rect.
pub fn paint_modal_card(ctx: &mut PaintCtx, size: Size, width: f64, height: f64) -> Rect {
    let card = centered_modal(size, width, height);
    paint_scrim(ctx, size);
    let radius = ctx.theme.radius.large;
    crate::glass::paint_frosted_panel(ctx, card, radius);
    card
}

/// Standard close (×) button for modal headers.
pub fn paint_close_button(ctx: &mut PaintCtx, rect: Rect, hovered: bool) {
    let mut button = crate::icon_button::IconButton::new(crate::icon::IconName::Close);
    button.set_hovered(hovered);
    button.paint(ctx, rect);
}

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
        // Glass themes: elevated surfaces (popups/dialogs) get a frosted base so text
        // stays readable over busy content underneath; in-window cards stay translucent
        // so the aurora backdrop shows through.
        let color = match self.tone {
            SurfaceTone::View | SurfaceTone::Card => color,
            SurfaceTone::Elevated => crate::glass::frosted_bg(&theme, color),
        };
        if crate::glass::enabled(&theme) {
            crate::glass::paint_panel_shadow(ctx, rect, radius);
        }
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
        if crate::glass::enabled(&theme) {
            crate::glass::paint_panel_edge(ctx, rect, radius);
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

    #[test]
    fn modal_helpers_center_and_clamp() {
        let card = centered_modal(Size::new(900.0, 700.0), 500.0, 360.0);
        assert_eq!(card.width(), 500.0);
        assert_eq!(card.height(), 360.0);
        assert_eq!(card.center().x, 450.0);
        assert_eq!(card.center().y, 350.0);
        let small = centered_modal(Size::new(300.0, 240.0), 500.0, 360.0);
        assert!(small.width() <= 300.0 && small.height() <= 240.0);
    }

    #[test]
    fn inner_surface_stays_visible_in_both_modes() {
        let dark = Theme::dark();
        let dark_fill = inner_surface_color(&dark);
        assert!(
            dark_fill.luminance() > dark.colors.card_bg.luminance(),
            "inner panel should be slightly lifted in dark mode"
        );
        assert!(
            dark_fill.luminance() < dark.colors.text.luminance(),
            "inner panel must not turn white in dark mode"
        );
        let light = Theme::light();
        let light_fill = inner_surface_color(&light);
        assert!(
            light_fill.luminance() < light.colors.card_bg.luminance(),
            "inner panel should be slightly recessed in light mode"
        );
    }

    #[test]
    fn shared_style_helpers_paint() {
        use libluna_render::{Scene, TextEngine};
        let theme = Theme::dark();
        let text = TextEngine::none();
        let mut scene = Scene::new();
        let mut ctx = PaintCtx::new(&mut scene, &theme, &text);
        let rect = Rect::from_xywh(20.0, 20.0, 200.0, 80.0);
        paint_inner_surface(&mut ctx, rect, theme.radius.medium);
        let modal = paint_modal_card(&mut ctx, Size::new(600.0, 500.0), 400.0, 260.0);
        paint_close_button(
            &mut ctx,
            Rect::from_xywh(modal.right() - 30.0, modal.y() + 8.0, 24.0, 24.0),
            true,
        );
        assert!(!scene.is_empty());
    }
}
