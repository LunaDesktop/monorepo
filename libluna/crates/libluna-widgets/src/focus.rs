//! `FocusModel` + focus ring — shared keyboard navigation.
//!
//! In the immediate model the application knows the order of controls, not their IDs.
//! It is enough to report the element count once per frame, then query
//! [`FocusModel::is_focused`]. The model handles `Tab`/`Shift+Tab`; `Enter`/space
//! activate the element (see [`is_activate_key`]).
//!
//! Focus is optional: until the user uses `Tab`, `current()` returns
//! `None`, so the mouse and application shortcuts work as before.
//!
//! ```no_run
//! # use libluna_widgets::{FocusModel, paint_focus_ring};
//! # use libluna_core::{KeyEvent, Rect};
//! # use libluna_widgets::PaintCtx;
//! # fn demo(focus: &mut FocusModel, key: &KeyEvent, ctx: &mut PaintCtx, rect: Rect) {
//! focus.set_count(3);              // order: button, field, switch
//! if focus.handle_key(key) { /* Tab consumed */ }
//! if focus.is_focused(0) {
//!     paint_focus_ring(ctx, rect, 8.0);
//! }
//! # }
//! ```

use libluna_core::{Insets, KeyEvent, Rect};

use crate::ctx::PaintCtx;

/// Tab key (XKB).
const KEY_TAB: u32 = 0xff09;

/// Keyboard focus model for a list of elements in Tab order.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct FocusModel {
    count: usize,
    current: Option<usize>,
}

impl FocusModel {
    pub const fn new() -> Self {
        Self {
            count: 0,
            current: None,
        }
    }

    /// Number of elements in the current frame. Call before handling the keyboard.
    pub fn set_count(&mut self, count: usize) {
        self.count = count;
        match self.current {
            Some(index) if index >= count => {
                self.current = count.checked_sub(1);
            }
            _ => {}
        }
    }

    pub fn count(&self) -> usize {
        self.count
    }

    /// Focus index or `None` when the user has not yet used the keyboard.
    pub fn current(&self) -> Option<usize> {
        self.current
    }

    pub fn is_focused(&self, index: usize) -> bool {
        self.current == Some(index) && index < self.count
    }

    /// Sets focus to an element (e.g. after a mouse click).
    pub fn focus(&mut self, index: usize) {
        if index < self.count {
            self.current = Some(index);
        }
    }

    pub fn clear(&mut self) {
        self.current = None;
    }

    /// Next element (wraps); from `None` starts at the first.
    pub fn next(&mut self) {
        if self.count == 0 {
            self.current = None;
            return;
        }
        self.current = Some(match self.current {
            None => 0,
            Some(index) => (index + 1) % self.count,
        });
    }

    /// Previous element (wraps); from `None` starts at the last.
    pub fn prev(&mut self) {
        if self.count == 0 {
            self.current = None;
            return;
        }
        self.current = Some(match self.current {
            None => self.count - 1,
            Some(index) => (index + self.count - 1) % self.count,
        });
    }

    /// Handles `Tab` / `Shift+Tab`; returns `true` if the key was consumed.
    pub fn handle_key(&mut self, key: &KeyEvent) -> bool {
        if key.keysym != KEY_TAB {
            return false;
        }
        if key.modifiers.shift {
            self.prev();
        } else {
            self.next();
        }
        true
    }
}

/// Whether the key activates the focused element (`Enter` / `KP_Enter` / space).
pub fn is_activate_key(key: &KeyEvent) -> bool {
    matches!(key.keysym, 0xff0d | 0xff8d | 0x20)
}

/// Draws the focus ring around a control.
///
/// Thickness and spacing come from `theme.metrics.focus` (high contrast thickens
/// the outline), and the color comes from the theme accent.
pub fn paint_focus_ring(ctx: &mut PaintCtx, rect: Rect, radius: f64) {
    let theme = *ctx.theme;
    let metrics = theme.metrics.focus;
    let ring = rect.inflate(Insets::splat(metrics.offset));
    ctx.scene.stroke_rounded_rect(
        ring,
        (radius + metrics.offset).max(0.0),
        metrics.width.max(1.0),
        theme.colors.accent,
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use libluna_core::Modifiers;

    fn key(keysym: u32, shift: bool) -> KeyEvent {
        KeyEvent {
            keysym,
            keycode: 0,
            text: None,
            state: libluna_core::ButtonState::Pressed,
            modifiers: Modifiers {
                shift,
                ..Modifiers::NONE
            },
            repeat: false,
        }
    }

    #[test]
    fn focus_is_absent_until_tab() {
        let mut focus = FocusModel::new();
        focus.set_count(3);
        assert_eq!(focus.current(), None);
        assert!(!focus.is_focused(0));
        assert!(focus.handle_key(&key(KEY_TAB, false)));
        assert_eq!(focus.current(), Some(0));
        assert!(focus.is_focused(0));
    }

    #[test]
    fn tab_wraps_in_both_directions() {
        let mut focus = FocusModel::new();
        focus.set_count(3);
        focus.next();
        focus.next();
        focus.next();
        focus.next();
        assert_eq!(focus.current(), Some(0));
        focus.prev();
        assert_eq!(focus.current(), Some(2));
    }

    #[test]
    fn shrinking_the_list_keeps_focus_valid() {
        let mut focus = FocusModel::new();
        focus.set_count(4);
        focus.focus(3);
        focus.set_count(2);
        assert_eq!(focus.current(), Some(1));
        focus.set_count(0);
        assert_eq!(focus.current(), None);
        assert!(!focus.is_focused(0));
    }

    #[test]
    fn other_keys_are_not_consumed() {
        let mut focus = FocusModel::new();
        focus.set_count(2);
        assert!(!focus.handle_key(&key(0xff52, false)));
        assert!(!focus.handle_key(&key(0xff0d, false)));
        assert!(is_activate_key(&key(0xff0d, false)));
        assert!(is_activate_key(&key(0x20, false)));
    }
}
