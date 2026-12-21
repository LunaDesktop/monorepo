//! Preferencje `luna-files` (język, domyślny widok, ukryte pliki).
//!
//! Trzymamy je w `$XDG_CONFIG_HOME/luna/files.conf` (albo `~/.config/...`).
//! Format jest celowo prosty — `klucz=wartość`, jedna para na linię — żeby plik
//! dało się edytować ręcznie i żeby nie ciągnąć do aplikacji formatu serializacji.

use std::path::{Path, PathBuf};

use libluna_widgets::ViewMode;

/// Języki, które aplikacja potrafi wybrać w Ustawieniach.
pub const LANGUAGES: [&str; 3] = ["pl", "en", "de"];

/// Zakres powiększenia listy/siatki (procent).
pub const ZOOM_MIN: u16 = 80;
pub const ZOOM_MAX: u16 = 200;
pub const ZOOM_STEP: u16 = 10;

/// Preferencje aplikacji.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Prefs {
    pub language: String,
    pub view: ViewMode,
    pub show_hidden: bool,
    /// Stały pasek statusu w dolnej krawędzi okna. Domyślnie wyłączony —
    /// wtedy pasek pojawia się tylko kontekstowo (zaznaczenie, operacje w tle).
    pub show_status_bar: bool,
    /// Powiększenie listy/siatki w procentach (80–200, domyślnie 100).
    pub zoom: u16,
}

impl Default for Prefs {
    fn default() -> Self {
        Self {
            language: libluna_i18n::Language::from_env().as_str().to_owned(),
            view: ViewMode::List,
            show_hidden: false,
            show_status_bar: false,
            zoom: 100,
        }
    }
}

impl Prefs {
    /// Wczytuje preferencje użytkownika (brak pliku = wartości domyślne).
    pub fn load() -> Self {
        config_path()
            .filter(|p| p.exists())
            .map(|p| Self::load_from(&p))
            .unwrap_or_default()
    }

    /// Zapisuje preferencje; błędy (np. brak miejsca) są ignorowane — aplikacja
    /// nie może się wywrócić tylko dlatego, że nie da się zapisać konfiguracji.
    pub fn save(&self) {
        if let Some(path) = config_path() {
            let _ = self.save_to(&path);
        }
    }

    /// Współczynnik powiększenia (1.0 = 100%).
    pub fn zoom_factor(&self) -> f64 {
        self.zoom.clamp(ZOOM_MIN, ZOOM_MAX) as f64 / 100.0
    }

    fn load_from(path: &Path) -> Self {
        let mut prefs = Self::default();
        let Ok(text) = std::fs::read_to_string(path) else {
            return prefs;
        };
        for line in text.lines() {
            let line = line.trim();
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            let Some((key, value)) = line.split_once('=') else {
                continue;
            };
            let value = value.trim();
            match key.trim() {
                "language" => {
                    if LANGUAGES.contains(&value) {
                        prefs.language = value.to_owned();
                    }
                }
                "view" => {
                    prefs.view = if value.eq_ignore_ascii_case("grid") {
                        ViewMode::Grid
                    } else {
                        ViewMode::List
                    };
                }
                "show_hidden" => prefs.show_hidden = matches!(value, "1" | "true" | "yes"),
                "show_status_bar" => prefs.show_status_bar = matches!(value, "1" | "true" | "yes"),
                "zoom" => {
                    if let Ok(zoom) = value.parse::<u16>() {
                        prefs.zoom = zoom.clamp(ZOOM_MIN, ZOOM_MAX);
                    }
                }
                _ => {}
            }
        }
        prefs
    }

    fn save_to(&self, path: &Path) -> std::io::Result<()> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let text = format!(
            "# luna-files\nlanguage={}\nview={}\nshow_hidden={}\nshow_status_bar={}\nzoom={}\n",
            self.language,
            match self.view {
                ViewMode::List => "list",
                ViewMode::Grid => "grid",
            },
            if self.show_hidden { "true" } else { "false" },
            if self.show_status_bar {
                "true"
            } else {
                "false"
            },
            self.zoom.clamp(ZOOM_MIN, ZOOM_MAX)
        );
        // Zapis przez plik tymczasowy: przerwany zapis nie zostawia pustej konfiguracji.
        let tmp = path.with_extension("conf.tmp");
        std::fs::write(&tmp, text)?;
        std::fs::rename(tmp, path)
    }
}

/// Indeks języka w [`LANGUAGES`] (dla kontrolki w Ustawieniach).
pub fn language_index(code: &str) -> usize {
    LANGUAGES.iter().position(|l| *l == code).unwrap_or(0)
}

/// Ścieżka pliku konfiguracji.
fn config_path() -> Option<PathBuf> {
    if let Some(dir) = std::env::var_os("XDG_CONFIG_HOME") {
        if !dir.is_empty() {
            return Some(PathBuf::from(dir).join("luna/files.conf"));
        }
    }
    let home = std::env::var_os("HOME")?;
    Some(PathBuf::from(home).join(".config/luna/files.conf"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_all_known_keys() {
        let dir = std::env::temp_dir().join("luna-files-prefs-test");
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("files.conf");
        std::fs::write(
            &path,
            "# komentarz\nlanguage=de\nview=grid\nshow_hidden=true\nshow_status_bar=true\nzoom=130\nnieznane=1\n",
        )
        .unwrap();
        let prefs = Prefs::load_from(&path);
        assert_eq!(prefs.language, "de");
        assert_eq!(prefs.view, ViewMode::Grid);
        assert!(prefs.show_hidden);
        assert!(prefs.show_status_bar);
        assert_eq!(prefs.zoom, 130);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn rejects_unsupported_language_and_roundtrips() {
        let dir = std::env::temp_dir().join("luna-files-prefs-roundtrip");
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("files.conf");
        std::fs::write(&path, "language=xx\nview=grid\n").unwrap();
        let mut prefs = Prefs::load_from(&path);
        assert!(LANGUAGES.contains(&prefs.language.as_str()));
        prefs.language = "pl".to_owned();
        prefs.show_hidden = true;
        prefs.show_status_bar = true;
        prefs.zoom = 150;
        prefs.save_to(&path).unwrap();
        let again = Prefs::load_from(&path);
        assert_eq!(again, prefs);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn language_index_maps_codes() {
        assert_eq!(language_index("pl"), 0);
        assert_eq!(language_index("en"), 1);
        assert_eq!(language_index("de"), 2);
        assert_eq!(language_index("nieznany"), 0);
    }
}
