//! `Switch` — toggle switch (on/off).

use libluna_core::{Color, Point, Rect, Theme};

use crate::ctx::PaintCtx;
use crate::focus::paint_focus_ring;

/// Toggle switch. Immediate widget: holds the “on” state and highlight.
#[derive(Debug, Clone, Copy)]
pub struct Switch {
    on: bool,
    hovered: bool,
    focused: bool,
    enabled: bool,
}

impl Default for Switch {
    fn default() -> Self {
        Self::new(false)
    }
}

impl Switch {
    pub fn new(on: bool) -> Self {
        Self {
            on,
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

    pub fn is_on(&self) -> bool {
        self.on
    }

    pub fn set_on(&mut self, on: bool) {
        self.on = on;
    }

    pub fn set_hovered(&mut self, hovered: bool) {
        self.hovered = hovered;
    }

    /// Focus ring (`Tab` navigation).
    pub fn set_focused(&mut self, focused: bool) {
        self.focused = focused;
    }

    pub fn focused(&self) -> bool {
        self.focused
    }

    pub fn size(&self, theme: &Theme) -> (f64, f64) {
        (theme.metrics.switch.width, theme.metrics.switch.height)
    }

    pub fn hit(&self, rect: Rect, p: Point) -> bool {
        rect.contains(p)
    }

    /// Returns `true` if the click hit the switch (the application performs the state change).
    pub fn click_at(&self, rect: Rect, p: Point) -> bool {
        self.enabled && rect.contains(p)
    }

    pub fn paint(&self, ctx: &mut PaintCtx, rect: Rect) {
        let theme = *ctx.theme;
        let colors = theme.colors;
        let hovered = self.enabled && self.hovered;
        let bg = if !self.enabled {
            if self.on {
                colors.accent.scale_alpha(0.35)
            } else {
                colors.shade.scale_alpha(0.5)
            }
        } else if self.on {
            if hovered {
                colors.accent.lerp(Color::BLACK, 0.08)
            } else {
                colors.accent
            }
        } else if hovered {
            colors.shade.scale_alpha(1.8)
        } else {
            colors.shade
        };
        ctx.scene.fill_rounded_rect(rect, rect.height() / 2.0, bg);

        let knob_r = rect.height() * 0.375;
        let inset = rect.height() * 0.125;
        let cy = rect.center().y;
        let knob_x = if self.on {
            rect.right() - inset - knob_r
        } else {
            rect.x() + inset + knob_r
        };
        let knob = Rect::from_xywh(knob_x - knob_r, cy - knob_r, knob_r * 2.0, knob_r * 2.0);
        ctx.scene.fill_rounded_rect(
            knob,
            knob_r,
            if self.enabled {
                Color::WHITE
            } else {
                Color::WHITE.scale_alpha(0.75)
            },
        );

        if self.focused {
            paint_focus_ring(ctx, rect, rect.height() / 2.0);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hit_test() {
        let theme = Theme::light();
        let (w, h) = Switch::new(true).size(&theme);
        let rect = Rect::from_xywh(0.0, 0.0, w, h);
        let s = Switch::new(true);
        assert!(s.click_at(rect, Point::new(10.0, 10.0)));
        assert!(!s.click_at(rect, Point::new(100.0, 10.0)));
        assert!(s.is_on());
    }

    #[test]
    fn disabled_switch_ignores_hits() {
        let s = Switch::new(true).enabled(false);
        let theme = Theme::light();
        let (w, h) = s.size(&theme);
        assert!(!s.click_at(Rect::from_xywh(0.0, 0.0, w, h), Point::new(4.0, 4.0)));
        assert!(Switch::default().is_enabled());
    }

    #[test]
    fn metrics_drive_size() {
        let mut theme = Theme::light();
        theme.metrics.switch.width = 60.0;
        theme.metrics.switch.height = 30.0;
        assert_eq!(Switch::new(false).size(&theme), (60.0, 30.0));
    }
}
