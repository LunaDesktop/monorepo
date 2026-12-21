//! `AppearanceTile` — a selectable preview card for light / dark / automatic appearance.
//!
//! The miniature window is drawn with real light/dark palettes, independent of the active
//! theme, so the choice is readable at a glance. Selected tiles get an accent border and a
//! check badge; the control is the libLuna counterpart of “appearance cards” in modern desktops.

use libluna_core::style::{weight, ColorScheme};
use libluna_core::{Color, IconTheme, Point, Rect};

use crate::ctx::PaintCtx;
use crate::icon::{paint_icon_themed, IconName};

/// Preview variant shown inside the tile.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AppearancePreview {
    Light,
    Dark,
    /// Light and dark halves — follows the system.
    System,
}

/// Selectable appearance preview card.
#[derive(Debug, Clone)]
pub struct AppearanceTile {
    preview: AppearancePreview,
    label: String,
    selected: bool,
    hovered: bool,
}

impl AppearanceTile {
    pub fn new(preview: AppearancePreview, label: impl Into<String>) -> Self {
        Self {
            preview,
            label: label.into(),
            selected: false,
            hovered: false,
        }
    }

    pub fn selected(mut self, selected: bool) -> Self {
        self.selected = selected;
        self
    }

    pub fn set_selected(&mut self, selected: bool) {
        self.selected = selected;
    }

    pub fn set_hovered(&mut self, hovered: bool) {
        self.hovered = hovered;
    }

    pub fn preview(&self) -> AppearancePreview {
        self.preview
    }

    pub fn label(&self) -> &str {
        &self.label
    }

    pub fn is_selected(&self) -> bool {
        self.selected
    }

    pub fn hit(&self, rect: Rect, p: Point) -> bool {
        rect.contains(p)
    }

    /// Paints the tile inside `rect`.
    pub fn paint(&self, ctx: &mut PaintCtx, rect: Rect) {
        let theme = *ctx.theme;
        let radius = theme.radius.large;
        let bg = if self.selected {
            theme.colors.accent.scale_alpha(0.14)
        } else if self.hovered {
            theme.colors.shade.scale_alpha(1.6)
        } else {
            theme.colors.shade.scale_alpha(0.75)
        };
        ctx.scene.fill_rounded_rect(rect, radius, bg);
        ctx.scene.stroke_rounded_rect(
            rect,
            radius,
            if self.selected { 2.0 } else { 1.0 },
            if self.selected {
                theme.colors.accent
            } else {
                theme
                    .colors
                    .border
                    .scale_alpha(if self.hovered { 1.4 } else { 0.8 })
            },
        );

        let pad = 10.0;
        let label_h = theme.typography.caption.size + 10.0;
        let preview = Rect::from_xywh(
            rect.x() + pad,
            rect.y() + pad,
            (rect.width() - 2.0 * pad).max(0.0),
            (rect.height() - 2.0 * pad - label_h).max(0.0),
        );
        self.paint_preview(ctx, preview);

        if self.selected {
            let badge = 20.0;
            let badge_rect = Rect::from_xywh(
                preview.right() - badge * 0.55,
                preview.y() - badge * 0.35,
                badge,
                badge,
            );
            ctx.scene
                .fill_rounded_rect(badge_rect, badge / 2.0, theme.colors.accent);
            let check = Rect::from_xywh(
                badge_rect.x() + 5.0,
                badge_rect.y() + 5.0,
                badge - 10.0,
                badge - 10.0,
            );
            paint_icon_themed(
                ctx,
                IconName::Check,
                check,
                theme.colors.accent_fg,
                IconTheme::Monochrome,
            );
        }

        let label_y = rect.bottom() - pad - label_h / 2.0;
        let label_weight = if self.selected {
            weight::MEDIUM
        } else {
            weight::NORMAL
        };
        let color = if self.selected {
            theme.colors.text
        } else {
            theme.colors.text.scale_alpha(0.82)
        };
        ctx.label_center(
            rect.center().x,
            label_y,
            &self.label,
            theme.typography.caption.size,
            label_weight,
            color,
        );
    }

    fn paint_preview(&self, ctx: &mut PaintCtx, preview: Rect) {
        if preview.width() <= 4.0 || preview.height() <= 4.0 {
            return;
        }
        let radius = 8.0;
        ctx.scene.push_clip_rounded(preview, radius);
        match self.preview {
            AppearancePreview::Light => paint_window(ctx, preview, &ColorScheme::light()),
            AppearancePreview::Dark => paint_window(ctx, preview, &ColorScheme::dark()),
            AppearancePreview::System => {
                paint_window(ctx, preview, &ColorScheme::light());
                let split = preview.x() + preview.width() * 0.5;
                let right = Rect::from_xywh(
                    split,
                    preview.y(),
                    preview.width() - (split - preview.x()),
                    preview.height(),
                );
                ctx.scene.push_clip(right);
                paint_window(ctx, preview, &ColorScheme::dark());
                ctx.scene.pop_clip();
                ctx.scene.fill_rect(
                    Rect::from_xywh(split - 0.5, preview.y(), 1.0, preview.height()),
                    Color::rgba(1.0, 1.0, 1.0, 0.25),
                );
            }
        }
        ctx.scene.pop_clip();
        ctx.scene
            .stroke_rounded_rect(preview, radius, 1.0, Color::rgba(1.0, 1.0, 1.0, 0.12));
    }
}

/// Miniature application window in the given color scheme.
fn paint_window(ctx: &mut PaintCtx, rect: Rect, scheme: &ColorScheme) {
    ctx.scene.fill_rect(rect, scheme.window_bg);

    let bar_h = (rect.height() * 0.22).clamp(14.0, 22.0);
    let bar = Rect::from_xywh(rect.x(), rect.y(), rect.width(), bar_h);
    ctx.scene.fill_rect(bar, scheme.headerbar_bg);
    ctx.scene.fill_rect(
        Rect::from_xywh(bar.x(), bar.bottom() - 1.0, bar.width(), 1.0),
        scheme.border,
    );

    let dot = (bar_h * 0.26).clamp(3.0, 5.0);
    let gap = dot * 0.75;
    let mut x = bar.x() + 7.0;
    for color in [
        Color::from_rgba8(0xe0, 0x5a, 0x4f, 0xff),
        Color::from_rgba8(0xe8, 0xb3, 0x3c, 0xff),
        Color::from_rgba8(0x4d, 0xb4, 0x62, 0xff),
    ] {
        ctx.scene.fill_rounded_rect(
            Rect::from_xywh(x, bar.center().y - dot / 2.0, dot, dot),
            dot / 2.0,
            color,
        );
        x += dot + gap;
    }

    let body = Rect::from_xywh(
        rect.x(),
        bar.bottom(),
        rect.width(),
        (rect.height() - bar_h).max(0.0),
    );
    let pad = (body.width() * 0.10).clamp(6.0, 12.0);
    // Sidebar block.
    let sidebar_w = (body.width() * 0.26).clamp(16.0, 42.0);
    let sidebar = Rect::from_xywh(
        body.x() + pad * 0.6,
        body.y() + pad * 0.7,
        sidebar_w,
        (body.height() - pad * 1.4).max(0.0),
    );
    ctx.scene.fill_rounded_rect(sidebar, 3.0, scheme.sidebar_bg);
    // Sidebar rows (first one highlighted with the accent).
    let row_h = 3.0;
    let mut y = sidebar.y() + 4.0;
    for index in 0..3 {
        let w = (sidebar.width() - 8.0).max(4.0);
        if y + row_h > sidebar.bottom() - 2.0 {
            break;
        }
        let color = if index == 0 {
            scheme.accent
        } else {
            scheme.dim_text.scale_alpha(0.45)
        };
        ctx.scene
            .fill_rounded_rect(Rect::from_xywh(sidebar.x() + 4.0, y, w, row_h), 1.5, color);
        y += row_h * 2.2;
    }

    // Content card and lines.
    let card_x = sidebar.right() + pad * 0.7;
    let card = Rect::from_xywh(
        card_x,
        body.y() + pad * 0.7,
        (body.right() - pad * 0.6 - card_x).max(0.0),
        (body.height() - pad * 1.4).max(0.0),
    );
    ctx.scene.fill_rounded_rect(card, 4.0, scheme.card_bg);
    ctx.scene
        .stroke_rounded_rect(card, 4.0, 1.0, scheme.border.scale_alpha(0.8));
    let line_w = (card.width() - 12.0).max(4.0);
    let mut line_y = card.y() + 8.0;
    for index in 0..2 {
        if line_y + 3.0 > card.bottom() - 4.0 {
            break;
        }
        let w = if index == 0 {
            line_w * 0.72
        } else {
            line_w * 0.48
        };
        ctx.scene.fill_rounded_rect(
            Rect::from_xywh(card.x() + 6.0, line_y, w, 3.0),
            1.5,
            scheme.text.scale_alpha(if index == 0 { 0.65 } else { 0.3 }),
        );
        line_y += 8.0;
    }
    if card.height() > 40.0 {
        ctx.scene.fill_rounded_rect(
            Rect::from_xywh(card.x() + 6.0, card.bottom() - 14.0, 24.0, 8.0),
            3.0,
            scheme.accent,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use libluna_core::Theme;
    use libluna_render::{Scene, TextEngine};

    #[test]
    fn tile_states_and_hit_testing() {
        let tile = AppearanceTile::new(AppearancePreview::Dark, "Ciemny").selected(true);
        assert!(tile.is_selected());
        assert_eq!(tile.preview(), AppearancePreview::Dark);
        assert_eq!(tile.label(), "Ciemny");
        let rect = Rect::from_xywh(0.0, 0.0, 150.0, 120.0);
        assert!(tile.hit(rect, rect.center()));
        assert!(!tile.hit(rect, Point::new(200.0, 200.0)));
    }

    #[test]
    fn paints_all_previews() {
        let theme = Theme::dark();
        let text = TextEngine::none();
        for preview in [
            AppearancePreview::Light,
            AppearancePreview::Dark,
            AppearancePreview::System,
        ] {
            let mut scene = Scene::new();
            let mut ctx = PaintCtx {
                scene: &mut scene,
                theme: &theme,
                text: &text,
            };
            AppearanceTile::new(preview, "Mode")
                .selected(preview == AppearancePreview::Dark)
                .paint(&mut ctx, Rect::from_xywh(0.0, 0.0, 150.0, 120.0));
            assert!(!scene.is_empty());
        }
    }
}
