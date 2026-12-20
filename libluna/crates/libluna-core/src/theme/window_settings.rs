//! Window decoration settings (`~/.config/luna/window.conf`).
//!
//! The Selene compositor draws the title bar of windows that negotiated server-side
//! decorations (SSD). This file selects its appearance — without logging out. The same
//! preference is read by libLuna applications, so the window bar (CSD) and frame (SSD) are
//! always consistent.
//!
//! # Window decoration settings
//!
//! Selene draws server-side decorations and libLuna apps draw their own title
//! bar. Both read this file, so the choice applies to the whole desktop.

use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

use crate::config::{config_file, parse_pairs, save_atomic};

/// Concrete title bar appearance (result of resolving the preference).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum DecorationsStyle {
    /// Bar like in libLuna applications: title + minimize/maximize/close icons.
    #[default]
    Luna,
    /// Colored buttons (yellow/blue/red) without icons.
    Colorful,
}

impl DecorationsStyle {
    pub const ALL: [DecorationsStyle; 2] = [DecorationsStyle::Luna, DecorationsStyle::Colorful];

    pub fn key(self) -> &'static str {
        match self {
            Self::Luna => "luna",
            Self::Colorful => "colorful",
        }
    }

    pub fn from_key(value: &str) -> Option<Self> {
        match value.trim().to_ascii_lowercase().as_str() {
            "luna" | "native" | "luna-like" | "default" => Some(Self::Luna),
            "colorful" | "colourful" | "heroic" | "macos" | "mac" | "colored" => {
                Some(Self::Colorful)
            }
            _ => None,
        }
    }
}

/// User choice: default decorations, decorations from the theme, or forced colored.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum DecorationsPreference {
    /// Always the default Luna bar (monochrome icons).
    #[default]
    Default,
    /// Bar described by the active theme (`.theme`: `decorations = …`).
    Theme,
    /// Forced colored buttons, regardless of the theme.
    Colorful,
}

impl DecorationsPreference {
    pub const ALL: [DecorationsPreference; 3] = [
        DecorationsPreference::Default,
        DecorationsPreference::Theme,
        DecorationsPreference::Colorful,
    ];

    pub fn key(self) -> &'static str {
        match self {
            Self::Default => "default",
            Self::Theme => "theme",
            Self::Colorful => "colorful",
        }
    }

    pub fn from_key(value: &str) -> Option<Self> {
        match value.trim().to_ascii_lowercase().as_str() {
            "default" | "domyslne" | "domyślne" | "luna" | "native" | "luna-like" => {
                Some(Self::Default)
            }
            "theme" | "motyw" | "motywu" => Some(Self::Theme),
            "colorful" | "colourful" | "heroic" | "macos" | "mac" | "kolorowe" => {
                Some(Self::Colorful)
            }
            _ => None,
        }
    }

    /// Resolves the preference to a concrete style. `theme` is the style defined in the theme.
    pub fn resolve(self, theme: DecorationsStyle) -> DecorationsStyle {
        match self {
            Self::Default => DecorationsStyle::Luna,
            Self::Theme => theme,
            Self::Colorful => DecorationsStyle::Colorful,
        }
    }
}

/// Window settings.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct WindowSettings {
    pub decorations: DecorationsPreference,
}

impl WindowSettings {
    pub fn config_path() -> Option<PathBuf> {
        // Override dla podglądów/dokumentacji: pozwala uniezależnić zrzuty od
        // osobistego `window.conf` użytkownika.
        if let Some(path) = std::env::var_os("LUNA_WINDOW_CONF") {
            if !path.is_empty() {
                return Some(PathBuf::from(path));
            }
        }
        config_file("window.conf")
    }

    pub fn load() -> Self {
        Self::config_path()
            .and_then(|path| std::fs::read_to_string(path).ok())
            .map(|text| Self::parse(&text))
            .unwrap_or_default()
    }

    pub fn parse(text: &str) -> Self {
        let mut out = Self::default();
        for (key, value) in parse_pairs(text) {
            if key == "decorations" {
                if let Some(style) = DecorationsPreference::from_key(&value) {
                    out.decorations = style;
                }
            }
        }
        out
    }

    pub fn render(&self) -> String {
        format!(
            "# Luna — okna\n\
             # decorations: default | theme | colorful\n\
             decorations = {}\n",
            self.decorations.key()
        )
    }

    pub fn save_local(&self, path: &Path) -> std::io::Result<()> {
        save_atomic(path, &self.render())
    }

    pub fn save(&self) -> std::io::Result<()> {
        match Self::config_path() {
            Some(path) => self.save_local(&path),
            None => Ok(()),
        }
    }
}

/// `window.conf` with a short cache — the title bar may query every frame.
fn cached_settings() -> WindowSettings {
    static CACHE: OnceLock<Mutex<(Instant, WindowSettings)>> = OnceLock::new();
    let cache = CACHE.get_or_init(|| {
        Mutex::new((
            Instant::now() - Duration::from_secs(5),
            WindowSettings::load(),
        ))
    });
    let mut guard = cache.lock().unwrap_or_else(|err| err.into_inner());
    if guard.0.elapsed() >= Duration::from_secs(1) {
        *guard = (Instant::now(), WindowSettings::load());
    }
    guard.1
}

/// Resolves the user preference relative to the style declared in the theme.
///
/// Shared by CSD widgets (`HeaderBar`) and the SSD frame (`Selene`) — so
/// the window bar and its content always use the same variant, even when
/// the preference changes in Settings.
pub fn effective_decorations(theme: DecorationsStyle) -> DecorationsStyle {
    cached_settings().decorations.resolve(theme)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_to_the_luna_style() {
        assert_eq!(
            WindowSettings::default().decorations,
            DecorationsPreference::Default
        );
        assert_eq!(
            DecorationsPreference::Default.resolve(DecorationsStyle::Colorful),
            DecorationsStyle::Luna
        );
    }

    #[test]
    fn round_trips_preferences_and_aliases() {
        for pref in DecorationsPreference::ALL {
            let settings = WindowSettings { decorations: pref };
            assert_eq!(WindowSettings::parse(&settings.render()), settings);
        }
        assert_eq!(
            DecorationsPreference::from_key("heroic"),
            Some(DecorationsPreference::Colorful)
        );
        assert_eq!(
            DecorationsPreference::from_key("luna"),
            Some(DecorationsPreference::Default)
        );
        assert_eq!(
            DecorationsPreference::from_key("motyw"),
            Some(DecorationsPreference::Theme)
        );
        assert_eq!(
            WindowSettings::parse("decorations = colorful\n").decorations,
            DecorationsPreference::Colorful
        );
    }

    #[test]
    fn theme_preference_keeps_the_theme_style() {
        assert_eq!(
            DecorationsPreference::Theme.resolve(DecorationsStyle::Colorful),
            DecorationsStyle::Colorful
        );
        assert_eq!(
            DecorationsPreference::Theme.resolve(DecorationsStyle::Luna),
            DecorationsStyle::Luna
        );
    }
}
