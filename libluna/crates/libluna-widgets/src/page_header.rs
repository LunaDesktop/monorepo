//! `PageHeader` — large icon tile with a title and a subtitle.
//!
//! A reusable header for settings pages, application dashboards and about screens.
//! Immediate widget: [`PageHeader::paint`] draws into the given rectangle.

use libluna_core::style::weight;
use libluna_core::{Rect, Theme};

use crate::ctx::PaintCtx;
use crate::icon::IconName;
use crate::icon_tile::{IconTile, IconTileStyle};

/// Icon tile side (logical pixels).
pub const PAGE_HEADER_TILE: f64 = 56.0;

/// Settings page header: icon tile + title + optional subtitle.
#[derive(Debug, Clone)]
pub struct PageHeader {
    icon: IconName,
    title: String,
    subtitle: Option<String>,
    tile_style: IconTileStyle,
}

impl PageHeader {
    pub fn new(icon: IconName, title: impl Into<String>) -> Self {
        Self {
            icon,
            title: title.into(),
            subtitle: None,
            tile_style: IconTileStyle::Accent,
        }
    }

    pub fn subtitle(mut self, subtitle: impl Into<String>) -> Self {
        self.subtitle = Some(subtitle.into());
        self
    }

    pub fn tile_style(mut self, style: IconTileStyle) -> Self {
        self.tile_style = style;
        self
    }

    pub fn icon(&self) -> IconName {
        self.icon
    }

    pub fn title(&self) -> &str {
        &self.title
    }

    pub fn subtitle_text(&self) -> Option<&str> {
        self.subtitle.as_deref()
    }

    /// Height needed for the header (at least the tile side).
    pub fn height(&self, theme: &Theme) -> f64 {
        PAGE_HEADER_TILE.max(self.text_height(theme))
    }

    fn title_size(&self, theme: &Theme) -> f64 {
        (theme.typography.title.size * 1.32).max(22.0)
    }

    fn text_height(&self, theme: &Theme) -> f64 {
        let title = self.title_size(theme);
        match self.subtitle {
            Some(_) => title + 4.0 + theme.typography.body.size,
            None => title,
        }
    }

    /// Draws the header; returns the icon tile rectangle.
    pub fn paint(&self, ctx: &mut PaintCtx, rect: Rect) -> Rect {
        let theme = *ctx.theme;
        let tile_side = PAGE_HEADER_TILE.min(rect.height().max(PAGE_HEADER_TILE));
        let tile = Rect::from_xywh(
            rect.x(),
            rect.center().y - tile_side / 2.0,
            tile_side,
            tile_side,
        );
        IconTile::new(self.icon)
            .style(self.tile_style)
            .icon_ratio(0.52)
            .paint(ctx, tile);

        let text_x = tile.right() + 16.0;
        let text_max = (rect.right() - text_x).max(20.0);
        let title_size = self.title_size(&theme);
        let title_weight = weight::BOLD;
        match self.subtitle.as_deref() {
            Some(subtitle) => {
                let sub_size = theme.typography.body.size;
                let gap = 4.0;
                let total = title_size + gap + sub_size;
                let top = rect.center().y - total / 2.0;
                ctx.label_left_fit(
                    text_x,
                    top + title_size / 2.0,
                    &self.title,
                    title_size,
                    title_weight,
                    theme.colors.text,
                    text_max,
                );
                ctx.label_left_fit(
                    text_x,
                    top + title_size + gap + sub_size / 2.0,
                    subtitle,
                    sub_size,
                    weight::NORMAL,
                    theme.colors.dim_text,
                    text_max,
                );
            }
            None => {
                ctx.label_left_fit(
                    text_x,
                    rect.center().y,
                    &self.title,
                    title_size,
                    title_weight,
                    theme.colors.text,
                    text_max,
                );
            }
        }
        tile
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use libluna_render::{Scene, TextEngine};

    #[test]
    fn height_covers_tile_and_text() {
        let theme = Theme::dark();
        let header = PageHeader::new(IconName::Palette, "Wygląd i ikony")
            .subtitle("Dostosuj wygląd środowiska Luna.");
        assert!(header.height(&theme) >= PAGE_HEADER_TILE);
        assert_eq!(header.title(), "Wygląd i ikony");
        assert_eq!(
            header.subtitle_text(),
            Some("Dostosuj wygląd środowiska Luna.")
        );
    }

    #[test]
    fn paints_tile_and_labels() {
        let theme = Theme::light();
        let text = TextEngine::none();
        let mut scene = Scene::new();
        let mut ctx = PaintCtx {
            scene: &mut scene,
            theme: &theme,
            text: &text,
        };
        let header = PageHeader::new(IconName::Settings, "Settings").subtitle("Subtitle");
        let rect = Rect::from_xywh(20.0, 10.0, 500.0, 64.0);
        let tile = header.paint(&mut ctx, rect);
        assert_eq!(tile.x(), 20.0);
        assert_eq!(tile.width(), PAGE_HEADER_TILE);
        assert!(!scene.is_empty());
    }
}
