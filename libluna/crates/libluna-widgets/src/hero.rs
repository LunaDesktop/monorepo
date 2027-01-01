//! `Hero` — large status/preview card used by settings pages and application dashboards.
//!
//! A hero card is a frosted panel split into a visual area (left) and an information area
//! (right) with kicker, heading, detail, chips and an optional suggested action button.
//! The layout is computed once ([`hero_layout`]) so painting and hit-testing share geometry.

use libluna_core::style::weight;
use libluna_core::{IconTheme, Point, Rect, Theme};
use libluna_render::TextLayout;

use crate::button::{Button, ButtonVariant};
use crate::ctx::PaintCtx;
use crate::effects::paint_soft_glow;
use crate::glass::paint_frosted_panel;
use crate::icon::{paint_icon_themed, IconName};

/// Inner padding of a hero card (logical pixels).
pub const HERO_PAD: f64 = 16.0;
/// Gap between the visual and information areas.
pub const HERO_GAP: f64 = 18.0;
/// Minimum inner width needed to show the information column next to the visual.
pub const HERO_INFO_MIN_WIDTH: f64 = 420.0;

/// Hero card geometry: visual area, info area and optional action button.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct HeroLayout {
    pub visual: Rect,
    pub info: Rect,
    pub action: Option<Rect>,
}

/// Computes the hero card layout for the given rectangle.
pub fn hero_layout(
    hero: Rect,
    theme: &Theme,
    text: &dyn TextLayout,
    action_label: Option<&str>,
) -> HeroLayout {
    let inner = Rect::from_xywh(
        hero.x() + HERO_PAD,
        hero.y() + HERO_PAD,
        (hero.width() - 2.0 * HERO_PAD).max(1.0),
        (hero.height() - 2.0 * HERO_PAD).max(1.0),
    );
    let show_info = inner.width() >= HERO_INFO_MIN_WIDTH;
    let visual_w = if show_info {
        (inner.width() * 0.40)
            .min(inner.height() * 1.35)
            .min((inner.width() - 240.0).max(120.0))
    } else {
        inner.width()
    };
    let visual = Rect::from_xywh(inner.x(), inner.y(), visual_w.max(1.0), inner.height());
    let info = if show_info {
        Rect::from_xywh(
            visual.right() + HERO_GAP,
            inner.y(),
            (inner.right() - visual.right() - HERO_GAP).max(0.0),
            inner.height(),
        )
    } else {
        Rect::from_xywh(visual.right(), inner.y(), 0.0, inner.height())
    };
    let action = action_label.and_then(|label| {
        if info.width() < 60.0 {
            return None;
        }
        let h = theme.metrics.button.height.clamp(28.0, 34.0);
        let w = Button::new(label.to_owned())
            .width(text, theme)
            .min(info.width());
        Some(Rect::from_xywh(info.x(), info.bottom() - h, w, h))
    });
    HeroLayout {
        visual,
        info,
        action,
    }
}

/// Paints the hero card background (frosted glass panel with themed radius).
pub fn paint_hero_panel(ctx: &mut PaintCtx, rect: Rect) {
    let radius = ctx.theme.radius.large;
    paint_frosted_panel(ctx, rect, radius);
}

/// Paints the recessed visual card that sits inside a hero's visual area.
pub fn paint_hero_visual_card(ctx: &mut PaintCtx, rect: Rect, theme: &Theme) {
    ctx.scene.fill_rounded_rect(
        rect,
        theme.radius.medium,
        theme.colors.shade.scale_alpha(0.35),
    );
    ctx.scene.stroke_rounded_rect(
        rect,
        theme.radius.medium,
        1.0,
        theme.colors.border.scale_alpha(0.55),
    );
}

/// Points along a circular arc, used by hero indicators and custom gauges.
pub fn arc_points(
    center: Point,
    radius: f64,
    start: f64,
    sweep: f64,
    segments: usize,
) -> Vec<Point> {
    let n = segments.max(2);
    (0..=n)
        .map(|index| {
            let angle = start + sweep * (index as f64 / n as f64);
            Point::new(
                center.x + radius * angle.cos(),
                center.y + radius * angle.sin(),
            )
        })
        .collect()
}

/// Paints a circular indicator with an icon, optional progress fraction and active glow.
#[allow(clippy::too_many_arguments)]
pub fn paint_hero_disc(
    ctx: &mut PaintCtx,
    center: Point,
    radius: f64,
    icon: IconName,
    active: bool,
    fraction: Option<f64>,
    theme: &Theme,
) {
    let accent = theme.colors.accent;
    if active {
        paint_soft_glow(ctx, center, radius * 1.55, accent, 0.10);
    }
    ctx.scene
        .stroke_circle(center, radius, 5.0, theme.colors.shade.scale_alpha(1.8));
    if let Some(fraction) = fraction {
        let fraction = fraction.clamp(0.0, 1.0);
        if fraction > 0.001 {
            let points = arc_points(
                center,
                radius,
                -std::f64::consts::FRAC_PI_2,
                std::f64::consts::TAU * fraction,
                56,
            );
            ctx.scene.stroke_polyline(
                &points,
                5.0,
                if active {
                    accent
                } else {
                    theme.colors.dim_text
                },
            );
        }
    } else if active {
        ctx.scene
            .stroke_circle(center, radius, 2.0, accent.scale_alpha(0.7));
    }
    let inner = radius * 0.64;
    ctx.scene.fill_circle(
        center,
        inner,
        if active {
            accent.scale_alpha(0.16)
        } else {
            theme.colors.shade.scale_alpha(0.85)
        },
    );
    let size = inner * 1.16;
    paint_icon_themed(
        ctx,
        icon,
        Rect::from_xywh(center.x - size / 2.0, center.y - size / 2.0, size, size),
        if active {
            accent
        } else {
            theme.colors.dim_text
        },
        IconTheme::Monochrome,
    );
}

/// Paints an information chip (pill) at `x` centered vertically at `cy`; returns its width.
pub fn paint_hero_chip(
    ctx: &mut PaintCtx,
    x: f64,
    cy: f64,
    label: &str,
    accent: bool,
    theme: &Theme,
) -> f64 {
    let caption = theme.typography.caption.size;
    let width = ctx.measure(label, caption, weight::MEDIUM) + 20.0;
    let rect = Rect::from_xywh(x, cy - 11.0, width, 22.0);
    let (bg, fg) = if accent {
        (theme.colors.accent.scale_alpha(0.16), theme.colors.accent)
    } else {
        (theme.colors.shade.scale_alpha(1.4), theme.colors.text)
    };
    ctx.scene.fill_rounded_rect(rect, 11.0, bg);
    if !accent {
        ctx.scene
            .stroke_rounded_rect(rect, 11.0, 1.0, theme.colors.border.scale_alpha(0.6));
    }
    ctx.label_center(
        rect.center().x,
        rect.center().y,
        label,
        caption,
        weight::MEDIUM,
        fg,
    );
    width
}

/// Paints the information column of a hero card: kicker, heading, detail, chips and action.
///
/// `pointer` is used only to highlight the action button on hover. Labels are ellipsized to
/// the available width so long device names never overflow the card.
#[allow(clippy::too_many_arguments)]
pub fn paint_hero_info(
    ctx: &mut PaintCtx,
    lay: &HeroLayout,
    pointer: Option<Point>,
    kicker: &str,
    heading: &str,
    detail: &str,
    chips: &[(String, bool)],
    action_label: Option<&str>,
) {
    if lay.info.width() < 60.0 {
        return;
    }
    let theme = *ctx.theme;
    let caption = theme.typography.caption.size;
    let heading_size = theme.typography.heading.size;
    let x = lay.info.x();
    let w = lay.info.width();
    let mut y = lay.info.y() + caption * 0.6;
    ctx.label_left(x, y, kicker, caption, weight::BOLD, theme.colors.accent);
    y += caption * 0.8 + 6.0 + heading_size * 0.6;
    ctx.label_left_fit(
        x,
        y,
        heading,
        heading_size,
        weight::BOLD,
        theme.colors.text,
        w,
    );
    y += heading_size * 0.6 + 5.0 + caption * 0.65;
    ctx.label_left_fit(
        x,
        y,
        detail,
        caption,
        weight::NORMAL,
        theme.colors.dim_text,
        w,
    );
    if !chips.is_empty() {
        let chip_y = (y + caption * 0.75 + 16.0).min(lay.info.bottom() - 20.0);
        let mut cx = x;
        for (label, accent) in chips {
            let chip_w = ctx.measure(label, caption, weight::MEDIUM) + 20.0;
            if cx + chip_w > lay.info.right() + 0.01 {
                break;
            }
            cx += paint_hero_chip(ctx, cx, chip_y, label, *accent, &theme) + 6.0;
        }
    }
    if let (Some(rect), Some(label)) = (lay.action, action_label) {
        let mut button = Button::new(label.to_owned()).variant(ButtonVariant::Suggested);
        button.set_hovered(pointer.is_some_and(|p| rect.contains(p)));
        button.paint(ctx, rect);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use libluna_render::{Scene, TextEngine};

    fn hero() -> Rect {
        Rect::from_xywh(16.0, 16.0, 640.0, 196.0)
    }

    #[test]
    fn layout_splits_visual_and_info_with_action() {
        let theme = Theme::dark();
        let text = TextEngine::none();
        let lay = hero_layout(hero(), &theme, &text, Some("Mute"));
        assert!(lay.visual.width() > 100.0);
        assert!(lay.info.width() > 200.0);
        assert!(lay.visual.right() < lay.info.x());
        let action = lay.action.expect("action");
        assert!(action.x() >= lay.info.x());
        assert!(lay
            .info
            .contains(Point::new(action.center().x, action.center().y)));
    }

    #[test]
    fn narrow_hero_hides_info_column() {
        let theme = Theme::dark();
        let text = TextEngine::none();
        let narrow = Rect::from_xywh(0.0, 0.0, 420.0, 180.0);
        let lay = hero_layout(narrow, &theme, &text, Some("Mute"));
        assert_eq!(lay.info.width(), 0.0);
        assert!(lay.action.is_none());
    }

    #[test]
    fn paints_panel_disc_chips_and_info() {
        let theme = Theme::dark();
        let text = TextEngine::none();
        let mut scene = Scene::new();
        let mut ctx = PaintCtx::new(&mut scene, &theme, &text);
        let rect = hero();
        let lay = hero_layout(rect, &theme, &text, Some("Mute"));
        paint_hero_panel(&mut ctx, rect);
        paint_hero_visual_card(&mut ctx, lay.visual, &theme);
        let center = lay.visual.center();
        paint_hero_disc(
            &mut ctx,
            center,
            36.0,
            IconName::Volume,
            true,
            Some(0.5),
            &theme,
        );
        let width = paint_hero_chip(
            &mut ctx,
            lay.info.x(),
            lay.info.y() + 20.0,
            "100%",
            true,
            &theme,
        );
        assert!(width > 20.0);
        paint_hero_info(
            &mut ctx,
            &lay,
            Some(lay.action.unwrap().center()),
            "AUDIO",
            "Speaker",
            "Output device",
            &[("100%".to_owned(), true)],
            Some("Mute"),
        );
        assert!(!scene.is_empty());
    }
}
