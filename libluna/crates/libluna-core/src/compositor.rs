//! Compositor tuning stored in `~/.config/luna/compositor.conf`.
//!
//! A plain INI-style file (`key = value`, optional `[section]` headers) so the
//! window-switcher behaviour can be tweaked by hand or by Settings without a
//! rebuild. Missing keys fall back to the defaults below.
//!
//! Ustawienia kompozytora w `~/.config/luna/compositor.conf`. Zwykły plik
//! w stylu INI (`klucz = wartość`, opcjonalne nagłówki `[sekcja]`), więc
//! zachowanie przełącznika okien można zmienić ręcznie albo z Ustawień bez
//! przebudowy. Brakujące klucze biorą wartości domyślne.

use std::path::PathBuf;

use crate::config::{config_dir, save_atomic};

/// Default cooldown before the switcher can be opened again (milliseconds).
///
/// Domyślny cooldown przed ponownym otwarciem przełącznika (milisekundy).
pub const DEFAULT_SWITCHER_COOLDOWN_MS: u64 = 600;
/// Default preview height relative to the list card.
///
/// Domyślna wysokość podglądu względem karty z listą.
pub const DEFAULT_SWITCHER_PREVIEW_SCALE: f64 = 0.6;
/// Allowed cooldown range (milliseconds).
///
/// Dozwolony zakres cooldownu (milisekundy).
pub const COOLDOWN_RANGE: (u64, u64) = (0, 5_000);
/// Allowed preview scale range.
///
/// Dozwolony zakres skali podglądu.
pub const PREVIEW_SCALE_RANGE: (f64, f64) = (0.4, 1.0);

/// Tunable compositor behaviour.
///
/// Konfigurowalne zachowanie kompozytora.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CompositorSettings {
    switcher_cooldown_ms: u64,
    switcher_preview_scale: f64,
}

impl Default for CompositorSettings {
    fn default() -> Self {
        Self {
            switcher_cooldown_ms: DEFAULT_SWITCHER_COOLDOWN_MS,
            switcher_preview_scale: DEFAULT_SWITCHER_PREVIEW_SCALE,
        }
    }
}

impl CompositorSettings {
    pub fn config_path() -> Option<PathBuf> {
        Some(config_dir()?.join("compositor.conf"))
    }

    /// Loads the file, falling back to the defaults when it is missing.
    ///
    /// Wczytuje plik, a przy jego braku bierze wartości domyślne.
    pub fn load() -> Self {
        match Self::config_path().and_then(|path| std::fs::read_to_string(path).ok()) {
            Some(text) => Self::parse(&text),
            None => Self::default(),
        }
    }

    pub fn parse(text: &str) -> Self {
        let mut settings = Self::default();
        for line in text.lines() {
            let line = line.trim();
            // Skip blanks, comments and `[section]` headers; we keep the format
            // INI-friendly even though keys are already unique.
            //
            // Pomijamy puste linie, komentarze i nagłówki `[sekcja]`; format jest
            // przyjazny INI, choć klucze są już unikatowe.
            if line.is_empty() || line.starts_with('#') || line.starts_with(';') {
                continue;
            }
            if line.starts_with('[') {
                continue;
            }
            let Some((key, value)) = line.split_once('=') else {
                continue;
            };
            match key.trim() {
                "switcher_cooldown_ms" => {
                    if let Ok(ms) = value.trim().parse::<u64>() {
                        settings.set_cooldown_ms(ms);
                    }
                }
                "switcher_preview_scale" => {
                    if let Ok(scale) = value.trim().parse::<f64>() {
                        settings.set_preview_scale(scale);
                    }
                }
                _ => {}
            }
        }
        settings
    }

    pub fn render(&self) -> String {
        let mut out = String::from(
            "# Luna — compositor settings\n\
             # switcher_cooldown_ms: minimum time before the switcher can reopen.\n\
             # switcher_preview_scale: preview height relative to the list card (0.4–1.0).\n\
             [switcher]\n",
        );
        out.push_str(&format!(
            "switcher_cooldown_ms = {}\n",
            self.switcher_cooldown_ms
        ));
        out.push_str(&format!(
            "switcher_preview_scale = {}\n",
            self.switcher_preview_scale
        ));
        out
    }

    pub fn save(&self) -> std::io::Result<()> {
        let Some(path) = Self::config_path() else {
            return Ok(());
        };
        save_atomic(&path, &self.render())
    }

    pub fn switcher_cooldown_ms(&self) -> u64 {
        self.switcher_cooldown_ms
    }

    pub fn switcher_preview_scale(&self) -> f64 {
        self.switcher_preview_scale
    }

    pub fn set_cooldown_ms(&mut self, ms: u64) {
        self.switcher_cooldown_ms = ms.clamp(COOLDOWN_RANGE.0, COOLDOWN_RANGE.1);
    }

    pub fn set_preview_scale(&mut self, scale: f64) {
        if scale.is_finite() {
            self.switcher_preview_scale = scale.clamp(PREVIEW_SCALE_RANGE.0, PREVIEW_SCALE_RANGE.1);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_are_sane() {
        let settings = CompositorSettings::default();
        assert_eq!(
            settings.switcher_cooldown_ms(),
            DEFAULT_SWITCHER_COOLDOWN_MS
        );
        assert_eq!(
            settings.switcher_preview_scale(),
            DEFAULT_SWITCHER_PREVIEW_SCALE
        );
    }

    #[test]
    fn parses_ini_with_sections_and_comments() {
        let settings = CompositorSettings::parse(
            "[switcher]\n# comment\nswitcher_cooldown_ms = 250\nswitcher_preview_scale = 0.6\n",
        );
        assert_eq!(settings.switcher_cooldown_ms(), 250);
        assert_eq!(settings.switcher_preview_scale(), 0.6);
    }

    #[test]
    fn clamps_out_of_range_values() {
        let settings = CompositorSettings::parse(
            "switcher_cooldown_ms = 999999\nswitcher_preview_scale = 9.0\n",
        );
        assert_eq!(settings.switcher_cooldown_ms(), COOLDOWN_RANGE.1);
        assert_eq!(settings.switcher_preview_scale(), PREVIEW_SCALE_RANGE.1);
    }

    #[test]
    fn renders_a_round_trippable_file() {
        let mut settings = CompositorSettings::default();
        settings.set_cooldown_ms(1234);
        settings.set_preview_scale(0.7);
        let parsed = CompositorSettings::parse(&settings.render());
        assert_eq!(parsed, settings);
    }
}
