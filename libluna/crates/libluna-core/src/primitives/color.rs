//! Color in the sRGB space with an alpha channel.
//!
//! Channels are stored as `f32` in the range `0.0..=1.0`, **not premultiplied**
//! (non-premultiplied). Premultiplication, if the backend requires it, is done by the drawing layer.

/// RGBA color in sRGB, channels `0.0..=1.0`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Color {
    pub r: f32,
    pub g: f32,
    pub b: f32,
    pub a: f32,
}

impl Color {
    pub const TRANSPARENT: Color = Color {
        r: 0.0,
        g: 0.0,
        b: 0.0,
        a: 0.0,
    };
    pub const BLACK: Color = Color {
        r: 0.0,
        g: 0.0,
        b: 0.0,
        a: 1.0,
    };
    pub const WHITE: Color = Color {
        r: 1.0,
        g: 1.0,
        b: 1.0,
        a: 1.0,
    };

    /// Opaque color from channels `0.0..=1.0`.
    pub const fn rgb(r: f32, g: f32, b: f32) -> Self {
        Self { r, g, b, a: 1.0 }
    }

    /// Color from channels `0.0..=1.0`, with explicit alpha.
    pub const fn rgba(r: f32, g: f32, b: f32, a: f32) -> Self {
        Self { r, g, b, a }
    }

    /// From 8-bit channels (e.g. `#3584e4` → `from_rgba8(0x35, 0x84, 0xe4, 255)`).
    pub const fn from_rgba8(r: u8, g: u8, b: u8, a: u8) -> Self {
        Self {
            r: r as f32 / 255.0,
            g: g as f32 / 255.0,
            b: b as f32 / 255.0,
            a: a as f32 / 255.0,
        }
    }

    /// Write to 8-bit channels, clamped to the range.
    pub fn to_rgba8(&self) -> [u8; 4] {
        [to_u8(self.r), to_u8(self.g), to_u8(self.b), to_u8(self.a)]
    }

    /// The same color with a different alpha.
    pub const fn with_alpha(self, a: f32) -> Self {
        Self { a, ..self }
    }

    /// The same color (RGB) with alpha multiplied by `factor` (0.0..=1.0 is preserved).
    pub const fn scale_alpha(self, factor: f32) -> Self {
        Self {
            a: self.a * factor,
            ..self
        }
    }

    /// Linear interpolation of channels (`t = 0` → `self`, `t = 1` → `other`).
    ///
    /// Interpolation is in sRGB (sufficient for UI animations); eventually it can be
    /// switched to linear space.
    pub fn lerp(self, other: Color, t: f32) -> Color {
        let t = t.clamp(0.0, 1.0);
        let mix = |a: f32, b: f32| a + (b - a) * t;
        Color {
            r: mix(self.r, other.r),
            g: mix(self.g, other.g),
            b: mix(self.b, other.b),
            a: mix(self.a, other.a),
        }
    }

    /// Formats the color as `#rrggbb` (or `#rrggbbaa` when not fully opaque).
    pub fn to_hex(&self) -> String {
        let [r, g, b, a] = self.to_rgba8();
        if a == 255 {
            format!("#{r:02x}{g:02x}{b:02x}")
        } else {
            format!("#{r:02x}{g:02x}{b:02x}{a:02x}")
        }
    }

    /// Relative luminance (WCAG 2.x, sRGB). Alpha is ignored.
    pub fn luminance(&self) -> f32 {
        let linear = |c: f32| {
            if c <= 0.03928 {
                c / 12.92
            } else {
                ((c + 0.055) / 1.055).powf(2.4)
            }
        };
        0.2126 * linear(self.r) + 0.7152 * linear(self.g) + 0.0722 * linear(self.b)
    }

    /// WCAG contrast ratio (1.0..=21.0) between two colors. Alpha is ignored.
    pub fn contrast_ratio(&self, other: Color) -> f32 {
        let a = self.luminance();
        let b = other.luminance();
        let (light, dark) = if a >= b { (a, b) } else { (b, a) };
        (light + 0.05) / (dark + 0.05)
    }

    /// Color in `#rrggbb`, `#rrggbbaa`, `#rgb`, or `#rgba` format.
    pub fn from_hex(hex: &str) -> Option<Color> {
        let hex = hex.strip_prefix('#').unwrap_or(hex);
        if !hex.is_ascii() {
            return None;
        }
        let byte = |s: &str| u8::from_str_radix(s, 16).ok();
        match hex.len() {
            3 => {
                let r = byte(&hex[0..1])?;
                let g = byte(&hex[1..2])?;
                let b = byte(&hex[2..3])?;
                Some(Color::from_rgba8(r * 17, g * 17, b * 17, 255))
            }
            4 => {
                let r = byte(&hex[0..1])?;
                let g = byte(&hex[1..2])?;
                let b = byte(&hex[2..3])?;
                let a = byte(&hex[3..4])?;
                Some(Color::from_rgba8(r * 17, g * 17, b * 17, a * 17))
            }
            6 => {
                let r = byte(&hex[0..2])?;
                let g = byte(&hex[2..4])?;
                let b = byte(&hex[4..6])?;
                Some(Color::from_rgba8(r, g, b, 255))
            }
            8 => {
                let r = byte(&hex[0..2])?;
                let g = byte(&hex[2..4])?;
                let b = byte(&hex[4..6])?;
                let a = byte(&hex[6..8])?;
                Some(Color::from_rgba8(r, g, b, a))
            }
            _ => None,
        }
    }
}

fn to_u8(v: f32) -> u8 {
    (v.clamp(0.0, 1.0) * 255.0).round() as u8
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rgba8_roundtrip() {
        let c = Color::from_rgba8(0x35, 0x84, 0xe4, 0xff);
        assert_eq!(c.to_rgba8(), [0x35, 0x84, 0xe4, 0xff]);
        assert_eq!(c.to_hex(), "#3584e4");
        assert_eq!(Color::from_rgba8(1, 2, 3, 128).to_hex(), "#01020380");
    }

    #[test]
    fn luminance_and_contrast_cover_extremes() {
        let black = Color::BLACK;
        let white = Color::WHITE;
        assert!((black.luminance() - 0.0).abs() < 1e-6);
        assert!((white.luminance() - 1.0).abs() < 1e-6);
        assert!((black.contrast_ratio(white) - 21.0).abs() < 0.01);
        assert!((white.contrast_ratio(white) - 1.0).abs() < 0.01);
    }

    #[test]
    fn hex_parsing() {
        assert_eq!(Color::from_hex("#ffffff"), Some(Color::WHITE));
        assert_eq!(
            Color::from_hex("3584e4"),
            Some(Color::from_rgba8(0x35, 0x84, 0xe4, 255))
        );
        assert_eq!(Color::from_hex("#fff"), Some(Color::WHITE));
        assert_eq!(
            Color::from_hex("#00000080"),
            Some(Color::from_rgba8(0, 0, 0, 0x80))
        );
        assert_eq!(Color::from_hex("#12345"), None);
        assert_eq!(Color::from_hex("nie-hex"), None);
    }

    #[test]
    fn lerp_midpoint() {
        let m = Color::BLACK.lerp(Color::WHITE, 0.5);
        assert!((m.r - 0.5).abs() < 1e-6);
        assert!((m.a - 1.0).abs() < 1e-6);
    }

    #[test]
    fn lerp_clamps_t() {
        assert_eq!(Color::BLACK.lerp(Color::WHITE, -1.0), Color::BLACK);
        assert_eq!(Color::BLACK.lerp(Color::WHITE, 2.0), Color::WHITE);
    }

    #[test]
    fn alpha_helpers() {
        let c = Color::WHITE.scale_alpha(0.5).with_alpha(0.25);
        assert!((c.a - 0.25).abs() < 1e-6);
    }
}
