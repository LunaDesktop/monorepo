//! `ViewSwitcher` — segmented view switcher (e.g. `List | Grid`, `Light | Dark | Auto`).
//!
//! Immediate widget: holds the labels and current selection. The application calls [`ViewSwitcher::paint`]
//! as well as [`ViewSwitcher::click_at`] / [`ViewSwitcher::index_at`].

use libluna_core::style::weight;
use libluna_core::{Color, Insets, Point, Rect};

use crate::ctx::PaintCtx;

/// Segmented view switcher.
#[derive(Debug, Clone)]
pub struct ViewSwitcher {
    labels: Vec<String>,
    selected: usize,
    hovered: Option<usize>,
    enabled: bool,
}

impl ViewSwitcher {
    /// Creates a switcher with a list of labels (the first is selected).
    pub fn new<I, S>(labels: I) -> Self
    where
        I: IntoIterator<Item = S>,
        S: Into<String>,
    {
        Self {
            labels: labels.into_iter().map(Into::into).collect(),
            selected: 0,
            hovered: None,
            enabled: true,
        }
    }

    /// Whether the switcher responds to input and draws the active selection.
    pub fn enabled(&self) -> bool {
        self.enabled
    }

    /// Enables/disables the whole switcher (e.g. a mode locked by the theme).
    pub fn set_enabled(&mut self, enabled: bool) {
        self.enabled = enabled;
        if !enabled {
            self.hovered = None;
        }
    }

    pub fn labels(&self) -> &[String] {
        &self.labels
    }

    pub fn count(&self) -> usize {
        self.labels.len()
    }

    pub fn selected(&self) -> usize {
        self.selected
    }

    pub fn selected_label(&self) -> Option<&str> {
        self.labels.get(self.selected).map(String::as_str)
    }

    /// Sets the selection (out-of-range values are clamped).
    pub fn set_selected(&mut self, index: usize) {
        if !self.labels.is_empty() {
            self.selected = index.min(self.labels.len() - 1);
        }
    }

    /// Sets the highlight (e.g. from pointer position).
    pub fn set_hovered(&mut self, hovered: Option<usize>) {
        self.hovered = if self.enabled { hovered } else { None };
    }

    /// Rectangles of consecutive segments (equal division of width `rect`).
    pub fn segments(&self, rect: Rect) -> Vec<Rect> {
        let n = self.labels.len();
        if n == 0 || rect.width() <= 0.0 {
            return Vec::new();
        }
        let w = rect.width() / n as f64;
        (0..n)
            .map(|i| Rect::from_xywh(rect.x() + i as f64 * w, rect.y(), w, rect.height()))
            .collect()
    }

    /// Index of the segment at point `p` (or `None`).
    pub fn index_at(&self, rect: Rect, p: Point) -> Option<usize> {
        if !self.enabled || !rect.contains(p) {
            return None;
        }
        let n = self.labels.len();
        if n == 0 {
            return None;
        }
        let rel = (p.x - rect.x()) / rect.width();
        Some(((rel * n as f64) as usize).min(n - 1))
    }

    /// Handles a click: sets the selection. Returns `true` if the selection changed.
    pub fn click_at(&mut self, rect: Rect, p: Point) -> bool {
        match self.index_at(rect, p) {
            Some(i) if i != self.selected => {
                self.selected = i;
                true
            }
            _ => false,
        }
    }

    /// Draws the switcher in rectangle `rect`.
    pub fn paint(&self, ctx: &mut PaintCtx, rect: Rect) {
        let theme = ctx.theme;
        let radius = theme.radius;
        let colors = theme.colors;
        let size = theme.typography.body.size;

        // Tło-segment „szyny”. Wyłączony przełącznik jest wyraźnie przygaszony.
        let track = rect.inflate(Insets::splat(theme.metrics.segmented.track_pad));
        let track_color = if self.enabled {
            colors.shade
        } else {
            colors.shade.scale_alpha(0.55)
        };
        ctx.scene
            .fill_rounded_rect(track, radius.medium, track_color);

        for (i, seg) in self.segments(rect).iter().enumerate() {
            let selected = i == self.selected;
            let hovered = self.enabled && self.hovered == Some(i);
            if selected {
                let fill = if !self.enabled {
                    colors.shade.scale_alpha(1.5)
                } else if hovered {
                    colors.accent.lerp(Color::BLACK, 0.08)
                } else {
                    colors.accent
                };
                ctx.scene.fill_rounded_rect(*seg, radius.small, fill);
            } else if hovered {
                ctx.scene.fill_rounded_rect(
                    *seg,
                    radius.small,
                    crate::hover::hover_fill(theme),
                );
            }
            let fg = if !self.enabled {
                colors.dim_text.scale_alpha(0.75)
            } else if selected {
                colors.accent_fg
            } else {
                colors.text
            };
            let label = &self.labels[i];
            ctx.label_center(
                seg.center().x,
                seg.center().y,
                label,
                size,
                weight::MEDIUM,
                fg,
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rect() -> Rect {
        Rect::from_xywh(0.0, 0.0, 240.0, 32.0)
    }

    #[test]
    fn segments_partition_width() {
        let vs = ViewSwitcher::new(["A", "B", "C"]);
        let segs = vs.segments(rect());
        assert_eq!(segs.len(), 3);
        assert_eq!(segs[0], Rect::from_xywh(0.0, 0.0, 80.0, 32.0));
        assert_eq!(segs[2].right(), 240.0);
    }

    #[test]
    fn index_at_maps_points() {
        let vs = ViewSwitcher::new(["A", "B", "C"]);
        let r = rect();
        assert_eq!(vs.index_at(r, Point::new(10.0, 16.0)), Some(0));
        assert_eq!(vs.index_at(r, Point::new(90.0, 16.0)), Some(1));
        assert_eq!(vs.index_at(r, Point::new(200.0, 16.0)), Some(2));
        assert_eq!(vs.index_at(r, Point::new(300.0, 16.0)), None);
    }

    #[test]
    fn click_changes_selection_only_once() {
        let mut vs = ViewSwitcher::new(["A", "B", "C"]);
        assert!(vs.click_at(rect(), Point::new(90.0, 16.0)));
        assert_eq!(vs.selected(), 1);
        assert_eq!(vs.selected_label(), Some("B"));
        // Klik w już wybrany segment nic nie zmienia.
        assert!(!vs.click_at(rect(), Point::new(90.0, 16.0)));
    }

    #[test]
    fn disabled_switcher_ignores_pointer() {
        let mut vs = ViewSwitcher::new(["A", "B", "C"]);
        vs.set_enabled(false);
        assert_eq!(vs.index_at(rect(), Point::new(90.0, 16.0)), None);
        assert!(!vs.click_at(rect(), Point::new(90.0, 16.0)));
        assert_eq!(vs.selected(), 0);
        vs.set_hovered(Some(1));
        assert_eq!(vs.hovered, None);
    }
}
