//! Interface font: choosing a font and installing one from disk.
//!
//! The renderer is file-based (`fontdue`), so a choice is the path to a regular
//! face plus an optional bold face. Those paths live in
//! `$XDG_CONFIG_HOME/luna/font.conf`; the platform watches the file and reloads
//! the text engine without restarting applications.
//!
//! Czcionka interfejsu: wybór i instalacja. Renderer jest oparty na plikach
//! (`fontdue`), więc wybór to ścieżka do odmiany regularnej i opcjonalnie
//! pogrubionej. Ścieżki trzyma `$XDG_CONFIG_HOME/luna/font.conf`; platforma
//! pilnuje pliku i przeładowuje silnik tekstu bez restartu aplikacji.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use crate::config::{clean_value, config_file, parse_pairs, save_atomic};

/// Nazwa pliku konfiguracji czcionki.
const CONFIG_NAME: &str = "font.conf";

/// Wybrana czcionka interfejsu (ścieżki do plików fontów).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct FontSettings {
    /// Odmiana regularna (interfejs, tekst).
    pub regular: Option<PathBuf>,
    /// Odmiana pogrubiona; brak = `font_for(BOLD)` użyje regularnej.
    pub bold: Option<PathBuf>,
    /// Font o stałej szerokości (terminal, edytor kodu).
    pub mono: Option<PathBuf>,
    /// Pogrubiony font o stałej szerokości.
    pub mono_bold: Option<PathBuf>,
    /// Czytelna nazwa rodziny do Ustawień.
    pub name: Option<String>,
}

/// Rodzina fontów znaleziona w systemie (do listy w Ustawieniach).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FontFamily {
    pub name: String,
    pub regular: PathBuf,
    pub bold: Option<PathBuf>,
}

impl FontSettings {
    /// Ścieżka `~/.config/luna/font.conf`.
    pub fn config_path() -> Option<PathBuf> {
        config_file(CONFIG_NAME)
    }

    /// Wczytuje konfigurację; ścieżki muszą istnieć.
    pub fn load() -> Self {
        let mut settings = Self::config_path()
            .and_then(|path| std::fs::read_to_string(path).ok())
            .map(|text| Self::parse(&text))
            .unwrap_or_default();
        // Starszy plik mógł mieć tylko `regular` — dociągamy pogrubienie z tej
        // samej rodziny po nazwie pliku (bez uruchamiania fontconfig).
        //
        // An older file may only have `regular`; infer bold from the file name
        // in the same family (without invoking fontconfig).
        if settings.regular.is_some() && settings.bold.is_none() {
            settings.bold = settings.regular.as_deref().and_then(bold_sibling_by_name);
        }
        if settings.mono.is_some() && settings.mono_bold.is_none() {
            settings.mono_bold = settings.mono.as_deref().and_then(bold_sibling_by_name);
        }
        settings
    }

    /// Konfiguracja efektywna: jawny wybór użytkownika ma pierwszeństwo przed
    /// fontem dostarczonym przez aktywny pakiet motywu.
    pub fn effective() -> Self {
        let mut settings = Self::load();
        let Some(style) = crate::appearance::ThemeSettings::load()
            .style()
            .map(str::to_owned)
        else {
            return settings;
        };
        let Some(assets) = crate::theme_file::load_assets(&style) else {
            return settings;
        };
        if settings.regular.is_none() {
            settings.regular = assets.font_regular;
            if settings.bold.is_none() {
                settings.bold = settings.regular.as_deref().and_then(bold_sibling_by_name);
            }
            if settings.name.is_none() {
                settings.name = settings.regular.as_deref().map(face_name);
            }
        }
        if settings.mono.is_none() {
            settings.mono = assets.font_mono;
            if settings.mono_bold.is_none() {
                settings.mono_bold = settings.mono.as_deref().and_then(bold_sibling_by_name);
            }
        }
        settings
    }

    /// Parsuje format `klucz = wartość`.
    pub fn parse(text: &str) -> Self {
        let mut settings = Self::default();
        for (key, value) in parse_pairs(text) {
            if key == "name" {
                settings.name = clean_value(&value);
                continue;
            }
            let Some(value) = clean_value(&value) else {
                continue;
            };
            let path = PathBuf::from(value);
            if !path.is_file() {
                continue;
            }
            match key.as_str() {
                "regular" => settings.regular = Some(path),
                "bold" => settings.bold = Some(path),
                "mono" => settings.mono = Some(path),
                "mono_bold" => settings.mono_bold = Some(path),
                _ => {}
            }
        }
        settings
    }

    /// Serializuje konfigurację do pliku.
    pub fn render(&self) -> String {
        let mut out = String::from(
            "# Luna — czcionka interfejsu / interface font\n\
             # Puste = czcionka systemowa. Ścieżki do plików .ttf/.otf.\n\
             # Empty = system font. Paths to .ttf/.otf files.\n",
        );
        if let Some(name) = &self.name {
            out.push_str(&format!("name = {name}\n"));
        }
        if let Some(path) = &self.regular {
            out.push_str(&format!("regular = {}\n", path.display()));
        }
        if let Some(path) = &self.bold {
            out.push_str(&format!("bold = {}\n", path.display()));
        }
        if let Some(path) = &self.mono {
            out.push_str(&format!("mono = {}\n", path.display()));
        }
        if let Some(path) = &self.mono_bold {
            out.push_str(&format!("mono_bold = {}\n", path.display()));
        }
        out
    }

    /// Zapisuje konfigurację atomowo.
    pub fn save(&self) -> Result<(), String> {
        let path = Self::config_path().ok_or_else(|| "brak katalogu konfiguracji".to_owned())?;
        save_atomic(&path, &self.render()).map_err(|err| err.to_string())
    }

    /// Czytelna nazwa wybranej czcionki (albo `None` = systemowa).
    pub fn display_name(&self) -> Option<String> {
        self.name
            .clone()
            .or_else(|| self.regular.as_deref().map(face_name))
    }
}

/// Czy plik wygląda na font, który potrafi wczytać `fontdue`.
pub fn is_font_file(path: &Path) -> bool {
    let Some(ext) = path.extension().and_then(|ext| ext.to_str()) else {
        return false;
    };
    matches!(
        ext.to_ascii_lowercase().as_str(),
        "ttf" | "otf" | "ttc" | "otc"
    )
}

/// Katalogi z fontami (użytkownika najpierw).
pub fn font_dirs() -> Vec<PathBuf> {
    let mut dirs = Vec::new();
    if let Some(data) = std::env::var_os("XDG_DATA_HOME")
        .filter(|value| !value.is_empty())
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|home| PathBuf::from(home).join(".local/share")))
    {
        dirs.push(data.join("fonts"));
    }
    dirs.push(PathBuf::from("/usr/local/share/fonts"));
    dirs.push(PathBuf::from("/usr/share/fonts"));
    dirs
}

fn user_font_dir() -> Result<PathBuf, String> {
    let data = std::env::var_os("XDG_DATA_HOME")
        .filter(|value| !value.is_empty())
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|home| PathBuf::from(home).join(".local/share")))
        .ok_or_else(|| "brak katalogu domowego".to_owned())?;
    Ok(data.join("fonts"))
}

/// Katalog startowy przeglądarki plików z fontami (najczęściej Pobrane).
pub fn default_browse_dir() -> PathBuf {
    if let Some(home) = std::env::var_os("HOME") {
        let home = PathBuf::from(home);
        let downloads = home.join("Downloads");
        if downloads.is_dir() {
            return downloads;
        }
        return home;
    }
    PathBuf::from("/")
}

/// Zawartość katalogu do przeglądarki: katalog nadrzędny, katalogi, fonty.
pub fn scan_dir(dir: &Path) -> Vec<PathBuf> {
    let parent = dir.parent().map(Path::to_path_buf);
    let mut dirs = Vec::new();
    let mut files = Vec::new();
    if let Ok(entries) = std::fs::read_dir(dir) {
        for entry in entries.flatten() {
            let path = entry.path();
            let Some(name) = path.file_name().and_then(|name| name.to_str()) else {
                continue;
            };
            if name.starts_with('.') {
                continue;
            }
            if path.is_dir() {
                dirs.push(path);
            } else if is_font_file(&path) {
                files.push(path);
            }
        }
    }
    dirs.sort_by_key(|path| {
        path.file_name()
            .map(|name| name.to_string_lossy().to_lowercase())
    });
    files.sort_by_key(|path| {
        path.file_name()
            .map(|name| name.to_string_lossy().to_lowercase())
    });
    let mut out = Vec::new();
    if let Some(parent) = parent {
        out.push(parent);
    }
    out.extend(dirs);
    out.extend(files);
    out
}

/// Rodziny fontów widoczne w systemie (fontconfig, z fallbackiem na skanowanie).
pub fn families() -> Vec<FontFamily> {
    let mut out = from_fc_list();
    if out.is_empty() {
        out = scan_families();
    }
    out.sort_by_key(|family| family.name.to_lowercase());
    out.dedup_by(|a, b| a.name.eq_ignore_ascii_case(&b.name));
    out
}

fn from_fc_list() -> Vec<FontFamily> {
    let output = match Command::new("fc-list")
        .args(["--format", "%{family[0]}\t%{style[0]}\t%{file}\n"])
        .env("LC_ALL", "C")
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
    {
        Ok(output) if output.status.success() => output,
        _ => return Vec::new(),
    };
    let text = String::from_utf8_lossy(&output.stdout);
    let mut map: BTreeMap<String, FontFamily> = BTreeMap::new();
    for line in text.lines() {
        let mut parts = line.split('\t');
        let (Some(family), Some(style), Some(file)) = (parts.next(), parts.next(), parts.next())
        else {
            continue;
        };
        let family = family.trim();
        if family.is_empty() {
            continue;
        }
        let path = PathBuf::from(file.trim());
        if !path.is_file() || !is_font_file(&path) {
            continue;
        }
        let style = style.trim().to_ascii_lowercase();
        let entry = map
            .entry(family.to_lowercase())
            .or_insert_with(|| FontFamily {
                name: family.to_owned(),
                regular: path.clone(),
                bold: None,
            });
        if style.contains("bold") && !style.contains("italic") && !style.contains("oblique") {
            entry.bold.get_or_insert(path);
        } else if style.is_empty() || style == "regular" || style == "book" {
            // Prefer a plain face as the family's base.
            entry.regular = path;
        }
    }
    map.into_values().collect()
}

fn scan_families() -> Vec<FontFamily> {
    let mut map: BTreeMap<String, FontFamily> = BTreeMap::new();
    for dir in font_dirs() {
        collect_fonts(&dir, 0, &mut map);
    }
    map.into_values().collect()
}

fn collect_fonts(dir: &Path, depth: usize, map: &mut BTreeMap<String, FontFamily>) {
    if depth > 4 {
        return;
    }
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            collect_fonts(&path, depth + 1, map);
            continue;
        }
        if !is_font_file(&path) {
            continue;
        }
        let Some(stem) = path.file_stem().and_then(|stem| stem.to_str()) else {
            continue;
        };
        let name = face_name(&path);
        let key = stem.to_lowercase();
        let entry = map.entry(key).or_insert_with(|| FontFamily {
            name: name.clone(),
            regular: path.clone(),
            bold: None,
        });
        if stem.to_ascii_lowercase().contains("bold") {
            entry.bold.get_or_insert(path);
        } else if !stem.to_ascii_lowercase().contains("italic") {
            entry.regular = path;
        }
    }
}

fn face_name(path: &Path) -> String {
    path.file_stem()
        .and_then(|stem| stem.to_str())
        .map(|stem| stem.replace(['-', '_'], " "))
        .filter(|name| !name.trim().is_empty())
        .unwrap_or_else(|| "Font".to_owned())
}

/// Szuka pogrubionej odmiany po nazwie pliku (bez uruchamiania `fc-list`).
fn bold_sibling_by_name(path: &Path) -> Option<PathBuf> {
    let dir = path.parent()?;
    let stem = path.file_stem()?.to_str()?;
    let mut candidates = Vec::new();
    for from in ["Regular", "regular", "Book", "book"] {
        if let Some(prefix) = stem.strip_suffix(from) {
            candidates.push(format!("{prefix}Bold"));
            candidates.push(format!("{prefix}bold"));
        }
    }
    candidates.push(format!("{stem}-Bold"));
    candidates.push(format!("{stem}Bold"));
    for candidate in candidates {
        for ext in ["ttf", "otf", "ttc", "otc"] {
            let candidate = dir.join(format!("{candidate}.{ext}"));
            if candidate.is_file() {
                return Some(candidate);
            }
        }
    }
    None
}

fn same_file(a: &Path, b: &Path) -> bool {
    a == b
        || a.canonicalize()
            .ok()
            .zip(b.canonicalize().ok())
            .is_some_and(|(a, b)| a == b)
}

/// Kopiuje font do `~/.local/share/fonts` (jeśli trzeba) i odświeża cache.
///
/// Zwraca ścieżkę do pliku, który można wpisać do konfiguracji.
///
/// Copies a font to `~/.local/share/fonts` when needed and refreshes the
/// fontconfig cache. Returns the path to use in the configuration.
pub fn install_file(path: &Path) -> Result<PathBuf, String> {
    if !path.is_file() {
        return Err("brak pliku fontu".to_owned());
    }
    if !is_font_file(path) {
        return Err("to nie jest plik .ttf/.otf".to_owned());
    }
    if font_dirs().iter().any(|dir| path.starts_with(dir)) {
        return Ok(path.to_path_buf());
    }
    let dir = user_font_dir()?;
    std::fs::create_dir_all(&dir).map_err(|err| format!("katalog fontów: {err}"))?;
    let name = path
        .file_name()
        .ok_or_else(|| "nieprawidłowa nazwa pliku".to_owned())?;
    let dest = dir.join(name);
    if !same_file(path, &dest) {
        std::fs::copy(path, &dest).map_err(|err| format!("kopiowanie fontu: {err}"))?;
    }
    refresh_cache(&dir);
    Ok(dest)
}

fn refresh_cache(dir: &Path) {
    // Skanujemy tylko katalog użytkownika — pełny `fc-cache -f` potrafi trwać
    // kilka sekund na dużym zestawie fontów systemowych.
    //
    // Scan only the user directory: a full `fc-cache -f` can take seconds on a
    // large system font collection.
    let _ = Command::new("fc-cache")
        .arg("-f")
        .arg(dir)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status();
}

/// Ustawia czcionkę interfejsu (instalując plik, jeśli leży poza katalogami fontów).
///
/// Zwraca czytelną nazwę rodziny do wyświetlenia w Ustawieniach.
///
/// Sets the interface font (installing the file when it lives outside the font
/// directories). Returns a human-readable family name for Settings.
pub fn set_regular(path: &Path) -> Result<String, String> {
    let installed = install_file(path)?;
    let found = families()
        .into_iter()
        .find(|family| same_file(&family.regular, &installed));
    let name = found
        .as_ref()
        .map(|family| family.name.clone())
        .unwrap_or_else(|| face_name(&installed));
    let mut settings = FontSettings::load();
    settings.regular = Some(installed.clone());
    settings.bold = found
        .and_then(|family| family.bold)
        .or_else(|| bold_sibling_by_name(&installed));
    settings.name = Some(name.clone());
    settings.save()?;
    Ok(name)
}

/// Instaluje font z dowolnego miejsca na dysku i od razu go ustawia.
pub fn install_and_apply(path: &Path) -> Result<String, String> {
    let installed = install_file(path)?;
    set_regular(&installed)
}

/// Przywraca czcionkę systemową (czyści `regular`/`bold`, zostawia `mono`).
pub fn clear_regular() -> Result<(), String> {
    let mut settings = FontSettings::load();
    settings.regular = None;
    settings.bold = None;
    settings.name = None;
    settings.save()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_file(name: &str, contents: &str) -> PathBuf {
        let dir =
            std::env::temp_dir().join(format!("luna-fonts-test-{}-{}", std::process::id(), name));
        let _ = std::fs::create_dir_all(&dir);
        let path = dir.join(name);
        std::fs::write(&path, contents).unwrap();
        path
    }

    #[test]
    fn parses_configured_paths_and_name() {
        let regular = temp_file("regular.ttf", "x");
        let bold = temp_file("bold.ttf", "x");
        let text = format!(
            "name = Example Sans\nregular = {}\nbold = {}\n",
            regular.display(),
            bold.display()
        );
        let settings = FontSettings::parse(&text);
        assert_eq!(settings.regular.as_deref(), Some(regular.as_path()));
        assert_eq!(settings.bold.as_deref(), Some(bold.as_path()));
        assert_eq!(settings.name.as_deref(), Some("Example Sans"));
        let _ = std::fs::remove_dir_all(regular.parent().unwrap());
    }

    #[test]
    fn ignores_missing_files_and_unknown_keys() {
        let settings = FontSettings::parse("regular = /no/such/font.ttf\nbogus = 1\n");
        assert!(settings.regular.is_none());
    }

    #[test]
    fn identifies_font_extensions() {
        assert!(is_font_file(Path::new("/tmp/a.ttf")));
        assert!(is_font_file(Path::new("/tmp/a.OTF")));
        assert!(is_font_file(Path::new("/tmp/a.ttc")));
        assert!(!is_font_file(Path::new("/tmp/a.png")));
        assert!(!is_font_file(Path::new("/tmp/a")));
    }

    #[test]
    fn lists_system_families_when_fontconfig_is_present() {
        let has_fc_list = Command::new("fc-list")
            .arg("--version")
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .map(|status| status.success())
            .unwrap_or(false);
        if !has_fc_list {
            return;
        }
        let families = families();
        assert!(!families.is_empty(), "fc-list powinien zwrócić rodziny");
        assert!(families.iter().all(|family| family.regular.is_file()));
    }

    #[test]
    fn finds_bold_sibling_by_name() {
        let regular = temp_file("ExampleSans-Regular.ttf", "x");
        let bold = regular.with_file_name("ExampleSans-Bold.ttf");
        std::fs::write(&bold, "x").unwrap();
        let found = bold_sibling_by_name(&regular);
        assert_eq!(found.as_deref(), Some(bold.as_path()));
        let _ = std::fs::remove_dir_all(regular.parent().unwrap());
    }
}
