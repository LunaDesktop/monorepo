//! Per-plugin user preferences: which placements are visible and how the
//! widget is styled. Stored in `~/.config/luna/plugins/prefs.json`.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::manifest::Placement;
use crate::PluginError;

pub const PREFS_FILE: &str = "prefs.json";

/// Visual overrides applied on top of the widget returned by Lua.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct WidgetStyle {
    /// `#rrggbb` override; empty means the plugin/theme colour is used.
    pub accent: String,
    /// Smaller padding and tighter row spacing.
    pub compact: bool,
    pub show_title: bool,
    pub show_subtitle: bool,
    pub show_body: bool,
    pub show_items: bool,
    pub show_progress: bool,
}

impl Default for WidgetStyle {
    fn default() -> Self {
        Self {
            accent: String::new(),
            compact: false,
            show_title: true,
            show_subtitle: true,
            show_body: true,
            show_items: true,
            show_progress: true,
        }
    }
}

impl WidgetStyle {
    /// Returns a valid `#rrggbb` accent override, if configured.
    pub fn accent_override(&self) -> Option<&str> {
        let value = self.accent.trim();
        (value.len() == 7
            && value.starts_with('#')
            && value[1..].chars().all(|ch| ch.is_ascii_hexdigit()))
        .then_some(value)
    }
}

/// User preference for one plugin.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct PluginPreference {
    /// Global switch for this plugin.
    pub enabled: bool,
    /// Enabled placements; `None` = every placement declared in the manifest,
    /// `Some([])` = none.
    pub placements: Option<Vec<Placement>>,
    pub style: WidgetStyle,
}

impl Default for PluginPreference {
    fn default() -> Self {
        Self {
            enabled: true,
            placements: None,
            style: WidgetStyle::default(),
        }
    }
}

impl PluginPreference {
    /// Is the plugin allowed in `placement` for a manifest with `available`?
    pub fn allows_placement(&self, placement: Placement, available: &[Placement]) -> bool {
        if !self.enabled || !available.contains(&placement) {
            return false;
        }
        match &self.placements {
            None => true,
            Some(list) => list.contains(&placement),
        }
    }

    /// Should the placement switch be shown as enabled (ignoring the manifest)?
    pub fn placement_enabled(&self, placement: Placement) -> bool {
        if !self.enabled {
            return false;
        }
        match &self.placements {
            None => true,
            Some(list) => list.contains(&placement),
        }
    }

    /// Toggles one placement, materialising the default list when needed.
    pub fn set_placement(&mut self, placement: Placement, available: &[Placement], on: bool) {
        let mut list = match self.placements.take() {
            Some(list) => list,
            None => available.to_vec(),
        };
        if on {
            if !list.contains(&placement) {
                list.push(placement);
            }
        } else {
            list.retain(|item| *item != placement);
        }
        // Keep a stable, manifest-like order.
        list.sort_by_key(|item| {
            Placement::ALL
                .iter()
                .position(|candidate| candidate == item)
                .unwrap_or(usize::MAX)
        });
        self.placements = Some(list);
    }

    fn set_style_flag(&mut self, option: &str, value: bool) -> bool {
        match option {
            "compact" => self.style.compact = value,
            "show_title" => self.style.show_title = value,
            "show_subtitle" => self.style.show_subtitle = value,
            "show_body" => self.style.show_body = value,
            "show_items" => self.style.show_items = value,
            "show_progress" => self.style.show_progress = value,
            _ => return false,
        }
        true
    }
}

/// All plugin preferences (`~/.config/luna/plugins/prefs.json`).
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct PluginPrefs {
    #[serde(default)]
    pub version: u32,
    #[serde(default)]
    pub plugins: BTreeMap<String, PluginPreference>,
}

impl PluginPrefs {
    pub fn path(config_dir: &Path) -> PathBuf {
        config_dir.join(PREFS_FILE)
    }

    /// Load preferences; a missing or invalid file falls back to defaults.
    pub fn load(config_dir: &Path) -> Self {
        let path = Self::path(config_dir);
        let Ok(text) = std::fs::read_to_string(&path) else {
            return Self::default();
        };
        let mut prefs: Self = serde_json::from_str(&text).unwrap_or_default();
        if prefs.version == 0 {
            prefs.version = 1;
        }
        prefs
    }

    pub fn save(&self, config_dir: &Path) -> Result<(), PluginError> {
        std::fs::create_dir_all(config_dir)
            .map_err(|err| PluginError(format!("{}: {err}", config_dir.display())))?;
        let text = serde_json::to_string_pretty(self)
            .map_err(|err| PluginError(format!("prefs.json: {err}")))?;
        let path = Self::path(config_dir);
        std::fs::write(&path, format!("{text}\n"))
            .map_err(|err| PluginError(format!("{}: {err}", path.display())))
    }

    pub fn preference(&self, id: &str) -> PluginPreference {
        self.plugins.get(id).cloned().unwrap_or_default()
    }

    pub fn preference_mut(&mut self, id: &str) -> &mut PluginPreference {
        self.version = 1;
        self.plugins.entry(id.to_owned()).or_default()
    }

    pub fn set_enabled(&mut self, id: &str, enabled: bool) {
        self.preference_mut(id).enabled = enabled;
    }

    pub fn set_placement(
        &mut self,
        id: &str,
        placement: Placement,
        available: &[Placement],
        on: bool,
    ) {
        self.preference_mut(id)
            .set_placement(placement, available, on);
    }

    pub fn set_style_flag(&mut self, id: &str, option: &str, value: bool) -> bool {
        self.preference_mut(id).set_style_flag(option, value)
    }

    pub fn set_accent(&mut self, id: &str, accent: &str) {
        self.preference_mut(id).style.accent = accent.trim().to_owned();
    }
}

/// Apply visibility/style overrides to a rendered widget view.
pub fn apply_style(view: &mut crate::runtime::WidgetView, style: &WidgetStyle) {
    if !style.show_title {
        view.title.clear();
    }
    if !style.show_subtitle {
        view.subtitle.clear();
    }
    if !style.show_body {
        view.body.clear();
    }
    if !style.show_items {
        view.items.clear();
    }
    if !style.show_progress {
        view.progress = None;
    }
    if let Some(accent) = style.accent_override() {
        view.accent = Some(accent.to_owned());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_show_all_manifest_placements() {
        let pref = PluginPreference::default();
        let available = [Placement::Desktop, Placement::PopupSettings];
        assert!(pref.allows_placement(Placement::Desktop, &available));
        assert!(pref.allows_placement(Placement::PopupSettings, &available));
        assert!(!pref.allows_placement(Placement::Panel, &available));
    }

    #[test]
    fn toggling_placements_starts_from_manifest_list() {
        let available = [
            Placement::Desktop,
            Placement::PopupCalendar,
            Placement::PopupSettings,
        ];
        let mut pref = PluginPreference::default();
        pref.set_placement(Placement::PopupSettings, &available, false);
        assert!(pref.allows_placement(Placement::Desktop, &available));
        assert!(!pref.allows_placement(Placement::PopupSettings, &available));
        pref.set_placement(Placement::Desktop, &available, false);
        pref.set_placement(Placement::PopupCalendar, &available, false);
        assert!(pref.placements == Some(Vec::new()));
        assert!(!pref.allows_placement(Placement::Desktop, &available));
        pref.set_placement(Placement::PopupSettings, &available, true);
        assert!(pref.placements == Some(vec![Placement::PopupSettings]));
    }

    #[test]
    fn saves_and_loads_prefs_json() {
        let dir = std::env::temp_dir().join(format!(
            "libluna-plugins-prefs-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0)
        ));
        let mut prefs = PluginPrefs::default();
        prefs.set_enabled("weather", false);
        prefs.set_accent("weather", "#4aa3ff");
        assert!(prefs.set_style_flag("weather", "compact", true));
        prefs.save(&dir).unwrap();
        let loaded = PluginPrefs::load(&dir);
        let pref = loaded.preference("weather");
        assert!(!pref.enabled);
        assert_eq!(pref.style.accent, "#4aa3ff");
        assert!(pref.style.compact);
        assert_eq!(pref.style.accent_override(), Some("#4aa3ff"));
        prefs.set_accent("weather", "#112233");
        assert_eq!(
            prefs.preference("weather").style.accent_override(),
            Some("#112233")
        );
        prefs.set_accent("weather", "bad");
        assert_eq!(prefs.preference("weather").style.accent_override(), None);
        let _ = std::fs::remove_dir_all(dir);
    }
}
