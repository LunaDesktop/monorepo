//! Launcher pseudo-apps for plugins that declare `pseudo_app: true`.
//!
//! A pseudo-app is a managed `.desktop` entry (`luna-plugin-<id>.desktop`) in
//! `$XDG_DATA_HOME/applications` whose `Exec` opens the plugin's full window
//! (`luna-plugin-view --plugin <id>`). The launcher and taskbar treat it like
//! any other application, so clicking e.g. Weather shows its detail panel.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use crate::manifest::Manifest;
use crate::prefs::PluginPrefs;
use crate::PluginError;

/// Prefix of `.desktop` files owned by the plugin system.
pub const DESKTOP_PREFIX: &str = "luna-plugin-";
/// Marker key identifying managed files (used when removing stale entries).
pub const MARKER_KEY: &str = "X-Luna-Plugin";

/// Default applications directory: `$XDG_DATA_HOME/applications`.
pub fn default_apps_dir() -> PathBuf {
    let base = std::env::var_os("XDG_DATA_HOME")
        .filter(|value| !value.is_empty())
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|home| PathBuf::from(home).join(".local/share")))
        .unwrap_or_else(|| PathBuf::from(".local/share"));
    base.join("applications")
}

/// Wayland `app_id` shared by the plugin window and its `.desktop` entry.
pub fn pseudo_app_id(plugin_id: &str) -> String {
    format!("{DESKTOP_PREFIX}{plugin_id}")
}

/// Managed `.desktop` file name for plugin `plugin_id`.
pub fn desktop_file_name(plugin_id: &str) -> String {
    format!("{DESKTOP_PREFIX}{plugin_id}.desktop")
}

/// Sanitizes a value for one-line desktop-entry fields.
fn desktop_value(value: &str) -> String {
    value
        .chars()
        .map(|ch| if ch.is_control() { ' ' } else { ch })
        .collect::<String>()
        .trim()
        .to_owned()
}

fn valid_lang_key(key: &str) -> bool {
    !key.is_empty()
        && key
            .chars()
            .all(|ch| ch.is_ascii_alphanumeric() || ch == '_' || ch == '-')
}

/// Renders the `.desktop` entry for a plugin that wants a launcher pseudo-app.
pub fn desktop_entry(manifest: &Manifest) -> String {
    let mut out = String::new();
    out.push_str("[Desktop Entry]\n");
    out.push_str("Type=Application\n");
    out.push_str(&format!("Name={}\n", desktop_value(&manifest.name)));
    for (lang, entry) in &manifest.i18n {
        if !valid_lang_key(lang) {
            continue;
        }
        if let Some(name) = entry.name.as_deref().filter(|name| !name.trim().is_empty()) {
            out.push_str(&format!("Name[{lang}]={}\n", desktop_value(name)));
        }
    }
    let comment = manifest.description.trim();
    if !comment.is_empty() {
        out.push_str(&format!("Comment={}\n", desktop_value(comment)));
        for (lang, entry) in &manifest.i18n {
            if !valid_lang_key(lang) {
                continue;
            }
            if let Some(description) = entry
                .description
                .as_deref()
                .filter(|text| !text.trim().is_empty())
            {
                out.push_str(&format!("Comment[{lang}]={}\n", desktop_value(description)));
            }
        }
    }
    let icon = manifest
        .app_icon
        .as_deref()
        .map(str::trim)
        .filter(|icon| !icon.is_empty())
        .unwrap_or(manifest.id.as_str());
    out.push_str(&format!("Icon={}\n", desktop_value(icon)));
    out.push_str(&format!("Exec=luna-plugin-view --plugin {}\n", manifest.id));
    out.push_str("TryExec=luna-plugin-view\n");
    out.push_str("Terminal=false\n");
    out.push_str("Categories=Utility;\n");
    out.push_str(&format!("StartupWMClass={}\n", pseudo_app_id(&manifest.id)));
    out.push_str(&format!("{MARKER_KEY}={}\n", manifest.id));
    out
}

/// Whether plugin `manifest` should currently have a launcher pseudo-app.
pub fn pseudo_app_enabled(manifest: &Manifest, prefs: &PluginPrefs) -> bool {
    let pref = prefs.preference(&manifest.id);
    pref.enabled && pref.pseudo_app.unwrap_or(manifest.pseudo_app)
}

/// Synchronizes managed `.desktop` files in `apps_dir` with the installed
/// plugins and their preferences. Returns the number of changed files.
pub fn sync_pseudo_apps_in(
    manifests: &[&Manifest],
    prefs: &PluginPrefs,
    apps_dir: &Path,
) -> Result<usize, PluginError> {
    std::fs::create_dir_all(apps_dir)
        .map_err(|err| PluginError(format!("{}: {err}", apps_dir.display())))?;
    let mut wanted: BTreeMap<String, String> = BTreeMap::new();
    for manifest in manifests {
        if !pseudo_app_enabled(manifest, prefs) {
            continue;
        }
        wanted.insert(desktop_file_name(&manifest.id), desktop_entry(manifest));
    }
    let mut changed = 0usize;
    for (name, content) in &wanted {
        let path = apps_dir.join(name);
        let current = std::fs::read_to_string(&path).ok();
        if current.as_deref() != Some(content.as_str()) {
            std::fs::write(&path, content)
                .map_err(|err| PluginError(format!("{}: {err}", path.display())))?;
            changed += 1;
        }
    }
    if let Ok(entries) = std::fs::read_dir(apps_dir) {
        for entry in entries.flatten() {
            let path = entry.path();
            let Some(name) = path.file_name().and_then(|name| name.to_str()) else {
                continue;
            };
            if !name.starts_with(DESKTOP_PREFIX) || !name.ends_with(".desktop") {
                continue;
            }
            if wanted.contains_key(name) {
                continue;
            }
            let managed = std::fs::read_to_string(&path)
                .map(|text| text.contains(&format!("{MARKER_KEY}=")))
                .unwrap_or(false);
            if managed && std::fs::remove_file(&path).is_ok() {
                changed += 1;
            }
        }
    }
    Ok(changed)
}

/// Synchronizes managed `.desktop` files in the default applications directory.
pub fn sync_pseudo_apps(
    manifests: &[&Manifest],
    prefs: &PluginPrefs,
) -> Result<usize, PluginError> {
    sync_pseudo_apps_in(manifests, prefs, &default_apps_dir())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::manifest::PLUGIN_API;
    use crate::prefs::PluginPrefs;

    fn manifest(json: &str) -> Manifest {
        Manifest::from_json(json).unwrap()
    }

    fn temp_dir(label: &str) -> PathBuf {
        let path = std::env::temp_dir().join(format!(
            "libluna-plugins-pseudo-{label}-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0)
        ));
        std::fs::create_dir_all(&path).unwrap();
        path
    }

    #[test]
    fn desktop_entry_contains_localized_names_and_exec() {
        let m = manifest(&format!(
            r##"{{"id":"weather","name":"Weather","version":"1.0.0","placements":["desktop"],"api":{PLUGIN_API},"pseudo_app":true,"app_icon":"weather","description":"Forecast","i18n":{{"pl":{{"name":"Pogoda","description":"Prognoza"}}}}}}"##
        ));
        let entry = desktop_entry(&m);
        assert!(entry.contains("Name=Weather\n"));
        assert!(entry.contains("Name[pl]=Pogoda\n"));
        assert!(entry.contains("Comment=Forecast\n"));
        assert!(entry.contains("Comment[pl]=Prognoza\n"));
        assert!(entry.contains("Exec=luna-plugin-view --plugin weather\n"));
        assert!(entry.contains("Icon=weather\n"));
        assert!(entry.contains("StartupWMClass=luna-plugin-weather\n"));
        assert!(entry.contains("X-Luna-Plugin=weather\n"));
    }

    #[test]
    fn sync_writes_and_removes_managed_entries() {
        let apps = temp_dir("sync");
        let prefs = PluginPrefs::default();
        let weather = manifest(&format!(
            r##"{{"id":"weather","name":"Weather","version":"1.0.0","placements":["desktop"],"api":{PLUGIN_API},"pseudo_app":true}}"##
        ));
        let plain = manifest(&format!(
            r##"{{"id":"plain","name":"Plain","version":"1.0.0","placements":["desktop"],"api":{PLUGIN_API}}}"##
        ));
        // Unrelated user file must never be touched.
        std::fs::write(
            apps.join("firefox.desktop"),
            "[Desktop Entry]\nName=Firefox\n",
        )
        .unwrap();
        let manifests = [&weather, &plain];
        let changed = sync_pseudo_apps_in(&manifests, &prefs, &apps).unwrap();
        assert_eq!(changed, 1);
        assert!(apps.join("luna-plugin-weather.desktop").is_file());
        assert!(!apps.join("luna-plugin-plain.desktop").exists());

        // Disabled plugin removes the entry.
        let mut off = PluginPrefs::default();
        off.set_enabled("weather", false);
        let changed = sync_pseudo_apps_in(&manifests, &off, &apps).unwrap();
        assert_eq!(changed, 1);
        assert!(!apps.join("luna-plugin-weather.desktop").exists());
        assert!(apps.join("firefox.desktop").is_file());

        // User override enables a plugin that did not declare the option.
        let mut on = PluginPrefs::default();
        on.set_pseudo_app("plain", true);
        sync_pseudo_apps_in(&manifests, &on, &apps).unwrap();
        assert!(apps.join("luna-plugin-plain.desktop").is_file());
        let _ = std::fs::remove_dir_all(apps);
    }
}
