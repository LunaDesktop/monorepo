//! `IconTile` — a rounded tile with a centered symbolic icon.
//!
//! Used by sidebars, settings page headers and rows (for example the large tile next to
//! “Appearance and icons”). Immediate widget: the application decides the placement and
//! passes the style; the widget resolves colors from the theme.

use libluna_core::{Color, IconTheme, Rect, Theme};

use crate::ctx::PaintCtx;
use crate::icon::{paint_icon_themed, IconName};

/// Visual tone of the tile background and icon.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum IconTileStyle {
    /// Subtle (shade) background with a normal foreground icon.
    #[default]
    Neutral,
    /// Soft accent background with an accent-colored icon.
    Accent,
    /// Solid accent background with the on-accent foreground icon.
    Filled,
    /// No background — only the icon.
    Plain,
}

/// Rounded icon tile.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct IconTile {
    icon: IconName,
    style: IconTileStyle,
    /// Icon size as a fraction of the tile side.
    icon_ratio: f64,
    /// Corner radius as a fraction of the tile side.
    radius_ratio: f64,
}

impl IconTile {
    pub fn new(icon: IconName) -> Self {
        Self {
            icon,
            style: IconTileStyle::Neutral,
            icon_ratio: 0.54,
            radius_ratio: 0.30,
        }
    }

    pub fn style(mut self, style: IconTileStyle) -> Self {
        self.style = style;
        self
    }

    pub fn neutral(mut self) -> Self {
        self.style = IconTileStyle::Neutral;
        self
    }

    pub fn accent(mut self) -> Self {
        self.style = IconTileStyle::Accent;
        self
    }

    pub fn filled(mut self) -> Self {
        self.style = IconTileStyle::Filled;
        self
    }

    pub fn plain(mut self) -> Self {
        self.style = IconTileStyle::Plain;
        self
    }

    /// Icon size as a fraction of the tile side (default 0.54).
    pub fn icon_ratio(mut self, ratio: f64) -> Self {
        self.icon_ratio = ratio.clamp(0.1, 1.0);
        self
    }

    /// Corner radius as a fraction of the tile side (default 0.30).
    pub fn radius_ratio(mut self, ratio: f64) -> Self {
        self.radius_ratio = ratio.clamp(0.0, 0.5);
        self
    }

    pub fn icon(&self) -> IconName {
        self.icon
    }

    /// Background color for the tile (fully transparent for [`IconTileStyle::Plain`]).
    pub fn background(&self, theme: &Theme) -> Color {
        match self.style {
            IconTileStyle::Neutral => theme.colors.shade,
            IconTileStyle::Accent => theme.colors.accent.scale_alpha(0.18),
            IconTileStyle::Filled => theme.colors.accent,
            IconTileStyle::Plain => Color::rgba(0.0, 0.0, 0.0, 0.0),
        }
    }

    /// Foreground (icon) color.
    pub fn foreground(&self, theme: &Theme) -> Color {
        match self.style {
            IconTileStyle::Neutral => theme.colors.text,
            IconTileStyle::Accent => theme.colors.accent,
            IconTileStyle::Filled => theme.colors.accent_fg,
            IconTileStyle::Plain => theme.colors.text,
        }
    }

    pub fn paint(&self, ctx: &mut PaintCtx, rect: Rect) {
        let theme = *ctx.theme;
        let side = rect.width().min(rect.height()).max(0.0);
        let radius = side * self.radius_ratio;
        if self.style != IconTileStyle::Plain {
            ctx.scene
                .fill_rounded_rect(rect, radius, self.background(&theme));
        }
        let icon_side = side * self.icon_ratio;
        let icon_rect = Rect::from_xywh(
            rect.center().x - icon_side / 2.0,
            rect.center().y - icon_side / 2.0,
            icon_side,
            icon_side,
        );
        paint_icon_themed(
            ctx,
            self.icon,
            icon_rect,
            self.foreground(&theme),
            IconTheme::Monochrome,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use libluna_render::{Scene, TextEngine};

    #[test]
    fn tone_resolves_theme_colors() {
        let theme = Theme::dark();
        let accent = IconTile::new(IconName::Palette).accent();
        assert_eq!(accent.background(&theme).a, 0.18);
        assert_eq!(accent.foreground(&theme), theme.colors.accent);
        let filled = IconTile::new(IconName::Palette).filled();
        assert_eq!(filled.background(&theme), theme.colors.accent);
        assert_eq!(filled.foreground(&theme), theme.colors.accent_fg);
        let plain = IconTile::new(IconName::Palette).plain();
        assert_eq!(plain.background(&theme).a, 0.0);
    }

    #[test]
    fn paints_into_scene() {
        let theme = Theme::light();
        let text = TextEngine::none();
        let mut scene = Scene::new();
        let mut ctx = PaintCtx {
            scene: &mut scene,
            theme: &theme,
            text: &text,
        };
        IconTile::new(IconName::Settings).paint(&mut ctx, Rect::from_xywh(0.0, 0.0, 48.0, 48.0));
        assert!(!scene.is_empty());
    }
}
