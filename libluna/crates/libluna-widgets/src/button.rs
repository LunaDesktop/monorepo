//! `Button` — button with a label (variants: default, flat, suggested, destructive).
//!
//! Immediate widget: holds the appearance (label, variant, state), and the application calls
//! [`Button::paint`] and [`Button::click_at`].

use libluna_core::style::{weight, ColorScheme};
use libluna_core::{Color, Point, Rect, Theme};
use libluna_render::TextLayout;
#[cfg(test)]
use libluna_render::TextEngine;

use crate::ctx::PaintCtx;
use crate::focus::paint_focus_ring;
use crate::icon;

/// Visual variant of the button.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ButtonVariant {
    /// "shade" background (like buttons in a HeaderBar).
    #[default]
    Default,
    /// No background; background appears on hover/press.
    Flat,
    /// Suggested action (accent).
    Suggested,
    /// Destructive action (error color).
    Destructive,
}

/// Button with a label.
#[derive(Debug, Clone)]
pub struct Button {
    label: String,
    variant: ButtonVariant,
    dropdown: bool,
    enabled: bool,
    hovered: bool,
    pressed: bool,
    focused: bool,
}

impl Button {
    pub fn new(label: impl Into<String>) -> Self {
        Self {
            label: label.into(),
            variant: ButtonVariant::Default,
            dropdown: false,
            enabled: true,
            hovered: false,
            pressed: false,
            focused: false,
        }
    }

    pub fn variant(mut self, variant: ButtonVariant) -> Self {
        self.variant = variant;
        self
    }

    /// Adds a dropdown indicator (chevron) at the end — menu buttons.
    pub fn dropdown(mut self, dropdown: bool) -> Self {
        self.dropdown = dropdown;
        self
    }

    pub fn enabled(mut self, enabled: bool) -> Self {
        self.enabled = enabled;
        self
    }

    pub fn set_hovered(&mut self, hovered: bool) {
        self.hovered = hovered;
    }

    pub fn set_pressed(&mut self, pressed: bool) {
        self.pressed = pressed;
    }

    /// Focus ring (`Tab` navigation).
    pub fn set_focused(&mut self, focused: bool) {
        self.focused = focused;
    }

    pub fn focused(&self) -> bool {
        self.focused
    }

    pub fn label(&self) -> &str {
        &self.label
    }

    pub fn is_enabled(&self) -> bool {
        self.enabled
    }

    /// Width fitted to the label.
    pub fn width(&self, text: &dyn TextLayout, theme: &Theme) -> f64 {
        let m = theme.metrics.button;
        let body = theme.typography.body.size;
        let mut w = m.pad_x * 2.0 + text.measure(&self.label, body, weight::NORMAL).width;
        if self.dropdown {
            w += m.chevron_gap + m.chevron;
        }
        w
    }

    pub fn height(&self, theme: &Theme) -> f64 {
        theme.metrics.button.height
    }

    pub fn hit(&self, rect: Rect, p: Point) -> bool {
        rect.contains(p)
    }

    /// Returns `true` if the click hit an active button.
    pub fn click_at(&self, rect: Rect, p: Point) -> bool {
        self.enabled && rect.contains(p)
    }

    pub fn paint(&self, ctx: &mut PaintCtx, rect: Rect) {
        let theme = *ctx.theme;
        let colors = theme.colors;
        // Spójnie z polami tekstowymi i menu — miękkie, zaokrąglone kontrolki.
        let radius = theme.radius.medium;
        let strong = self.enabled && (self.pressed || self.hovered);
        // Warianty kolorowe też muszą reagować na kursor — w przeciwnym razie
        // główne akcje (Zainstaluj/Otwórz) wyglądają martwo pod myszą.
        // Wyłączone kontrolki są wyraźnie wyblakłe, a nie tylko bez kliknięcia.
        let tinted = |base: Color| {
            if !self.enabled {
                base.scale_alpha(0.35)
            } else if self.pressed {
                base.lerp(Color::BLACK, 0.10)
            } else if self.hovered {
                base.lerp(Color::WHITE, 0.12)
            } else {
                base
            }
        };

        match self.variant {
            ButtonVariant::Suggested => {
                ctx.scene
                    .fill_rounded_rect(rect, radius, tinted(colors.accent));
            }
            ButtonVariant::Destructive => {
                ctx.scene
                    .fill_rounded_rect(rect, radius, tinted(colors.error));
            }
            ButtonVariant::Default => {
                let fill = if self.enabled {
                    shade(&colors, strong)
                } else {
                    colors.shade.scale_alpha(0.5)
                };
                ctx.scene.fill_rounded_rect(rect, radius, fill);
                let border = if !self.enabled {
                    colors.border.scale_alpha(0.3)
                } else if strong {
                    colors.accent.scale_alpha(0.5)
                } else {
                    colors.border.scale_alpha(0.6)
                };
                ctx.scene
                    .stroke_rounded_rect(rect, radius, if strong { 1.25 } else { 1.0 }, border);
            }
            ButtonVariant::Flat => {
                if strong {
                    ctx.scene
                        .fill_rounded_rect(rect, radius, shade(&colors, true));
                }
            }
        }

        let fg = match self.variant {
            ButtonVariant::Suggested | ButtonVariant::Destructive => {
                if self.enabled {
                    colors.accent_fg
                } else {
                    colors.dim_text
                }
            }
            _ if self.enabled => colors.text,
            _ => colors.dim_text,
        };

        let font_weight = match self.variant {
            ButtonVariant::Suggested | ButtonVariant::Destructive => weight::MEDIUM,
            _ => weight::NORMAL,
        };

        let body = theme.typography.body.size;
        let m = theme.metrics.button;
        let cy = rect.center().y;
        let label_w = ctx.measure(&self.label, body, font_weight);
        let content_w = label_w
            + if self.dropdown {
                m.chevron_gap + m.chevron
            } else {
                0.0
            };
        let start_x = rect.center().x - content_w / 2.0;
        ctx.label_left(start_x, cy, &self.label, body, font_weight, fg);

        if self.dropdown {
            let cx = start_x + label_w + m.chevron_gap + m.chevron / 2.0;
            icon::chevron_down(ctx, fg, Point::new(cx, cy), 4.0, 2.0);
        }

        if self.focused {
            paint_focus_ring(ctx, rect, radius);
        }
    }
}

fn shade(colors: &ColorScheme, strong: bool) -> Color {
    if strong {
        colors.shade.scale_alpha(1.8)
    } else {
        colors.shade
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn click_only_when_enabled_and_inside() {
        let rect = Rect::from_xywh(0.0, 0.0, 100.0, 34.0);
        let b = Button::new("OK");
        assert!(b.click_at(rect, Point::new(50.0, 17.0)));
        assert!(!b.click_at(rect, Point::new(200.0, 17.0)));
        let disabled = Button::new("OK").enabled(false);
        assert!(!disabled.click_at(rect, Point::new(50.0, 17.0)));
    }

    #[test]
    fn width_grows_with_dropdown() {
        let theme = Theme::light();
        let text = TextEngine::system();
        let plain = Button::new("Opcje");
        let dd = Button::new("Opcje").dropdown(true);
        assert!(dd.width(&text, &theme) > plain.width(&text, &theme));
    }
}
