//! Cursor tracking and consistent highlighting of elements under the pointer.
//!
//! The panel and launcher are drawn "manually", so they have no widget tree that
//! would remember hover itself. This type provides a single source of truth: the application feeds it
//! events (`handle_event`), and drawing queries `is_hovered`/`index`.
//!
//! For stateful widgets (`set_hovered`) there is [`Hoverable`] and [`Hover::apply`].

use libluna_core::{Color, Event, Point, Rect, Theme};

use crate::ctx::PaintCtx;

/// Cursor position on the surface (or none when the pointer left it).
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Hover {
    position: Option<Point>,
}

impl Hover {
    pub const fn new() -> Self {
        Self { position: None }
    }

    pub fn set_position(&mut self, position: Point) {
        self.position = Some(position);
    }

    pub fn clear(&mut self) {
        self.position = None;
    }

    pub fn position(&self) -> Option<Point> {
        self.position
    }

    /// Updates the position based on an input event.
    ///
    /// Returns `true` when the position actually changed (useful for deciding
    /// whether to redraw). `PointerLeave` clears hover.
    pub fn handle_event(&mut self, event: &Event) -> bool {
        match event {
            Event::PointerMotion { position, .. } => {
                if self.position != Some(*position) {
                    self.position = Some(*position);
                    true
                } else {
                    false
                }
            }
            Event::PointerLeave => {
                let had = self.position.is_some();
                self.clear();
                had
            }
            _ => false,
        }
    }

    pub fn is_hovered(&self, rect: Rect) -> bool {
        self.position.is_some_and(|p| rect.contains(p))
    }

    /// Hit test with margin — for small elements (dots, switches)
    /// that have an enlarged clickable area.
    pub fn is_hovered_within(&self, rect: Rect, margin: f64) -> bool {
        let Some(p) = self.position else {
            return false;
        };
        p.x >= rect.x() - margin
            && p.x <= rect.right() + margin
            && p.y >= rect.y() - margin
            && p.y <= rect.bottom() + margin
    }

    /// Index of the first rect under the cursor (e.g. tile or menu row).
    pub fn index(&self, rects: &[Rect]) -> Option<usize> {
        let p = self.position?;
        rects.iter().position(|r| r.contains(p))
    }

    /// Draws the standard highlight if `rect` is under the cursor.
    /// Returns `true` when something was drawn.
    pub fn paint(&self, ctx: &mut PaintCtx, rect: Rect, radius: f64) -> bool {
        if !self.is_hovered(rect) {
            return false;
        }
        ctx.scene
            .fill_rounded_rect(rect, radius, hover_fill(ctx.theme));
        true
    }

    /// Sets the hover state on a widget implementing [`Hoverable`].
    pub fn apply<W: Hoverable>(&self, rect: Rect, widget: &mut W) {
        widget.set_hovered(self.is_hovered(rect));
    }
}

/// Standard highlight color — the same one used by libLuna widgets.
pub fn hover_fill(theme: &Theme) -> Color {
    theme.colors.shade.scale_alpha(1.8)
}

/// A widget that can show the "under cursor" state.
pub trait Hoverable {
    fn set_hovered(&mut self, hovered: bool);
}

impl Hoverable for crate::button::Button {
    fn set_hovered(&mut self, hovered: bool) {
        crate::button::Button::set_hovered(self, hovered);
    }
}

impl Hoverable for crate::menu_button::MenuButton {
    fn set_hovered(&mut self, hovered: bool) {
        crate::menu_button::MenuButton::set_hovered(self, hovered);
    }
}

impl Hoverable for crate::dropdown::DropDown {
    fn set_hovered(&mut self, hovered: bool) {
        crate::dropdown::DropDown::set_hovered(self, hovered);
    }
}

impl Hoverable for crate::check_button::CheckButton {
    fn set_hovered(&mut self, hovered: bool) {
        crate::check_button::CheckButton::set_hovered(self, hovered);
    }
}

impl Hoverable for crate::switch::Switch {
    fn set_hovered(&mut self, hovered: bool) {
        crate::switch::Switch::set_hovered(self, hovered);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rect() -> Rect {
        Rect::from_xywh(10.0, 10.0, 100.0, 40.0)
    }

    #[test]
    fn motion_and_leave_update_position() {
        let mut hover = Hover::new();
        assert!(!hover.handle_event(&Event::PointerLeave));
        assert!(hover.handle_event(&Event::PointerMotion {
            position: Point::new(20.0, 20.0),
            modifiers: libluna_core::Modifiers::NONE,
        }));
        assert_eq!(hover.position(), Some(Point::new(20.0, 20.0)));
        // Ten sam punkt nie jest „zmianą”.
        assert!(!hover.handle_event(&Event::PointerMotion {
            position: Point::new(20.0, 20.0),
            modifiers: libluna_core::Modifiers::NONE,
        }));
        assert!(hover.handle_event(&Event::PointerLeave));
        assert_eq!(hover.position(), None);
    }

    #[test]
    fn hit_tests_and_margin() {
        let mut hover = Hover::new();
        hover.set_position(Point::new(15.0, 15.0));
        assert!(hover.is_hovered(rect()));
        assert!(hover.is_hovered_within(rect(), 10.0));

        // Punkt 5 px od krawędzi: margines 2 px go nie łapie, 10 px — tak.
        hover.set_position(Point::new(5.0, 5.0));
        assert!(!hover.is_hovered(rect()));
        assert!(!hover.is_hovered_within(rect(), 2.0));
        assert!(hover.is_hovered_within(rect(), 10.0));

        let rects = [
            Rect::from_xywh(0.0, 0.0, 10.0, 10.0),
            Rect::from_xywh(10.0, 10.0, 100.0, 40.0),
        ];
        hover.set_position(Point::new(15.0, 15.0));
        assert_eq!(hover.index(&rects), Some(1));

        hover.clear();
        assert!(!hover.is_hovered(rect()));
        assert_eq!(hover.index(&rects), None);
    }
}
