//! Ustawienia dekoracji okien (`~/.config/luna/window.conf`).
//!
//! Kompozytor Selene rysuje pasek tytułu okien, które negocjowały dekoracje po
//! stronie serwera (SSD). Ten plik wybiera jego wygląd — bez wylogowania. Tę samą
//! preferencję czytają aplikacje libLuny, więc pasek okna (CSD) i ramka (SSD) są
//! zawsze spójne.
//!
//! # Window decoration settings
//!
//! Selene draws server-side decorations and libLuna apps draw their own title
//! bar. Both read this file, so the choice applies to the whole desktop.

use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

use crate::config::{config_file, parse_pairs, save_atomic};

/// Konkretny wygląd paska tytułu (wynik rozstrzygnięcia preferencji).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum DecorationsStyle {
    /// Pasek jak w aplikacjach libLuny: tytuł + ikony minimalizuj/maksymalizuj/zamknij.
    #[default]
    Luna,
    /// Kolorowe przyciski (żółty/niebieski/czerwony) bez ikon.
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

/// Wybór użytkownika: domyślne dekoracje, dekoracje z motywu albo wymuszone kolorowe.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum DecorationsPreference {
    /// Zawsze domyślny pasek Luny (monochromatyczne ikony).
    #[default]
    Default,
    /// Pasek opisany przez aktywny motyw (`.theme`: `decorations = …`).
    Theme,
    /// Wymuszone kolorowe przyciski, niezależnie od motywu.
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

    /// Rozstrzyga preferencję na konkretny styl. `theme` to styl zdefiniowany w motywie.
    pub fn resolve(self, theme: DecorationsStyle) -> DecorationsStyle {
        match self {
            Self::Default => DecorationsStyle::Luna,
            Self::Theme => theme,
            Self::Colorful => DecorationsStyle::Colorful,
        }
    }
}

/// Ustawienia okien.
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

/// `window.conf` z krótkim cache — pasek tytułu może pytać co klatkę.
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

/// Rozstrzyga preferencję użytkownika względem stylu zadeklarowanego w motywie.
///
/// Wspólne dla widgetów CSD (`HeaderBar`) i ramki SSD (`Selene`) — dzięki temu
/// pasek okna i jego treść zawsze używają tego samego wariantu, także gdy
/// preferencja zmieni się w Ustawieniach.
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
