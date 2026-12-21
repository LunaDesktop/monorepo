//! Glassmorphism helpers controlled by the `effects.glass` theme token.
//!
//! The renderer has no real backdrop blur, so the “frosted” look is built from layers:
//! soft radial color glows (concentric translucent circles), translucent surfaces from the
//! theme palette, a subtle drop shadow and a bright inner edge with a top sheen.
//! When `theme.glass == 0.0` every helper is a no-op and the classic flat UI stays unchanged.

use libluna_core::style::Appearance;
use libluna_core::{Color, Rect, Theme};

use crate::ctx::PaintCtx;

/// Whether the theme asks for glass surfaces.
pub fn enabled(theme: &Theme) -> bool {
    theme.glass > 0.01
}

/// Background of a unified window title bar (macOS-like): the same colour as the
/// window body instead of a separate header shade. With glassmorphism it is
/// transparent so the body's aurora backdrop shows through underneath.
pub fn header_bg(theme: &Theme) -> Color {
    if enabled(theme) {
        Color::TRANSPARENT
    } else {
        theme.colors.window_bg
    }
}

/// Draws a soft aurora-coloured backdrop over the base window background.
///
/// Call it after filling the window background and before drawing panels/content.
/// The heavy lifting lives in `libluna-render` so the platform can also apply it
/// automatically to every libLuna window.
pub fn paint_backdrop(ctx: &mut PaintCtx, rect: Rect) {
    let theme = *ctx.theme;
    ctx.scene.apply_glass_backdrop(rect, &theme);
}

/// Soft layered shadow below a translucent glass panel.
pub fn paint_panel_shadow(ctx: &mut PaintCtx, rect: Rect, radius: f64) {
    let strength = ctx.theme.glass.clamp(0.0, 1.0);
    if strength <= 0.01 {
        return;
    }
    let dark = ctx.theme.appearance == Appearance::Dark;
    let base = if dark { 0.14 } else { 0.065 } * strength;
    for i in 1..=3 {
        let grow = i as f64 * 2.0;
        let layer = Rect::from_xywh(
            rect.x() - grow * 0.4,
            rect.y() + 1.5 + grow * 0.45,
            rect.width() + grow * 0.8,
            rect.height() + grow * 0.8,
        );
        ctx.scene.fill_rounded_rect(
            layer,
            radius + grow * 0.5,
            Color::BLACK.with_alpha(base / i as f32),
        );
    }
}

/// Colour for elevated glass surfaces (popups, dialogs, menus): more opaque than regular
/// cards so text stays readable over busy content underneath.
pub fn frosted_bg(theme: &Theme, base: Color) -> Color {
    let strength = theme.glass.clamp(0.0, 1.0);
    if strength <= 0.01 {
        return base;
    }
    let dark = theme.appearance == Appearance::Dark;
    let target = theme.colors.window_bg.with_alpha(0.96);
    let mix = (if dark { 0.82 } else { 0.86 }) * strength;
    base.lerp(target, mix.clamp(0.0, 1.0))
}

/// Frosted glass panel (popup, dialog, menu): shadow, tinted translucent fill, border and
/// bright glass edge. With `theme.glass == 0` it behaves like a classic `card_bg` panel.
pub fn paint_frosted_panel(ctx: &mut PaintCtx, rect: Rect, radius: f64) {
    let theme = *ctx.theme;
    let glass = enabled(&theme);
    if glass {
        paint_panel_shadow(ctx, rect, radius);
    }
    let fill = frosted_bg(&theme, theme.colors.card_bg);
    ctx.scene.fill_rounded_rect(rect, radius, fill);
    ctx.scene
        .stroke_rounded_rect(rect, radius, 1.0, theme.colors.border);
    if glass {
        paint_panel_edge(ctx, rect, radius);
    }
}

/// Glass-aware card surface: frosted fill, soft shadow and bright rim when the
/// theme enables glass; a plain themed card otherwise. For custom-painted cards
/// that do not use the [`Surface`](crate::Surface) widget.
pub fn paint_glass_card(ctx: &mut PaintCtx, rect: Rect, radius: f64) {
    let theme = *ctx.theme;
    if enabled(&theme) {
        paint_panel_shadow(ctx, rect, radius);
        ctx.scene
            .fill_rounded_rect(rect, radius, theme.colors.card_bg);
        ctx.scene
            .stroke_rounded_rect(rect, radius, 1.0, theme.colors.border);
        paint_panel_edge(ctx, rect, radius);
    } else {
        ctx.scene
            .fill_rounded_rect(rect, radius, theme.colors.card_bg);
        ctx.scene
            .stroke_rounded_rect(rect, radius, 1.0, theme.colors.border);
    }
}

/// Bright inner edge and narrow top sheen that read as a glass rim.
pub fn paint_panel_edge(ctx: &mut PaintCtx, rect: Rect, radius: f64) {
    let strength = ctx.theme.glass.clamp(0.0, 1.0);
    if strength <= 0.01 || rect.width() < 4.0 || rect.height() < 4.0 {
        return;
    }
    let inner = Rect::from_xywh(
        rect.x() + 1.0,
        rect.y() + 1.0,
        (rect.width() - 2.0).max(0.0),
        (rect.height() - 2.0).max(0.0),
    );
    let inner_radius = (radius - 1.0).max(0.0);
    ctx.scene.stroke_rounded_rect(
        inner,
        inner_radius,
        1.0,
        Color::WHITE.with_alpha(0.11 * strength),
    );
    let sheen_w = (rect.width() - radius * 1.5).max(0.0);
    if sheen_w > 0.0 {
        ctx.scene.fill_rounded_rect(
            Rect::from_xywh(rect.x() + radius * 0.75, rect.y() + 1.0, sheen_w, 1.0),
            0.5,
            Color::WHITE.with_alpha(0.20 * strength),
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use libluna_render::{Scene, TextEngine};

    fn paint(theme: &Theme, f: impl Fn(&mut PaintCtx)) -> usize {
        let text = TextEngine::none();
        let mut scene = Scene::new();
        let mut ctx = PaintCtx {
            scene: &mut scene,
            theme,
            text: &text,
        };
        f(&mut ctx);
        scene.len()
    }

    #[test]
    fn header_bg_matches_body_unless_glass() {
        let theme = Theme::dark();
        assert_eq!(header_bg(&theme), theme.colors.window_bg);
        let mut glass = theme;
        glass.glass = 0.8;
        assert_eq!(header_bg(&glass).a, 0.0);
    }

    #[test]
    fn disabled_theme_draws_nothing() {
        let theme = Theme::dark();
        assert!(!enabled(&theme));
        let rect = Rect::from_xywh(0.0, 0.0, 400.0, 300.0);
        assert_eq!(
            paint(&theme, |ctx| {
                paint_backdrop(ctx, rect);
                paint_panel_shadow(ctx, rect, 12.0);
                paint_panel_edge(ctx, rect, 12.0);
            }),
            0
        );
    }

    #[test]
    fn glass_card_adds_shadow_and_edge_only_for_glass_themes() {
        let rect = Rect::from_xywh(0.0, 0.0, 400.0, 300.0);
        let plain = Theme::dark();
        let mut glass = plain;
        glass.glass = 0.8;
        let plain_commands = paint(&plain, |ctx| paint_glass_card(ctx, rect, 12.0));
        let glass_commands = paint(&glass, |ctx| paint_glass_card(ctx, rect, 12.0));
        assert!(glass_commands > plain_commands);
    }

    #[test]
    fn glass_theme_draws_backdrop_shadow_and_edge() {
        let mut theme = Theme::dark();
        theme.glass = 0.8;
        let rect = Rect::from_xywh(0.0, 0.0, 400.0, 300.0);
        assert!(enabled(&theme));
        assert!(paint(&theme, |ctx| paint_backdrop(ctx, rect)) > 0);
        assert!(paint(&theme, |ctx| paint_panel_shadow(ctx, rect, 12.0)) > 0);
        assert!(paint(&theme, |ctx| paint_panel_edge(ctx, rect, 12.0)) > 0);
    }
}
