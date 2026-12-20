//! Screen scale: converting logical pixels to physical and back.
//!
//! The whole toolkit operates on logical pixels; [`Scale`] appears only
//! in the drawing and input handling layer (Wayland passes coordinates
//! in logical pixels, and the buffer in physical pixels).

/// Scaling factor (e.g. `2.0` for HiDPI, `1.0` for a regular display).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Scale(f64);

impl Scale {
    /// 1:1 scale.
    pub const ONE: Scale = Scale(1.0);

    pub const fn new(factor: f64) -> Self {
        Self(factor)
    }

    /// From the integer scale — typical values are 1, 2, 3.
    pub const fn integer(factor: i32) -> Self {
        Self(factor as f64)
    }

    pub const fn factor(&self) -> f64 {
        self.0
    }

    pub fn to_physical(&self, logical: f64) -> f64 {
        logical * self.0
    }

    /// Snaps a logical coordinate to the nearest physical pixel edge.
    pub fn snap(&self, logical: f64) -> f64 {
        if self.0.abs() <= f64::EPSILON {
            return logical;
        }
        self.to_physical(logical).round() / self.0
    }

    /// Converts a coordinate to physical and rounds to a whole pixel.
    pub fn to_physical_snapped(&self, logical: f64) -> f64 {
        self.to_physical(logical).round()
    }

    pub fn to_logical(&self, physical: f64) -> f64 {
        physical / self.0
    }

    /// Physical size (rounded up), useful for buffer allocation.
    pub fn physical_size(&self, width: f64, height: f64) -> (u32, u32) {
        (
            self.to_physical(width).ceil().max(0.0) as u32,
            self.to_physical(height).ceil().max(0.0) as u32,
        )
    }
}

impl Default for Scale {
    fn default() -> Self {
        Scale::ONE
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn conversion_roundtrip() {
        let s = Scale::integer(2);
        assert_eq!(s.to_physical(10.0), 20.0);
        assert_eq!(s.to_logical(20.0), 10.0);
    }

    #[test]
    fn snapping_lands_on_physical_pixels_at_fractional_scale() {
        let s = Scale::new(1.25);
        assert_eq!(s.to_physical_snapped(10.0), 13.0);
        assert_eq!(s.snap(10.0) * s.factor(), 13.0);
        assert_eq!(s.to_physical_snapped(10.4), 13.0);
        assert_eq!(s.to_physical_snapped(10.6), 13.0);
    }

    #[test]
    fn physical_size_rounds_up() {
        let s = Scale::new(1.5);
        assert_eq!(s.physical_size(10.0, 3.0), (15, 5));
        let s = Scale::new(1.25);
        assert_eq!(s.physical_size(10.0, 10.0), (13, 13));
    }
}
