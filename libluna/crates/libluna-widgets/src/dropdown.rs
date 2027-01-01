//! `DropDown` — single-option selection control. The closed state is a box
//! with a label and chevron; expansion is implemented by [`Menu`] (see [`DropDown::menu`]).

use libluna_core::style::weight;
use libluna_core::{Point, Rect, Theme};
use libluna_render::TextLayout;

use crate::ctx::PaintCtx;
use crate::icon;
use crate::menu::{Menu, MenuEntry};

/// Drop-down list.
#[derive(Debug, Clone)]
pub struct DropDown {
    options: Vec<String>,
    selected: usize,
    hovered: bool,
    focused: bool,
    enabled: bool,
}

impl DropDown {
    pub fn new<I, S>(options: I) -> Self
    where
        I: IntoIterator<Item = S>,
        S: Into<String>,
    {
        Self {
            options: options.into_iter().map(Into::into).collect(),
            selected: 0,
            hovered: false,
            focused: false,
            enabled: true,
        }
    }

    pub fn enabled(mut self, enabled: bool) -> Self {
        self.enabled = enabled;
        self
    }

    pub fn set_enabled(&mut self, enabled: bool) {
        self.enabled = enabled;
    }

    pub fn is_enabled(&self) -> bool {
        self.enabled
    }

    pub fn set_hovered(&mut self, hovered: bool) {
        self.hovered = hovered && self.enabled;
    }

    pub fn set_focused(&mut self, focused: bool) {
        self.focused = focused;
    }

    pub fn focused(&self) -> bool {
        self.focused
    }

    pub fn options(&self) -> &[String] {
        &self.options
    }

    pub fn selected(&self) -> usize {
        self.selected
    }

    pub fn selected_label(&self) -> Option<&str> {
        self.options.get(self.selected).map(String::as_str)
    }

    pub fn set_selected(&mut self, index: usize) {
        if !self.options.is_empty() {
            self.selected = index.min(self.options.len() - 1);
        }
    }

    /// Width matched to the longest option.
    pub fn width(&self, text: &dyn TextLayout, theme: &Theme) -> f64 {
        let m = theme.metrics.dropdown;
        let body = theme.typography.body.size;
        let mut w = m.min_width;
        for option in &self.options {
            w = w.max(
                text.measure(option, body, weight::NORMAL).width
                    + 2.0 * m.pad_x
                    + m.chevron_gap
                    + m.chevron,
            );
        }
        w
    }

    pub fn height(&self, theme: &Theme) -> f64 {
        theme.metrics.dropdown.height
    }

    pub fn hit(&self, rect: Rect, p: Point) -> bool {
        rect.contains(p)
    }

    /// Returns `true` if the click hit the control (the application performs expansion).
    pub fn click_at(&self, rect: Rect, p: Point) -> bool {
        self.enabled && rect.contains(p)
    }

    /// Items for the popover (drop-down menu).
    pub fn menu(&self) -> Menu {
        Menu::new(
            self.options
                .iter()
                .cloned()
                .map(MenuEntry::action)
                .collect(),
        )
    }

    /// Draws the closed control.
    pub fn paint(&self, ctx: &mut PaintCtx, rect: Rect) {
        let theme = *ctx.theme;
        let colors = theme.colors;
        ctx.scene.fill_rounded_rect(
            rect,
            theme.radius.small,
            crate::glass::frosted_bg(&theme, colors.card_bg),
        );
        if self.enabled && self.hovered {
            ctx.scene.fill_rounded_rect(
                rect,
                theme.radius.small,
                crate::hover::hover_fill(&theme),
            );
        }
        let (border, width) = if self.focused {
            (colors.accent, 2.0)
        } else if self.enabled && self.hovered {
            (colors.accent.scale_alpha(0.55), 1.25)
        } else if self.enabled {
            (colors.border, 1.0)
        } else {
            (colors.border.scale_alpha(0.5), 1.0)
        };
        ctx.scene
            .stroke_rounded_rect(rect, theme.radius.small, width, border);

        let body = theme.typography.body.size;
        let pad_x = theme.metrics.dropdown.pad_x;
        let label = self.selected_label().unwrap_or("");
        let fg = if self.enabled {
            colors.text
        } else {
            colors.dim_text
        };
        ctx.label_left(
            rect.x() + pad_x,
            rect.center().y,
            label,
            body,
            weight::NORMAL,
            fg,
        );
        icon::chevron_down(
            ctx,
            if self.enabled {
                colors.dim_text
            } else {
                colors.dim_text.scale_alpha(0.5)
            },
            Point::new(rect.right() - pad_x, rect.center().y),
            4.0,
            2.0,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn selection_and_menu_len() {
        let mut dd = DropDown::new(["A", "B", "C"]);
        assert_eq!(dd.selected_label(), Some("A"));
        dd.set_selected(2);
        assert_eq!(dd.selected_label(), Some("C"));
        assert_eq!(dd.menu().entries().len(), 3);
    }

    #[test]
    fn hit_test() {
        let dd = DropDown::new(["A"]);
        let rect = Rect::from_xywh(0.0, 0.0, 160.0, 34.0);
        assert!(dd.click_at(rect, Point::new(10.0, 10.0)));
        assert!(!dd.click_at(rect, Point::new(300.0, 10.0)));
        assert!(!dd.enabled(false).click_at(rect, Point::new(10.0, 10.0)));
    }
}
