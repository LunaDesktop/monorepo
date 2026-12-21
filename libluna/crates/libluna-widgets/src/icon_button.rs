//! `IconButton` — compact square icon button for window headers, toolbars and sidebars.
//!
//! One shared widget for the many small icon controls that applications used to draw by hand,
//! so hover highlight, radius, icon sizing and monochrome rendering stay consistent across
//! libLuna apps.

use libluna_core::{IconTheme, Point, Rect};

use crate::ctx::PaintCtx;
use crate::hover::hover_fill;
use crate::icon::{paint_icon_themed, IconName};

/// Compact icon button (icon only, no label).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct IconButton {
    icon: IconName,
    active: bool,
    filled: bool,
    enabled: bool,
    hovered: bool,
}

impl IconButton {
    pub fn new(icon: IconName) -> Self {
        Self {
            icon,
            active: false,
            filled: false,
            enabled: true,
            hovered: false,
        }
    }

    /// Highlights the button as toggled/open/focused (accent tint).
    pub fn active(mut self, active: bool) -> Self {
        self.active = active;
        self
    }

    /// Gives the button a subtle persistent background.
    pub fn filled(mut self, filled: bool) -> Self {
        self.filled = filled;
        self
    }

    pub fn enabled(mut self, enabled: bool) -> Self {
        self.enabled = enabled;
        self
    }

    pub fn set_hovered(&mut self, hovered: bool) {
        self.hovered = hovered;
    }

    pub fn icon(&self) -> IconName {
        self.icon
    }

    pub fn is_enabled(&self) -> bool {
        self.enabled
    }

    /// Hit test for a click on the button.
    pub fn click_at(&self, rect: Rect, p: Point) -> bool {
        self.enabled && rect.contains(p)
    }

    /// Paint background, hover highlight and monochrome icon.
    pub fn paint(&self, ctx: &mut PaintCtx, rect: Rect) {
        let theme = *ctx.theme;
        let bg = if self.active {
            Some(theme.colors.accent.scale_alpha(0.20))
        } else if self.enabled && self.hovered {
            Some(hover_fill(&theme))
        } else if self.filled {
            Some(theme.colors.shade.scale_alpha(0.65))
        } else {
            None
        };
        if let Some(bg) = bg {
            ctx.scene.fill_rounded_rect(rect, theme.radius.small, bg);
        }
        let color = if !self.enabled {
            theme.colors.dim_text
        } else if self.active {
            theme.colors.accent
        } else {
            theme.colors.text
        };
        let side = (rect.width().min(rect.height()) * 0.56).clamp(12.0, 20.0);
        paint_icon_themed(
            ctx,
            self.icon,
            Rect::from_xywh(
                rect.center().x - side / 2.0,
                rect.center().y - side / 2.0,
                side,
                side,
            ),
            color,
            IconTheme::Monochrome,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use libluna_core::Theme;
    use libluna_render::{Scene, TextEngine};

    fn button_rect() -> Rect {
        Rect::from_xywh(10.0, 10.0, 28.0, 28.0)
    }

    #[test]
    fn click_respects_enabled_and_bounds() {
        let rect = button_rect();
        let button = IconButton::new(IconName::Plus);
        assert!(button.click_at(rect, rect.center()));
        assert!(!button.click_at(rect, Point::new(200.0, 200.0)));
        assert!(!IconButton::new(IconName::Plus)
            .enabled(false)
            .click_at(rect, rect.center()));
    }

    #[test]
    fn hover_and_active_draw_feedback() {
        let theme = Theme::dark();
        let text = TextEngine::none();
        let mut plain = Scene::new();
        {
            let mut ctx = PaintCtx::new(&mut plain, &theme, &text);
            IconButton::new(IconName::Plus).paint(&mut ctx, button_rect());
        }
        let mut hovered = Scene::new();
        {
            let mut ctx = PaintCtx::new(&mut hovered, &theme, &text);
            let mut button = IconButton::new(IconName::Plus);
            button.set_hovered(true);
            button.paint(&mut ctx, button_rect());
        }
        let mut active = Scene::new();
        {
            let mut ctx = PaintCtx::new(&mut active, &theme, &text);
            IconButton::new(IconName::Plus)
                .active(true)
                .paint(&mut ctx, button_rect());
        }
        assert!(!plain.is_empty());
        assert!(hovered.len() > plain.len());
        assert!(active.len() > plain.len());
    }
}
