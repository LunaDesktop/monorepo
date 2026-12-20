//! Cursor theme settings (`~/.config/luna/cursor.conf`).
//!
//! The user can pick an installed XCursor theme and size; a theme package may
//! ship its own `assets.cursor_theme` directory (used unless overridden).

use std::io;
use std::path::{Path, PathBuf};

use crate::config::{config_file, parse_pairs, save_atomic};

/// Standard cursor sizes offered in Settings (logical pixels).
pub const CURSOR_SIZES: [u32; 6] = [16, 20, 24, 32, 40, 48];

const DEFAULT_CURSOR_SIZE: u32 = 24;

/// An installed XCursor theme.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CursorThemeInfo {
    /// Directory name (also the value of `XCURSOR_THEME`).
    pub name: String,
    /// Theme directory containing `cursors/`.
    pub path: PathBuf,
    /// Human-readable name from `index.theme`, if present.
    pub title: Option<String>,
}

/// Cursor directory bundled by the active theme package, if any.
fn theme_cursor_dir() -> Option<PathBuf> {
    crate::appearance::ThemeSettings::load()
        .style()
        .and_then(crate::theme_file::load_assets)
        .and_then(|assets| assets.cursor_theme)
}

/// Directories whose direct children may be cursor themes (order = priority).
pub fn cursor_search_dirs() -> Vec<PathBuf> {
    let mut dirs = Vec::new();
    if let Some(asset) = theme_cursor_dir() {
        if let Some(parent) = asset.parent() {
            dirs.push(parent.to_path_buf());
        }
    }
    if let Some(data) = std::env::var_os("XDG_DATA_HOME").filter(|v| !v.is_empty()) {
        dirs.push(PathBuf::from(data).join("icons"));
    } else if let Some(home) = std::env::var_os("HOME").filter(|v| !v.is_empty()) {
        dirs.push(PathBuf::from(home).join(".local/share/icons"));
    }
    if let Some(home) = std::env::var_os("HOME").filter(|v| !v.is_empty()) {
        dirs.push(PathBuf::from(&home).join(".icons"));
        dirs.push(PathBuf::from(home).join(".cursors"));
    }
    let data_dirs = std::env::var_os("XDG_DATA_DIRS")
        .filter(|v| !v.is_empty())
        .map(|value| std::env::split_paths(&value).collect())
        .unwrap_or_else(|| {
            vec![
                PathBuf::from("/usr/local/share"),
                PathBuf::from("/usr/share"),
            ]
        });
    for dir in data_dirs {
        dirs.push(dir.join("icons"));
    }
    dirs.push(PathBuf::from("/usr/share/pixmaps"));
    dirs.push(PathBuf::from("/usr/share/cursors/xorg-x11"));
    dirs.sort();
    dirs.dedup();
    dirs
}

/// Lists installed XCursor themes (directories containing `cursors/`).
pub fn cursor_themes() -> Vec<CursorThemeInfo> {
    let mut found: Vec<CursorThemeInfo> = Vec::new();
    let mut add = |path: PathBuf| {
        let Some(name) = path.file_name().and_then(|name| name.to_str()) else {
            return;
        };
        if name.starts_with('.') || !path.join("cursors").is_dir() {
            return;
        }
        if found.iter().any(|theme| theme.name == name) {
            return;
        }
        let title = std::fs::read_to_string(path.join("index.theme"))
            .ok()
            .and_then(|text| index_name(&text));
        found.push(CursorThemeInfo {
            name: name.to_owned(),
            path,
            title,
        });
    };
    if let Some(asset) = theme_cursor_dir() {
        add(asset);
    }
    for root in cursor_search_dirs() {
        let Ok(entries) = std::fs::read_dir(&root) else {
            continue;
        };
        let mut paths: Vec<PathBuf> = entries.flatten().map(|entry| entry.path()).collect();
        paths.sort();
        for path in paths {
            if path.is_dir() {
                add(path);
            }
        }
    }
    found.sort_by_cached_key(|theme| theme.name.to_lowercase());
    found
}

/// Finds a cursor theme by directory name.
pub fn find_cursor_theme(name: &str) -> Option<CursorThemeInfo> {
    if let Some(asset) = theme_cursor_dir() {
        if asset.file_name().and_then(|name| name.to_str()) == Some(name)
            && asset.join("cursors").is_dir()
        {
            return Some(CursorThemeInfo {
                name: name.to_owned(),
                title: std::fs::read_to_string(asset.join("index.theme"))
                    .ok()
                    .and_then(|text| index_name(&text)),
                path: asset,
            });
        }
    }
    cursor_themes().into_iter().find(|theme| theme.name == name)
}

fn index_name(text: &str) -> Option<String> {
    let mut in_theme = false;
    for line in text.lines() {
        let line = line.trim();
        if line.starts_with('[') && line.ends_with(']') {
            in_theme = line.eq_ignore_ascii_case("[Icon Theme]");
            continue;
        }
        if !in_theme {
            continue;
        }
        if let Some((key, value)) = line.split_once('=') {
            if key.trim().eq_ignore_ascii_case("Name") {
                let value = value.trim();
                if !value.is_empty() {
                    return Some(value.to_owned());
                }
            }
        }
    }
    None
}

/// Persistent cursor settings.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct CursorSettings {
    /// Theme directory name; `None` = theme package / system default.
    pub theme: Option<String>,
    /// Size in logical pixels; `None` = default (24 or theme declaration).
    pub size: Option<u32>,
}

/// Resolved cursor theme (what the compositor should load).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CursorChoice {
    pub name: String,
    pub path: Option<PathBuf>,
    pub size: u32,
}

impl CursorSettings {
    pub fn config_path() -> Option<PathBuf> {
        config_file("cursor.conf")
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
            match key.as_str() {
                "theme" | "cursor_theme" => {
                    let value = value.trim();
                    out.theme = if value.is_empty() || value == "default" || value == "system" {
                        None
                    } else {
                        Some(value.to_owned())
                    };
                }
                "size" | "cursor_size" => {
                    if let Ok(size) = value.trim().parse::<u32>() {
                        if (8..=512).contains(&size) {
                            out.size = Some(size);
                        }
                    }
                }
                _ => {}
            }
        }
        out
    }

    pub fn render(&self) -> String {
        let mut out = String::from(
            "# Luna — kursor / cursor\n\
             # theme = nazwa motywu XCursor (puste = motyw z motywu/systemowy)\n\
             # size = rozmiar w pikselach logicznych (16–48)\n",
        );
        out.push_str(&format!(
            "theme = {}\n",
            self.theme.as_deref().unwrap_or("default")
        ));
        out.push_str(&format!(
            "size = {}\n",
            self.size.unwrap_or(DEFAULT_CURSOR_SIZE)
        ));
        out
    }

    pub fn save_local(&self, path: &Path) -> io::Result<()> {
        save_atomic(path, &self.render())
    }

    pub fn save(&self) -> io::Result<()> {
        match Self::config_path() {
            Some(path) => self.save_local(&path),
            None => Ok(()),
        }
    }

    /// Resolves user choice, theme package asset and system fallback.
    pub fn effective(&self, assets: Option<&crate::theme_file::ThemeAssets>) -> CursorChoice {
        let asset_dir = assets.and_then(|assets| assets.cursor_theme.clone());
        let asset_name = asset_dir
            .as_ref()
            .and_then(|path| path.file_name())
            .and_then(|name| name.to_str())
            .map(str::to_owned);
        let has_config = Self::config_path().is_some_and(|path| path.is_file());
        let name = self
            .theme
            .clone()
            .or(asset_name.clone())
            .or_else(|| {
                (!has_config)
                    .then(|| std::env::var("XCURSOR_THEME").ok())
                    .flatten()
                    .filter(|value| !value.is_empty())
            })
            .unwrap_or_else(|| "default".to_owned());
        let path = if Some(&name) == asset_name.as_ref() {
            asset_dir
        } else {
            None
        };
        let size = self
            .size
            .filter(|size| (8..=512).contains(size))
            .unwrap_or_else(|| {
                if has_config {
                    DEFAULT_CURSOR_SIZE
                } else {
                    std::env::var("XCURSOR_SIZE")
                        .ok()
                        .and_then(|value| value.parse::<u32>().ok())
                        .filter(|size| (8..=512).contains(size))
                        .unwrap_or(DEFAULT_CURSOR_SIZE)
                }
            });
        CursorChoice { name, path, size }
    }

    /// Effective choice using the active theme package resources.
    pub fn effective_current(&self) -> CursorChoice {
        let assets = crate::appearance::ThemeSettings::load()
            .style()
            .and_then(crate::theme_file::load_assets);
        self.effective(assets.as_ref())
    }
}

/// Publishes the chosen cursor to the environment of child processes and
/// GTK/Qt/KDE configuration.
pub fn apply_globally(choice: &CursorChoice) {
    std::env::set_var("XCURSOR_THEME", &choice.name);
    std::env::set_var("XCURSOR_SIZE", choice.size.to_string());
    let mut entries = Vec::new();
    if let Some(path) = &choice.path {
        if let Some(parent) = path.parent() {
            entries.push(parent.to_path_buf());
        }
    }
    if let Some(current) = std::env::var_os("XCURSOR_PATH") {
        entries.extend(std::env::split_paths(&current));
    }
    entries.extend(cursor_search_dirs());
    let mut seen = Vec::new();
    entries.retain(|entry| {
        if seen.contains(entry) {
            false
        } else {
            seen.push(entry.clone());
            true
        }
    });
    if let Ok(joined) = std::env::join_paths(entries) {
        std::env::set_var("XCURSOR_PATH", joined);
    }
    if let Some(config) = config_home() {
        for version in ["gtk-3.0", "gtk-4.0"] {
            let path = config.join(version).join("settings.ini");
            let _ = set_ini_value(&path, "Settings", "gtk-cursor-theme-name", &choice.name);
            let size = choice.size.to_string();
            let _ = set_ini_value(&path, "Settings", "gtk-cursor-theme-size", &size);
        }
        for (toolkit, file) in [("qt5ct", "qt5ct.conf"), ("qt6ct", "qt6ct.conf")] {
            let _ = set_ini_value(
                &config.join(toolkit).join(file),
                "Appearance",
                "cursor_theme",
                &choice.name,
            );
        }
    }
    // Propagate to GSettings/KDE in the background: `gsettings` talks over D-Bus and
    // `kwriteconfig*` may wait on the session bus, which used to block the main thread
    // on application startup or in the Settings window. The in-process environment and
    // GTK/Qt `.ini` files above are already updated synchronously.
    let name = choice.name.clone();
    let size = choice.size.to_string();
    let _ = std::thread::Builder::new()
        .name("luna-cursor-sync".to_owned())
        .spawn(move || propagate_toolkit_settings(&name, &size));
}

fn propagate_toolkit_settings(name: &str, size: &str) {
    let _ = std::process::Command::new("gsettings")
        .args(["set", "org.gnome.desktop.interface", "cursor-theme", name])
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status();
    let _ = std::process::Command::new("gsettings")
        .args(["set", "org.gnome.desktop.interface", "cursor-size", size])
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status();
    for tool in ["kwriteconfig6", "kwriteconfig5"] {
        if std::process::Command::new(tool)
            .args([
                "--file",
                "kdeglobals",
                "--group",
                "Mouse",
                "--key",
                "cursorTheme",
                name,
            ])
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .status()
            .is_ok_and(|status| status.success())
        {
            break;
        }
    }
}

fn config_home() -> Option<PathBuf> {
    std::env::var_os("XDG_CONFIG_HOME")
        .filter(|value| !value.is_empty())
        .map(PathBuf::from)
        .or_else(|| {
            std::env::var_os("HOME")
                .filter(|value| !value.is_empty())
                .map(|home| PathBuf::from(home).join(".config"))
        })
}

fn set_ini_value(path: &Path, group: &str, key: &str, value: &str) -> io::Result<()> {
    let existing = std::fs::read_to_string(path).unwrap_or_default();
    let mut lines: Vec<String> = existing.lines().map(str::to_owned).collect();
    let mut in_group = false;
    let mut found_group = false;
    let mut insert_at = lines.len();
    let mut replaced = false;
    for (index, line) in lines.iter().enumerate() {
        let trimmed = line.trim();
        if trimmed.starts_with('[') && trimmed.ends_with(']') {
            in_group = trimmed[1..trimmed.len() - 1].eq_ignore_ascii_case(group);
            if in_group {
                found_group = true;
                insert_at = index + 1;
            }
            continue;
        }
        if !in_group {
            continue;
        }
        insert_at = index + 1;
        if let Some((name, _)) = trimmed.split_once('=') {
            if name.trim().eq_ignore_ascii_case(key) {
                lines[index] = format!("{key}={value}");
                replaced = true;
                break;
            }
        }
    }
    if !replaced {
        if found_group {
            lines.insert(insert_at, format!("{key}={value}"));
        } else {
            lines.push(format!("[{group}]"));
            lines.push(format!("{key}={value}"));
        }
    }
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    std::fs::write(path, lines.join("\n") + "\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_and_renders_settings() {
        let settings = CursorSettings::parse("theme = Adwaita\nsize = 32\n");
        assert_eq!(settings.theme.as_deref(), Some("Adwaita"));
        assert_eq!(settings.size, Some(32));
        let parsed = CursorSettings::parse(&settings.render());
        assert_eq!(parsed, settings);
    }

    #[test]
    fn empty_or_default_theme_means_theme_package_or_system() {
        let settings = CursorSettings::parse("theme = default\nsize = 999\n");
        assert_eq!(settings.theme, None);
        assert_eq!(settings.size, None);
    }

    #[test]
    fn theme_package_cursor_is_used_unless_user_overrides() {
        let dir = std::env::temp_dir().join(format!(
            "luna-cursor-test-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0)
        ));
        let asset = dir.join("Aurora-Cursors");
        std::fs::create_dir_all(asset.join("cursors")).unwrap();
        let assets = crate::theme_file::ThemeAssets {
            cursor_theme: Some(asset.clone()),
            ..Default::default()
        };
        let auto = CursorSettings::default().effective(Some(&assets));
        assert_eq!(auto.name, "Aurora-Cursors");
        assert_eq!(auto.path.as_deref(), Some(asset.as_path()));
        assert_eq!(auto.size, 24);

        let manual = CursorSettings {
            theme: Some("Adwaita".to_owned()),
            size: Some(20),
        }
        .effective(Some(&assets));
        assert_eq!(manual.name, "Adwaita");
        assert_eq!(manual.path, None);
        assert_eq!(manual.size, 20);
        let _ = std::fs::remove_dir_all(dir);
    }
}
