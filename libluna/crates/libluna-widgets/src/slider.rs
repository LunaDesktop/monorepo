//! `Slider` — slider (range 0..1). Dragging is handled by the application, calling
//! [`Slider::value_at`] on motion events; the widget is responsible for appearance and geometry.

use libluna_core::{Color, Insets, Point, Rect, Theme};

use crate::ctx::PaintCtx;
use crate::focus::paint_focus_ring;

/// Slider; `rect` denotes the track (thin bar), and the handle is drawn above it.
#[derive(Debug, Clone, Copy, Default)]
pub struct Slider {
    value: f64,
    focused: bool,
}

impl Slider {
    pub fn new(value: f64) -> Self {
        Self {
            value: value.clamp(0.0, 1.0),
            focused: false,
        }
    }

    pub fn value(&self) -> f64 {
        self.value
    }

    pub fn set_value(&mut self, value: f64) {
        self.value = value.clamp(0.0, 1.0);
    }

    /// Focus ring (`Tab` navigation) drawn around the handle.
    pub fn set_focused(&mut self, focused: bool) {
        self.focused = focused;
    }

    pub fn focused(&self) -> bool {
        self.focused
    }

    /// Value for the pointer position (0..1) relative to the track.
    pub fn value_at(&self, track: Rect, p: Point) -> f64 {
        if track.width() <= 0.0 {
            return 0.0;
        }
        ((p.x - track.x()) / track.width()).clamp(0.0, 1.0)
    }

    /// Whether the point falls within the slider area (with tolerance from theme metrics).
    pub fn hit(&self, track: Rect, p: Point, theme: &Theme) -> bool {
        let m = theme.metrics.slider;
        let area = track.inflate(Insets::new(m.hit_pad, m.knob_r, m.hit_pad, m.knob_r));
        area.contains(p)
    }

    pub fn paint(&self, ctx: &mut PaintCtx, track: Rect) {
        let theme = *ctx.theme;
        let colors = theme.colors;
        let knob_r = theme.metrics.slider.knob_r;
        ctx.scene
            .fill_rounded_rect(track, track.height() / 2.0, colors.shade);

        let filled_w = track.width() * self.value;
        if filled_w > 0.0 {
            let filled = Rect::from_xywh(track.x(), track.y(), filled_w, track.height());
            ctx.scene
                .fill_rounded_rect(filled, track.height() / 2.0, colors.accent);
        }

        let cy = track.center().y;
        let knob_cx = track.x() + filled_w;
        let knob = Rect::from_xywh(knob_cx - knob_r, cy - knob_r, knob_r * 2.0, knob_r * 2.0);
        ctx.scene.fill_rounded_rect(knob, knob_r, Color::WHITE);
        ctx.scene
            .stroke_rounded_rect(knob, knob_r, 1.0, colors.border);

        if self.focused {
            paint_focus_ring(ctx, knob, knob_r);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn track() -> Rect {
        Rect::from_xywh(100.0, 50.0, 200.0, 6.0)
    }

    #[test]
    fn value_at_maps_and_clamps() {
        let s = Slider::new(0.0);
        assert!((s.value_at(track(), Point::new(100.0, 53.0)) - 0.0).abs() < 1e-9);
        assert!((s.value_at(track(), Point::new(200.0, 53.0)) - 0.5).abs() < 1e-9);
        assert!((s.value_at(track(), Point::new(500.0, 53.0)) - 1.0).abs() < 1e-9);
    }

    #[test]
    fn hit_has_vertical_tolerance() {
        let theme = Theme::light();
        let s = Slider::new(0.5);
        assert!(s.hit(track(), Point::new(150.0, 53.0), &theme));
        assert!(s.hit(track(), Point::new(150.0, 40.0), &theme)); // nad torem, w tolerancji
        assert!(!s.hit(track(), Point::new(50.0, 53.0), &theme)); // poza torem w poziomie
    }
}
