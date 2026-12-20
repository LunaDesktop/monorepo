//! `NavigationRail` — compact navigation rail (vertical list of items with selection).
//!
//! A libLuna custom widget (not a `GtkXxx` clone): a narrow item bar — full version with label,
//! and collapsed (`collapsed`) with a single character. The selected item gets an indicator bar
//! at the left edge.

use libluna_core::style::weight;
use libluna_core::{Point, Rect, Theme};

use crate::ctx::PaintCtx;

/// Compact navigation rail.
#[derive(Debug, Clone, Default)]
pub struct NavigationRail {
    items: Vec<String>,
    selected: usize,
    hovered: Option<usize>,
    collapsed: bool,
}

impl NavigationRail {
    pub fn new<I, S>(items: I) -> Self
    where
        I: IntoIterator<Item = S>,
        S: Into<String>,
    {
        Self {
            items: items.into_iter().map(Into::into).collect(),
            ..Self::default()
        }
    }

    /// Collapsed rail (initials only instead of labels).
    pub fn collapsed(mut self, collapsed: bool) -> Self {
        self.collapsed = collapsed;
        self
    }

    pub fn items(&self) -> &[String] {
        &self.items
    }

    pub fn is_collapsed(&self) -> bool {
        self.collapsed
    }

    pub fn selected(&self) -> usize {
        self.selected
    }

    pub fn selected_label(&self) -> Option<&str> {
        self.items.get(self.selected).map(String::as_str)
    }

    pub fn set_selected(&mut self, index: usize) {
        if index < self.items.len() {
            self.selected = index;
        }
    }

    pub fn set_hovered(&mut self, hovered: Option<usize>) {
        self.hovered = hovered.filter(|i| *i < self.items.len());
    }

    /// Rail width resulting from the mode (collapsed/full).
    pub fn width(&self, theme: &Theme) -> f64 {
        if self.collapsed {
            theme.metrics.nav.item_h
        } else {
            theme.metrics.nav.item_h * 4.0
        }
    }

    /// Height of one item.
    pub fn item_height(&self, theme: &Theme) -> f64 {
        theme.metrics.nav.item_h
    }

    /// Rect of item `index`.
    pub fn item_rect(&self, rect: Rect, theme: &Theme, index: usize) -> Rect {
        let h = self.item_height(theme);
        Rect::from_xywh(rect.x(), rect.y() + index as f64 * h, rect.width(), h)
    }

    /// Index of the item under point `p` (or `None`).
    pub fn index_at(&self, rect: Rect, theme: &Theme, p: Point) -> Option<usize> {
        (0..self.items.len()).find(|&i| self.item_rect(rect, theme, i).contains(p))
    }

    /// Handles a click: sets the selection. Returns `true` when the selection changed.
    pub fn click_at(&mut self, rect: Rect, theme: &Theme, p: Point) -> bool {
        match self.index_at(rect, theme, p) {
            Some(i) if i != self.selected => {
                self.selected = i;
                true
            }
            _ => false,
        }
    }

    pub fn hover_at(&mut self, rect: Rect, theme: &Theme, p: Option<Point>) {
        self.hovered = p.and_then(|p| self.index_at(rect, theme, p));
    }

    /// Draws the rail: background, selection indicator and labels (or initials).
    pub fn paint(&self, ctx: &mut PaintCtx, rect: Rect) {
        let theme = *ctx.theme;
        ctx.scene.fill_rect(rect, theme.colors.sidebar_bg);
        let body = theme.typography.body.size;
        let indicator_w = 3.0;
        for (i, label) in self.items.iter().enumerate() {
            let item = self.item_rect(rect, &theme, i);
            let selected = i == self.selected;
            if selected || self.hovered == Some(i) {
                ctx.scene.fill_rounded_rect(
                    item.deflate(libluna_core::Insets::new(4.0, 6.0, 4.0, 6.0)),
                    theme.radius.small,
                    theme.colors.shade,
                );
            }
            if selected {
                let bar = Rect::from_xywh(
                    rect.x() + 2.0,
                    item.y() + 8.0,
                    indicator_w,
                    (item.height() - 16.0).max(0.0),
                );
                ctx.scene.fill_rounded_rect(bar, 1.5, theme.colors.accent);
            }
            let text = if self.collapsed {
                label.chars().next().map(|c| c.to_uppercase().to_string())
            } else {
                Some(label.clone())
            };
            if let Some(text) = text {
                let x = if self.collapsed {
                    item.center().x
                } else {
                    item.x() + 16.0
                };
                ctx.label_left(
                    x,
                    item.center().y,
                    &text,
                    body,
                    weight::MEDIUM,
                    theme.colors.text,
                );
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rail() -> NavigationRail {
        NavigationRail::new(["Przegląd", "Sieć", "System"])
    }

    fn area() -> Rect {
        Rect::from_xywh(0.0, 0.0, 200.0, 200.0)
    }

    #[test]
    fn items_stack_vertically() {
        let theme = Theme::light();
        let r = rail();
        let h = r.item_height(&theme);
        let r0 = r.item_rect(area(), &theme, 0);
        let r2 = r.item_rect(area(), &theme, 2);
        assert_eq!(r0.height(), h);
        assert_eq!(r2.y(), 2.0 * h);
    }

    #[test]
    fn click_selects_item() {
        let theme = Theme::light();
        let mut r = rail();
        let target = r.item_rect(area(), &theme, 1).center();
        assert!(r.click_at(area(), &theme, target));
        assert_eq!(r.selected(), 1);
        assert_eq!(r.selected_label(), Some("Sieć"));
        assert!(!r.click_at(area(), &theme, target));
    }

    #[test]
    fn width_depends_on_mode() {
        let theme = Theme::light();
        let full = rail();
        let collapsed = rail().collapsed(true);
        assert!(collapsed.width(&theme) < full.width(&theme));
    }

    #[test]
    fn hover_at_clears_outside() {
        let theme = Theme::light();
        let mut r = rail();
        r.hover_at(
            area(),
            &theme,
            Some(r.item_rect(area(), &theme, 0).center()),
        );
        assert_eq!(r.hovered, Some(0));
        r.hover_at(area(), &theme, Some(Point::new(-10.0, -10.0)));
        assert_eq!(r.hovered, None);
    }
}
