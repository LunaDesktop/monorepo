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

/// Partial style patch: user overrides in `prefs.json` (and legacy
/// `assets/style/*.json` snapshots).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct StylePatch {
    /// `Some(2)` marks a partial override written by the current settings UI.
    /// `None` means an old full snapshot created before libLuna owned styling.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub version: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub accent: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub compact: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub show_title: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub show_subtitle: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub show_body: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub show_items: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub show_progress: Option<bool>,
}

impl StylePatch {
    /// Applies only the fields present in the patch.
    pub fn apply(&self, style: &mut WidgetStyle) {
        if let Some(accent) = &self.accent {
            style.accent = accent.trim().to_owned();
        }
        if let Some(compact) = self.compact {
            style.compact = compact;
        }
        if let Some(show_title) = self.show_title {
            style.show_title = show_title;
        }
        if let Some(show_subtitle) = self.show_subtitle {
            style.show_subtitle = show_subtitle;
        }
        if let Some(show_body) = self.show_body {
            style.show_body = show_body;
        }
        if let Some(show_items) = self.show_items {
            style.show_items = show_items;
        }
        if let Some(show_progress) = self.show_progress {
            style.show_progress = show_progress;
        }
    }

    /// Applies a legacy full snapshot (`version: None`) but skips values equal
    /// to the plugin's old default style, so untouched fields keep following
    /// libLuna's placement defaults.
    pub fn apply_legacy(&self, style: &mut WidgetStyle, legacy_defaults: &WidgetStyle) {
        if let Some(accent) = &self.accent {
            if accent.trim() != legacy_defaults.accent.trim() {
                style.accent = accent.trim().to_owned();
            }
        }
        if let Some(value) = self.compact {
            if value != legacy_defaults.compact {
                style.compact = value;
            }
        }
        if let Some(value) = self.show_title {
            if value != legacy_defaults.show_title {
                style.show_title = value;
            }
        }
        if let Some(value) = self.show_subtitle {
            if value != legacy_defaults.show_subtitle {
                style.show_subtitle = value;
            }
        }
        if let Some(value) = self.show_body {
            if value != legacy_defaults.show_body {
                style.show_body = value;
            }
        }
        if let Some(value) = self.show_items {
            if value != legacy_defaults.show_items {
                style.show_items = value;
            }
        }
        if let Some(value) = self.show_progress {
            if value != legacy_defaults.show_progress {
                style.show_progress = value;
            }
        }
    }

    /// Applies the patch, treating the legacy format specially.
    pub fn apply_for(&self, style: &mut WidgetStyle, legacy_defaults: &WidgetStyle) {
        if self.version.is_some() {
            self.apply(style);
        } else {
            self.apply_legacy(style, legacy_defaults);
        }
    }

    /// Converts an old full snapshot into a partial override so future edits
    /// do not freeze placement-specific choices.
    pub fn normalize_legacy(&mut self, legacy_defaults: &WidgetStyle) {
        if self.version.is_some() {
            return;
        }
        if self
            .accent
            .as_deref()
            .is_some_and(|accent| accent.trim() == legacy_defaults.accent.trim())
        {
            self.accent = None;
        }
        if self.compact == Some(legacy_defaults.compact) {
            self.compact = None;
        }
        if self.show_title == Some(legacy_defaults.show_title) {
            self.show_title = None;
        }
        if self.show_subtitle == Some(legacy_defaults.show_subtitle) {
            self.show_subtitle = None;
        }
        if self.show_body == Some(legacy_defaults.show_body) {
            self.show_body = None;
        }
        if self.show_items == Some(legacy_defaults.show_items) {
            self.show_items = None;
        }
        if self.show_progress == Some(legacy_defaults.show_progress) {
            self.show_progress = None;
        }
        self.version = Some(2);
    }
}

impl WidgetStyle {
    /// Style chosen by libLuna for a placement: the desktop gets the full card,
    /// panel and popup placements get a compact card. Apps never draw plugin
    /// widgets themselves, so this is the single source of visual defaults.
    pub fn system_default(placement: Placement) -> Self {
        Self {
            compact: !matches!(placement, Placement::Desktop),
            ..Self::default()
        }
    }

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
    /// Partial user style override; `None` = follow libLuna's placement style.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub style: Option<StylePatch>,
    /// Whether a launcher pseudo-app should be created; `None` = manifest default.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pseudo_app: Option<bool>,
}

impl Default for PluginPreference {
    fn default() -> Self {
        Self {
            enabled: true,
            placements: None,
            style: None,
            pseudo_app: None,
        }
    }
}

impl PluginPreference {
    /// Effective style: libLuna's placement style with the user's partial
    /// overrides on top. `legacy_defaults` is the old plugin-supplied style,
    /// used only to migrate pre-2 prefs snapshots.
    pub fn style_for(
        &self,
        placement_default: &WidgetStyle,
        legacy_defaults: &WidgetStyle,
    ) -> WidgetStyle {
        let mut style = placement_default.clone();
        if let Some(patch) = &self.style {
            patch.apply_for(&mut style, legacy_defaults);
        }
        style
    }
    /// Default placement when the user has not chosen any: only the first
    /// placement declared in `plugin.json` (avoids duplicated widgets).
    pub fn primary_placement(available: &[Placement]) -> Option<Placement> {
        available.first().copied()
    }

    /// Is the plugin allowed in `placement` for a manifest with `available`?
    pub fn allows_placement(&self, placement: Placement, available: &[Placement]) -> bool {
        if !self.enabled || !available.contains(&placement) {
            return false;
        }
        match &self.placements {
            None => Self::primary_placement(available) == Some(placement),
            Some(list) => list.contains(&placement),
        }
    }

    /// Whether a launcher pseudo-app should exist for this plugin.
    pub fn pseudo_app_enabled(&self, manifest_default: bool) -> bool {
        self.enabled && self.pseudo_app.unwrap_or(manifest_default)
    }

    /// Overrides the manifest default for the launcher pseudo-app.
    pub fn set_pseudo_app(&mut self, on: bool) {
        self.pseudo_app = Some(on);
    }

    /// Should the placement switch be shown as enabled?
    pub fn placement_enabled(&self, placement: Placement, available: &[Placement]) -> bool {
        if !self.enabled {
            return false;
        }
        match &self.placements {
            None => Self::primary_placement(available) == Some(placement),
            Some(list) => list.contains(&placement),
        }
    }

    /// Toggles one placement, materialising the default list when needed.
    pub fn set_placement(&mut self, placement: Placement, available: &[Placement], on: bool) {
        let mut list = match self.placements.take() {
            Some(list) => list,
            None => Self::primary_placement(available).into_iter().collect(),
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

    fn set_style_flag(&mut self, option: &str, value: bool, legacy_defaults: &WidgetStyle) -> bool {
        let patch = self.style.get_or_insert_with(StylePatch::default);
        patch.normalize_legacy(legacy_defaults);
        match option {
            "compact" => patch.compact = Some(value),
            "show_title" => patch.show_title = Some(value),
            "show_subtitle" => patch.show_subtitle = Some(value),
            "show_body" => patch.show_body = Some(value),
            "show_items" => patch.show_items = Some(value),
            "show_progress" => patch.show_progress = Some(value),
            _ => return false,
        }
        true
    }
}

/// Normalized desktop widget position (fractions of the usable work area).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct WidgetPosition {
    pub x: f64,
    pub y: f64,
}

/// All plugin preferences (`~/.config/luna/plugins/prefs.json`).
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct PluginPrefs {
    #[serde(default)]
    pub version: u32,
    #[serde(default)]
    pub plugins: BTreeMap<String, PluginPreference>,
    /// Desktop widget positions, keyed by `<output>:<plugin-id>`.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub desktop_positions: BTreeMap<String, WidgetPosition>,
    /// Monitor that owns a desktop widget (`plugin-id` → output index).
    ///
    /// Missing entries belong to the primary monitor, so each desktop widget
    /// lives on exactly one monitor and can be moved between them.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub desktop_outputs: BTreeMap<String, usize>,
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

    /// Enables/disables the launcher pseudo-app for plugin `id`.
    pub fn set_pseudo_app(&mut self, id: &str, on: bool) {
        self.preference_mut(id).set_pseudo_app(on);
    }

    pub fn set_style_flag(
        &mut self,
        id: &str,
        option: &str,
        value: bool,
        legacy_defaults: &WidgetStyle,
    ) -> bool {
        self.preference_mut(id)
            .set_style_flag(option, value, legacy_defaults)
    }

    pub fn set_accent(&mut self, id: &str, accent: &str, legacy_defaults: &WidgetStyle) {
        let preference = self.preference_mut(id);
        let patch = preference.style.get_or_insert_with(StylePatch::default);
        patch.normalize_legacy(legacy_defaults);
        let accent = accent.trim();
        patch.accent = (!accent.is_empty()).then(|| accent.to_owned());
    }

    /// Saved desktop position for `plugin_id` on monitor `output` (0..1).
    pub fn desktop_position(&self, output: usize, plugin_id: &str) -> Option<(f64, f64)> {
        let key = format!("{output}:{plugin_id}");
        self.desktop_positions
            .get(&key)
            .map(|position| (position.x, position.y))
    }

    /// Saves a normalized desktop position (clamped to 0..1).
    pub fn set_desktop_position(&mut self, output: usize, plugin_id: &str, x: f64, y: f64) {
        self.version = 1;
        self.desktop_positions.insert(
            format!("{output}:{plugin_id}"),
            WidgetPosition {
                x: x.clamp(0.0, 1.0),
                y: y.clamp(0.0, 1.0),
            },
        );
    }

    /// Removes a saved desktop position (back to the default stack).
    pub fn clear_desktop_position(&mut self, output: usize, plugin_id: &str) {
        self.desktop_positions
            .remove(&format!("{output}:{plugin_id}"));
    }

    /// Monitor that displays the desktop widget for `plugin_id`.
    ///
    /// Plugins without a saved owner stay on `default_output` (the primary
    /// monitor), so multi-monitor sessions do not duplicate every widget.
    pub fn desktop_output(&self, plugin_id: &str, default_output: usize) -> usize {
        self.desktop_outputs
            .get(plugin_id)
            .copied()
            .unwrap_or(default_output)
    }

    /// Moves the desktop widget for `plugin_id` to monitor `output`.
    pub fn set_desktop_output(&mut self, plugin_id: &str, output: usize) {
        self.version = 1;
        self.desktop_outputs.insert(plugin_id.to_owned(), output);
    }

    /// Clears the saved monitor owner (falls back to the primary monitor).
    pub fn clear_desktop_output(&mut self, plugin_id: &str) {
        self.desktop_outputs.remove(plugin_id);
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

/// Apply the same user visibility overrides to the full detail view.
pub fn apply_detail_style(view: &mut crate::runtime::DetailView, style: &WidgetStyle) {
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
        // Only the metric tiles follow the widget's "show items" toggle; detail
        // sections (forecast, network interfaces, …) are the plugin's main content.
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
    fn detail_style_keeps_sections_when_widget_items_are_hidden() {
        use crate::runtime::{DetailRow, DetailSection, DetailView, WidgetItem};
        let mut view = DetailView {
            title: "Pogoda".into(),
            items: vec![WidgetItem {
                label: "Wiatr".into(),
                value: "10 km/h".into(),
                ..WidgetItem::default()
            }],
            sections: vec![DetailSection {
                title: "Prognoza".into(),
                rows: vec![DetailRow {
                    label: "Dzisiaj".into(),
                    value: "5°".into(),
                    ..DetailRow::default()
                }],
                ..DetailSection::default()
            }],
            ..DetailView::default()
        };
        let mut style = WidgetStyle::default();
        style.show_items = false;
        apply_detail_style(&mut view, &style);
        assert!(view.items.is_empty());
        assert_eq!(view.sections.len(), 1);
        assert_eq!(view.sections[0].rows.len(), 1);
    }

    #[test]
    fn defaults_show_only_the_primary_manifest_placement() {
        let pref = PluginPreference::default();
        let available = [Placement::Desktop, Placement::PopupSettings];
        assert!(pref.allows_placement(Placement::Desktop, &available));
        assert!(!pref.allows_placement(Placement::PopupSettings, &available));
        assert!(!pref.allows_placement(Placement::Panel, &available));
        assert!(pref.placement_enabled(Placement::Desktop, &available));
        assert!(!pref.placement_enabled(Placement::PopupSettings, &available));
    }

    #[test]
    fn toggling_placements_starts_from_manifest_list() {
        let available = [
            Placement::Desktop,
            Placement::PopupCalendar,
            Placement::PopupSettings,
        ];
        let mut pref = PluginPreference::default();
        pref.set_placement(Placement::PopupSettings, &available, true);
        assert!(pref.allows_placement(Placement::Desktop, &available));
        assert!(pref.allows_placement(Placement::PopupSettings, &available));
        pref.set_placement(Placement::Desktop, &available, false);
        pref.set_placement(Placement::PopupCalendar, &available, false);
        assert!(pref.placements == Some(vec![Placement::PopupSettings]));
        pref.set_placement(Placement::PopupSettings, &available, false);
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
        let legacy = WidgetStyle {
            accent: "#4aa3ff".to_owned(),
            compact: false,
            ..WidgetStyle::default()
        };
        let desktop = WidgetStyle::system_default(Placement::Desktop);
        let popup = WidgetStyle::system_default(Placement::PopupSettings);
        let mut prefs = PluginPrefs::default();
        prefs.set_enabled("weather", false);
        prefs.set_accent("weather", "#4aa3ff", &legacy);
        assert!(prefs.set_style_flag("weather", "compact", true, &legacy));
        prefs.save(&dir).unwrap();
        let loaded = PluginPrefs::load(&dir);
        let pref = loaded.preference("weather");
        assert!(!pref.enabled);
        let style = pref.style_for(&desktop, &legacy);
        assert_eq!(style.accent, "#4aa3ff");
        assert!(style.compact);
        assert_eq!(style.accent_override(), Some("#4aa3ff"));
        prefs.set_accent("weather", "#112233", &legacy);
        assert_eq!(
            prefs
                .preference("weather")
                .style_for(&desktop, &legacy)
                .accent_override(),
            Some("#112233")
        );
        prefs.set_accent("weather", "bad", &legacy);
        assert_eq!(
            prefs
                .preference("weather")
                .style_for(&desktop, &legacy)
                .accent_override(),
            None
        );
        // libLuna chooses the placement style until the user overrides a field.
        let untouched = PluginPreference::default();
        let effective = untouched.style_for(&desktop, &legacy);
        assert_eq!(effective.accent, "");
        assert!(!effective.compact);
        let effective = untouched.style_for(&popup, &legacy);
        assert!(effective.compact);
        // Pre-2 full snapshots only override fields that were changed from the old
        // plugin defaults, so untouched fields still follow the placement style.
        let snapshot = PluginPreference {
            style: Some(StylePatch {
                version: None,
                accent: Some("#4aa3ff".to_owned()),
                compact: Some(false),
                show_title: Some(true),
                show_subtitle: Some(true),
                show_body: Some(true),
                show_items: Some(false),
                show_progress: Some(true),
            }),
            ..PluginPreference::default()
        };
        let migrated = snapshot.style_for(&popup, &legacy);
        assert!(
            migrated.compact,
            "legacy default compact=false must not override popup"
        );
        assert_eq!(
            migrated.accent, "",
            "legacy default accent must not override"
        );
        assert!(!migrated.show_items, "explicit old override still applies");

        // New partial overrides keep other fields on libLuna defaults.
        let mut partial = PluginPreference::default();
        assert!(partial.set_style_flag("show_items", false, &legacy));
        let desktop_style = partial.style_for(&desktop, &legacy);
        let popup_style = partial.style_for(&popup, &legacy);
        assert!(!desktop_style.show_items);
        assert!(!desktop_style.compact);
        assert!(!popup_style.show_items);
        assert!(popup_style.compact);
        // Publishing a prefs file for the first time only sets the version marker.
        let mut fresh = PluginPreference::default();
        assert!(fresh.set_style_flag("compact", true, &legacy));
        assert_eq!(
            fresh.style.as_ref().and_then(|patch| patch.version),
            Some(2)
        );
        assert!(fresh.style.as_ref().unwrap().show_title.is_none());

        prefs.set_desktop_position(0, "weather", 0.25, 0.5);
        prefs.save(&dir).unwrap();
        let loaded = PluginPrefs::load(&dir);
        assert_eq!(loaded.desktop_position(0, "weather"), Some((0.25, 0.5)));
        assert_eq!(loaded.desktop_position(1, "weather"), None);
        prefs.set_desktop_position(0, "weather", 2.0, -1.0);
        assert_eq!(prefs.desktop_position(0, "weather"), Some((1.0, 0.0)));
        prefs.clear_desktop_position(0, "weather");
        assert_eq!(prefs.desktop_position(0, "weather"), None);

        assert_eq!(prefs.desktop_output("weather", 0), 0);
        prefs.set_desktop_output("weather", 1);
        prefs.save(&dir).unwrap();
        let loaded = PluginPrefs::load(&dir);
        assert_eq!(loaded.desktop_output("weather", 0), 1);
        assert_eq!(loaded.desktop_output("unknown", 0), 0);
        prefs.clear_desktop_output("weather");
        assert_eq!(prefs.desktop_output("weather", 0), 0);
        let _ = std::fs::remove_dir_all(dir);
    }
}
