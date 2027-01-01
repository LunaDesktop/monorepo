//! `CheckButton` — checkbox with a label.
//!
//! Immediate widget: holds the checked state. The application calls [`CheckButton::paint`] and
//! [`CheckButton::click_at`].

use libluna_core::style::weight;
use libluna_core::{Color, Point, Rect, Theme};

use crate::ctx::PaintCtx;
use crate::focus::paint_focus_ring;

/// Checkbox.
#[derive(Debug, Clone)]
pub struct CheckButton {
    label: String,
    checked: bool,
    hovered: bool,
    focused: bool,
    enabled: bool,
}

impl Default for CheckButton {
    fn default() -> Self {
        Self {
            label: String::new(),
            checked: false,
            hovered: false,
            focused: false,
            enabled: true,
        }
    }
}

impl CheckButton {
    pub fn new(label: impl Into<String>) -> Self {
        Self {
            label: label.into(),
            ..Self::default()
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

    pub fn label(&self) -> &str {
        &self.label
    }

    pub fn checked(&self) -> bool {
        self.checked
    }

    pub fn set_checked(&mut self, checked: bool) {
        self.checked = checked;
    }

    pub fn set_hovered(&mut self, hovered: bool) {
        self.hovered = hovered;
    }

    /// Focus ring (`Tab` navigation) drawn around the square.
    pub fn set_focused(&mut self, focused: bool) {
        self.focused = focused;
    }

    pub fn focused(&self) -> bool {
        self.focused
    }

    /// Rect of the square (checkbox) on the left side of the row.
    pub fn box_rect(&self, rect: Rect, theme: &Theme) -> Rect {
        let size = theme.metrics.check.size;
        Rect::from_xywh(rect.x(), rect.center().y - size / 2.0, size, size)
    }

    pub fn hit(&self, rect: Rect, p: Point) -> bool {
        rect.contains(p)
    }

    /// Toggles the checked state if the area was clicked. Returns `true` on hit.
    pub fn click_at(&mut self, rect: Rect, p: Point) -> bool {
        if self.enabled && rect.contains(p) {
            self.checked = !self.checked;
            true
        } else {
            false
        }
    }

    pub fn paint(&self, ctx: &mut PaintCtx, rect: Rect) {
        let theme = *ctx.theme;
        let colors = theme.colors;
        let radius = theme.radius.small;
        let b = self.box_rect(rect, &theme);

        if self.checked {
            let fill = if !self.enabled {
                colors.accent.scale_alpha(0.35)
            } else if self.hovered {
                colors.accent.lerp(Color::BLACK, 0.10)
            } else {
                colors.accent
            };
            ctx.scene.fill_rounded_rect(b, radius, fill);
            let s = b.width();
            let check_color = if self.enabled {
                colors.accent_fg
            } else {
                colors.dim_text
            };
            ctx.scene.stroke_line(
                Point::new(b.x() + s * 0.24, b.y() + s * 0.54),
                Point::new(b.x() + s * 0.43, b.y() + s * 0.72),
                2.0,
                check_color,
            );
            ctx.scene.stroke_line(
                Point::new(b.x() + s * 0.43, b.y() + s * 0.72),
                Point::new(b.x() + s * 0.78, b.y() + s * 0.28),
                2.0,
                check_color,
            );
        } else {
            let fill = if !self.enabled {
                colors.shade.scale_alpha(0.5)
            } else if self.hovered {
                crate::hover::hover_fill(&theme)
            } else {
                colors.shade
            };
            let border = if !self.enabled {
                colors.border.scale_alpha(0.5)
            } else if self.hovered {
                colors.accent.scale_alpha(0.65)
            } else {
                colors.border
            };
            ctx.scene.fill_rounded_rect(b, radius, fill);
            ctx.scene.stroke_rounded_rect(
                b,
                radius,
                if self.enabled && self.hovered { 1.25 } else { 1.0 },
                border,
            );
        }

        ctx.label_left(
            b.right() + theme.metrics.check.gap,
            rect.center().y,
            &self.label,
            theme.typography.body.size,
            weight::NORMAL,
            if self.enabled {
                colors.text
            } else {
                colors.dim_text
            },
        );

        if self.focused {
            paint_focus_ring(ctx, b, radius);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rect() -> Rect {
        Rect::from_xywh(0.0, 0.0, 200.0, 34.0)
    }

    #[test]
    fn click_toggles_only_inside() {
        let mut c = CheckButton::new("Pokazuj ukryte");
        assert!(!c.checked());
        assert!(c.click_at(rect(), Point::new(10.0, 17.0)));
        assert!(c.checked());
        assert!(!c.click_at(rect(), Point::new(500.0, 17.0)));
        assert!(c.checked());
    }

    #[test]
    fn default_is_enabled() {
        assert!(CheckButton::default().is_enabled());
    }

    #[test]
    fn disabled_checkbox_ignores_clicks() {
        let mut c = CheckButton::new("X").enabled(false);
        assert!(!c.click_at(rect(), Point::new(10.0, 17.0)));
        assert!(!c.checked());
        assert!(!c.is_enabled());
    }

    #[test]
    fn box_is_left_aligned_and_centered() {
        let theme = Theme::light();
        let c = CheckButton::new("X");
        let b = c.box_rect(rect(), &theme);
        assert_eq!(b.x(), rect().x());
        assert!((b.center().y - rect().center().y).abs() < 1e-9);
        assert!((b.width() - theme.metrics.check.size).abs() < 1e-9);
    }
}
