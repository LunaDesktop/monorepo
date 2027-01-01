//! `ScrollArea` — scroll state + pointer and keyboard handling in one place.
//!
//! Immediate-model applications need to know when a click hit the bar (and not
//! the content) and when the offset changed. Previously each application did this
//! itself (its own `scroll_dragging` flag, its own `begin_drag`/`drag_to` in three
//! places). [`ScrollArea`] ties it together into one state machine:
//!
//! ```no_run
//! # use libluna_widgets::{ScrollArea, ScrollDrag};
//! # use libluna_core::{Event, Theme, Rect};
//! # fn demo(area: &mut ScrollArea, event: &Event, theme: &Theme, viewport: Rect) {
//! area.configure(viewport, 1200.0); // before handling events
//! match area.handle_pointer(event, theme) {
//!     ScrollDrag::Captured => { /* do not click through to content */ }
//!     ScrollDrag::Moved => { /* sync the offset if you keep it separately */ }
//!     ScrollDrag::Ignored => { /* normal content handling */ }
//! }
//! # }
//! ```
//!
//! [`ScrollArea`] dereferences to [`ScrollView`], so `offset()`,
//! `set_offset()`, `paint_scrollbar()` and the rest of the API work unchanged.

use std::ops::{Deref, DerefMut};

use libluna_core::{ButtonState, Event, Point, PointerButton, Rect, Theme};

use crate::scroll_view::ScrollView;

/// Scroll wheel step in pixels — shared by all applications.
pub const SCROLL_STEP: f64 = 64.0;

/// Result of handling a pointer event.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ScrollDrag {
    /// The event does not concern the scrollbar.
    Ignored,
    /// Drag captured (start/end) — the application should not click through to content.
    Captured,
    /// The offset changed — the application should sync its own state.
    Moved,
}

/// Scroll area: [`ScrollView`] + remembered viewport + drag state.
#[derive(Debug, Clone, Copy, Default)]
pub struct ScrollArea {
    view: ScrollView,
    viewport: Rect,
    dragging: bool,
}

impl ScrollArea {
    pub fn new() -> Self {
        Self::default()
    }

    /// Sets the viewport and content height before handling events.
    ///
    /// Call at the start of a frame/event handling — this way the bar and hit tests
    /// use the current geometry (also after a window resize).
    pub fn configure(&mut self, viewport: Rect, content_height: f64) {
        self.viewport = viewport;
        self.view.set_content_height(content_height);
        self.view.clamp_to_viewport(viewport);
    }

    pub fn viewport(&self) -> Rect {
        self.viewport
    }

    pub fn is_dragging(&self) -> bool {
        self.dragging
    }

    /// Left button press: grab the thumb or jump on the track.
    pub fn press(&mut self, p: Point, theme: &Theme) -> ScrollDrag {
        if self.view.begin_drag(p, self.viewport, theme) {
            self.dragging = true;
            ScrollDrag::Captured
        } else {
            ScrollDrag::Ignored
        }
    }

    /// Pointer movement while dragging.
    pub fn drag(&mut self, p: Point, theme: &Theme) -> ScrollDrag {
        if !self.dragging {
            return ScrollDrag::Ignored;
        }
        self.view.drag_to(p, self.viewport, theme);
        ScrollDrag::Moved
    }

    /// Left button release.
    pub fn release(&mut self) -> ScrollDrag {
        if !self.dragging {
            return ScrollDrag::Ignored;
        }
        self.view.end_drag();
        self.dragging = false;
        ScrollDrag::Captured
    }

    /// Convenient variant for the event loop: press/move/release.
    pub fn handle_pointer(&mut self, event: &Event, theme: &Theme) -> ScrollDrag {
        match event {
            Event::PointerButton(button)
                if button.button == PointerButton::Left && button.state == ButtonState::Pressed =>
            {
                self.press(button.position, theme)
            }
            Event::PointerMotion { position, .. } => self.drag(*position, theme),
            Event::PointerButton(button)
                if button.button == PointerButton::Left
                    && button.state == ButtonState::Released =>
            {
                self.release()
            }
            _ => ScrollDrag::Ignored,
        }
    }

    /// Wheel over the area; returns `true` when the offset changed.
    pub fn handle_wheel(&mut self, event: &Event) -> bool {
        let Event::Scroll(scroll) = event else {
            return false;
        };
        if !self.viewport.contains(scroll.position) {
            return false;
        }
        self.view
            .on_scroll(scroll.notches_y() * SCROLL_STEP, self.viewport)
    }

    /// Smooth wheel scroll + touchpad kinetic inertia over the area.
    ///
    /// Handles both [`Event::Scroll`] and [`Event::ScrollStop`].
    /// Call [`Self::tick`] each frame while it returns `true` to advance the glide.
    pub fn handle_wheel_smooth(&mut self, event: &Event, reduced_motion: bool) -> bool {
        match event {
            Event::Scroll(scroll) if self.viewport.contains(scroll.position) => {
                self.view.on_scroll_smooth(
                    scroll.notches_y() * SCROLL_STEP,
                    self.viewport,
                    reduced_motion,
                )
            }
            Event::ScrollStop { position, vy, .. } if self.viewport.contains(*position) => {
                self.view.fling(*vy, self.viewport, reduced_motion)
            }
            _ => false,
        }
    }

    /// Advances smooth scrolling and inertia by `dt` seconds.
    /// Returns `true` while another animation frame should be requested.
    pub fn tick(&mut self, dt: f64) -> bool {
        self.view.tick(dt, self.viewport)
    }

    /// PageUp/PageDown/Home/End; returns `true` when the key was consumed.
    ///
    /// Arrows are left to applications — in lists they often move the selection,
    /// not scrolling.
    pub fn handle_key(&mut self, keysym: u32) -> bool {
        let page = (self.viewport.height() * 0.85).max(1.0);
        match keysym {
            0xff55 => {
                self.view.on_scroll(-page, self.viewport);
                true
            }
            0xff56 => {
                self.view.on_scroll(page, self.viewport);
                true
            }
            0xff50 => {
                self.view.set_offset(0.0, self.viewport);
                true
            }
            0xff57 => {
                self.view
                    .set_offset(self.view.max_offset(self.viewport), self.viewport);
                true
            }
            _ => false,
        }
    }

    /// Smooth PageUp/PageDown/Home/End variant (respects `reduced_motion`).
    pub fn handle_key_smooth(&mut self, keysym: u32, reduced_motion: bool) -> bool {
        let page = (self.viewport.height() * 0.85).max(1.0);
        match keysym {
            0xff55 => {
                self.view
                    .on_scroll_smooth(-page, self.viewport, reduced_motion);
                true
            }
            0xff56 => {
                self.view
                    .on_scroll_smooth(page, self.viewport, reduced_motion);
                true
            }
            0xff50 => {
                self.view
                    .on_scroll_smooth(-self.view.target_offset(), self.viewport, reduced_motion);
                true
            }
            0xff57 => {
                let delta = self.view.max_offset(self.viewport) - self.view.target_offset();
                self.view
                    .on_scroll_smooth(delta, self.viewport, reduced_motion);
                true
            }
            _ => false,
        }
    }
}

impl Deref for ScrollArea {
    type Target = ScrollView;

    fn deref(&self) -> &Self::Target {
        &self.view
    }
}

impl DerefMut for ScrollArea {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.view
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use libluna_core::Point;

    fn area() -> (ScrollArea, Rect) {
        let viewport = Rect::from_xywh(0.0, 0.0, 200.0, 100.0);
        let mut area = ScrollArea::new();
        area.configure(viewport, 400.0);
        (area, viewport)
    }

    fn press_event(p: Point) -> Event {
        Event::PointerButton(libluna_core::PointerEvent {
            position: p,
            button: PointerButton::Left,
            state: ButtonState::Pressed,
            modifiers: libluna_core::Modifiers::default(),
        })
    }

    fn release_event(p: Point) -> Event {
        Event::PointerButton(libluna_core::PointerEvent {
            position: p,
            button: PointerButton::Left,
            state: ButtonState::Released,
            modifiers: libluna_core::Modifiers::default(),
        })
    }

    #[test]
    fn drag_through_events_scrolls_to_the_end() {
        let theme = Theme::light();
        let (mut area, viewport) = area();
        let thumb = area.thumb_rect(viewport, &theme).expect("kciuk");

        assert_eq!(
            area.handle_pointer(&press_event(thumb.center()), &theme),
            ScrollDrag::Captured
        );
        assert!(area.is_dragging());
        let end = Point::new(thumb.center().x, viewport.bottom() - 1.0);
        assert_eq!(
            area.handle_pointer(
                &Event::PointerMotion {
                    position: end,
                    modifiers: libluna_core::Modifiers::default(),
                },
                &theme
            ),
            ScrollDrag::Moved
        );
        assert_eq!(area.offset(), area.max_offset(viewport));
        assert_eq!(
            area.handle_pointer(&release_event(end), &theme),
            ScrollDrag::Captured
        );
        assert!(!area.is_dragging());
    }

    #[test]
    fn click_outside_the_bar_is_ignored() {
        let theme = Theme::light();
        let (mut area, viewport) = area();
        let _ = viewport;
        assert_eq!(
            area.handle_pointer(&press_event(Point::new(20.0, 20.0)), &theme),
            ScrollDrag::Ignored
        );
        assert!(!area.is_dragging());
    }

    #[test]
    fn wheel_and_page_keys_change_the_offset() {
        let (mut area, viewport) = area();
        let wheel = Event::Scroll(libluna_core::ScrollEvent {
            position: Point::new(50.0, 50.0),
            dx: 0.0,
            dy: 50.0,
            ..Default::default()
        });
        assert!(area.handle_wheel(&wheel));
        assert!(area.offset() > 0.0);

        assert!(area.handle_key(0xff50));
        assert_eq!(area.offset(), 0.0);
        assert!(area.handle_key(0xff57));
        assert_eq!(area.offset(), area.max_offset(viewport));
        assert!(area.handle_key(0xff55));
        assert!(area.offset() < area.max_offset(viewport));
    }

    #[test]
    fn smooth_wheel_glides_with_tick() {
        let (mut area, _viewport) = area();
        let wheel = Event::Scroll(libluna_core::ScrollEvent {
            position: Point::new(50.0, 50.0),
            dx: 0.0,
            dy: 50.0,
            ..Default::default()
        });
        assert!(area.handle_wheel_smooth(&wheel, false));
        assert!(area.is_animating());
        assert!(area.tick(1.0 / 60.0));
        assert!(area.offset() > 0.0 && area.offset() < area.target_offset());
        for _ in 0..45 {
            area.tick(1.0 / 60.0);
        }
        assert!(!area.is_animating());
        assert!((area.offset() - area.target_offset()).abs() < 1e-6);
    }
}
