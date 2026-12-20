//! `motion` — animation and interpolation (libLuna's own lightweight mechanism).
//!
//! This is not a clone of `GtkStack`/`AdwAnimation`: libLuna provides only **motion math**
//! ([`Easing`] curves and [`lerp`] interpolation), and the application holds the animation state — in line
//! with the immediate model. This lets transitions in `Stack`, revealing `Revealer`, or
//! `Toast` appearing be smoothly driven by a simple progress `t` (0..1).
//!
//! ## Reducing animation
//!
//! The `reduce_motion` accessibility setting disables motion **across the whole process**:
//! [`ThemeSettings::resolve_themed`](crate::ThemeSettings::resolve_themed) calls
//! [`set_reduce_motion`], and [`Animation`] immediately jumps to the target value.
//! The flag is per-thread (the UI is single-threaded), so tests do not affect each other.

use std::cell::Cell;

thread_local! {
    /// Whether animations should be immediate in the current thread.
    static REDUCE_MOTION: Cell<bool> = const { Cell::new(false) };
}

/// Enables/disables immediate transitions in the current thread.
pub fn set_reduce_motion(enabled: bool) {
    REDUCE_MOTION.with(|flag| flag.set(enabled));
}

/// Whether animations are reduced (`reduce_motion`).
pub fn reduce_motion() -> bool {
    REDUCE_MOTION.with(Cell::get)
}

/// Easing curve of the animation progression.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Easing {
    /// Linear (no easing).
    Linear,
    /// Slow start (accelerates).
    #[default]
    EaseIn,
    /// Fast start (decelerates near the end).
    EaseOut,
    /// Slow start and end (the most "natural").
    EaseInOut,
}

impl Easing {
    /// Maps linear progress `t` (0..1) to an eased value (0..1).
    pub fn apply(self, t: f64) -> f64 {
        let t = t.clamp(0.0, 1.0);
        match self {
            Easing::Linear => t,
            Easing::EaseIn => t * t,
            Easing::EaseOut => 1.0 - (1.0 - t) * (1.0 - t),
            Easing::EaseInOut => {
                if t < 0.5 {
                    2.0 * t * t
                } else {
                    1.0 - (-2.0 * t + 2.0).powi(2) / 2.0
                }
            }
        }
    }

    /// Interpolates `from` → `to` for progress `t` (eased with this curve).
    pub fn lerp(self, from: f64, to: f64, t: f64) -> f64 {
        from + (to - from) * self.apply(t)
    }
}

/// Linear interpolation `from` → `to` (no easing).
pub fn lerp(from: f64, to: f64, t: f64) -> f64 {
    from + (to - from) * t.clamp(0.0, 1.0)
}

/// Animated scalar: smoothly transitions to target `to` in the given time.
///
/// Driven from the application: call [`Animation::advance`] by `dt` (seconds) and the current
/// elapsed time, and read the value via [`Animation::value`]. Zero dependencies on an event loop.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Animation {
    from: f64,
    to: f64,
    progress: f64,
    easing: Easing,
}

impl Default for Animation {
    fn default() -> Self {
        Self {
            from: 0.0,
            to: 0.0,
            progress: 1.0,
            easing: Easing::EaseInOut,
        }
    }
}

impl Animation {
    /// Animation with the given curve (initial state: 0, no motion).
    pub fn new(easing: Easing) -> Self {
        Self {
            easing,
            ..Self::default()
        }
    }

    /// Current (displayed) value.
    pub fn value(&self) -> f64 {
        self.easing.lerp(self.from, self.to, self.progress)
    }

    /// Target value.
    pub fn target(&self) -> f64 {
        self.to
    }

    pub fn progress(&self) -> f64 {
        self.progress
    }

    pub fn easing(&self) -> Easing {
        self.easing
    }

    pub fn set_easing(&mut self, easing: Easing) {
        self.easing = easing;
    }

    /// Starts a smooth transition to `to` (from the current value).
    ///
    /// With `reduce_motion`, the transition is immediate.
    pub fn animate_to(&mut self, to: f64) {
        if reduce_motion() {
            self.jump_to(to);
            return;
        }
        self.from = self.value();
        self.to = to;
        self.progress = 0.0;
    }

    /// Sets the value immediately (without animation).
    pub fn jump_to(&mut self, value: f64) {
        self.from = value;
        self.to = value;
        self.progress = 1.0;
    }

    pub fn is_animating(&self) -> bool {
        self.progress < 1.0
    }

    /// Advances the animation by step `dt` with duration `duration`; returns `true` while still running.
    pub fn advance(&mut self, dt: f64, duration: f64) -> bool {
        if !self.is_animating() {
            return false;
        }
        if reduce_motion() || duration <= 0.0 {
            self.progress = 1.0;
        } else {
            self.progress = (self.progress + dt / duration).min(1.0);
        }
        self.is_animating()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn endpoints_are_preserved() {
        for e in [
            Easing::Linear,
            Easing::EaseIn,
            Easing::EaseOut,
            Easing::EaseInOut,
        ] {
            assert!((e.apply(0.0)).abs() < 1e-9);
            assert!((e.apply(1.0) - 1.0).abs() < 1e-9);
        }
    }

    #[test]
    fn ease_in_lags_and_ease_out_leads_at_midpoint() {
        assert!(Easing::EaseIn.apply(0.5) < 0.5);
        assert!(Easing::EaseOut.apply(0.5) > 0.5);
        assert!((Easing::EaseInOut.apply(0.5) - 0.5).abs() < 1e-9);
    }

    #[test]
    fn progress_is_clamped() {
        assert_eq!(Easing::Linear.apply(-1.0), 0.0);
        assert_eq!(Easing::Linear.apply(2.0), 1.0);
        assert_eq!(lerp(10.0, 20.0, 5.0), 20.0);
    }

    #[test]
    fn lerp_moves_between_values() {
        assert_eq!(lerp(0.0, 100.0, 0.25), 25.0);
        assert_eq!(Easing::Linear.lerp(10.0, 20.0, 0.5), 15.0);
    }

    #[test]
    fn animation_reaches_target_and_stops() {
        let mut a = Animation::new(Easing::Linear);
        assert!(!a.is_animating());
        assert_eq!(a.value(), 0.0);
        a.animate_to(1.0);
        assert!(a.is_animating());
        assert!(a.advance(0.5, 1.0)); // połowa czasu
        assert!((a.value() - 0.5).abs() < 1e-9);
        assert!(!a.advance(0.5, 1.0)); // koniec
        assert_eq!(a.value(), 1.0);
        assert!(!a.is_animating());
    }

    #[test]
    fn animation_jump_is_instant() {
        let mut a = Animation::new(Easing::EaseInOut);
        a.jump_to(0.75);
        assert_eq!(a.value(), 0.75);
        assert!(!a.is_animating());
        a.animate_to(0.0);
        assert_eq!(a.value(), 0.75); // start z bieżącej wartości
    }

    #[test]
    fn animation_zero_duration_completes() {
        let mut a = Animation::new(Easing::Linear);
        a.animate_to(5.0);
        // Zerowy czas trwania: pierwszy krok domyka animację.
        assert!(!a.advance(0.0, 0.0));
        assert_eq!(a.value(), 5.0);
    }

    #[test]
    fn reduced_motion_snaps_to_target() {
        set_reduce_motion(true);
        let mut a = Animation::new(Easing::EaseInOut);
        a.animate_to(0.75);
        assert_eq!(a.value(), 0.75, "start od razu w celu");
        assert!(!a.is_animating());

        set_reduce_motion(false);
        let mut b = Animation::new(Easing::Linear);
        b.animate_to(1.0);
        assert!(b.is_animating());
        // Włączenie ograniczenia w trakcie domyka animację przy najbliższym kroku.
        set_reduce_motion(true);
        assert!(!b.advance(0.1, 1.0));
        assert_eq!(b.value(), 1.0);
        set_reduce_motion(false);
    }
}
