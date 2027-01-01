//! Plugin manifest (`plugin.json`) and placement model.

use std::collections::BTreeMap;
use std::fmt;

use serde::{Deserialize, Serialize};

use crate::prefs::WidgetStyle;

pub const PLUGIN_API: u32 = 1;
/// Maximum number of hosts a manifest may list in `network_hosts`.
pub const MAX_NETWORK_HOSTS: usize = 16;
pub const DEFAULT_ENTRY: &str = "main.lua";
pub const DEFAULT_REFRESH_SECS: u64 = 300;

/// Where a plugin widget is shown in the desktop environment.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Placement {
    Desktop,
    Panel,
    PopupCalendar,
    #[serde(alias = "popup-quick")]
    PopupSettings,
    PopupNotifications,
}

impl Placement {
    pub const ALL: [Placement; 5] = [
        Placement::Desktop,
        Placement::Panel,
        Placement::PopupCalendar,
        Placement::PopupSettings,
        Placement::PopupNotifications,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            Placement::Desktop => "desktop",
            Placement::Panel => "panel",
            Placement::PopupCalendar => "popup-calendar",
            Placement::PopupSettings => "popup-settings",
            Placement::PopupNotifications => "popup-notifications",
        }
    }
}

impl fmt::Display for Placement {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// Optional translated strings in `plugin.json`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Localized {
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default)]
    pub description: Option<String>,
    #[serde(default)]
    pub category: Option<String>,
}

/// Default value for one configurable plugin setting.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum SettingValue {
    Bool(bool),
    Number(f64),
    Text(String),
}

/// One option of a `select` setting. Accepts either `"metric"` or
/// `{"value":"metric","label":"Metric"}` in `plugin.json`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum SettingOption {
    Simple(String),
    Detailed {
        value: String,
        #[serde(default)]
        label: String,
    },
}

impl SettingOption {
    pub fn value(&self) -> &str {
        match self {
            SettingOption::Simple(value) => value,
            SettingOption::Detailed { value, .. } => value,
        }
    }

    pub fn label(&self) -> &str {
        match self {
            SettingOption::Simple(value) => value,
            SettingOption::Detailed { label, value } => {
                if label.trim().is_empty() {
                    value
                } else {
                    label
                }
            }
        }
    }
}

fn default_setting_kind() -> String {
    "text".to_owned()
}

/// Description of a plugin setting editable by the host `settings` page.
/// The actual value lives in `~/.config/luna/plugins/<id>.json` (`ctx.config`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SettingSpec {
    pub key: String,
    #[serde(rename = "type", default = "default_setting_kind")]
    pub kind: String,
    #[serde(default)]
    pub label: String,
    #[serde(default)]
    pub label_key: Option<String>,
    #[serde(default)]
    pub description: Option<String>,
    #[serde(default)]
    pub description_key: Option<String>,
    #[serde(default)]
    pub default: Option<SettingValue>,
    #[serde(default)]
    pub options: Vec<SettingOption>,
    #[serde(default)]
    pub min: Option<f64>,
    #[serde(default)]
    pub max: Option<f64>,
    #[serde(default)]
    pub step: Option<f64>,
    #[serde(default)]
    pub unit: Option<String>,
}

impl SettingSpec {
    pub fn kind_str(&self) -> &str {
        if self.kind.trim().is_empty() {
            "text"
        } else {
            self.kind.as_str()
        }
    }
}

/// Plugin manifest stored as `plugin.json` next to the Lua entry file.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Manifest {
    pub id: String,
    pub name: String,
    #[serde(default = "default_version")]
    pub version: String,
    #[serde(default)]
    pub author: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub category: String,
    #[serde(default = "default_entry")]
    pub entry: String,
    #[serde(default)]
    pub placements: Vec<Placement>,
    #[serde(default = "default_refresh")]
    pub refresh_secs: u64,
    #[serde(default)]
    pub permissions: Vec<String>,
    /// Optional allowlist of HTTPS hosts for the `network` permission.
    /// Empty means any public HTTPS host.
    #[serde(default)]
    pub network_hosts: Vec<String>,
    #[serde(default)]
    pub i18n: BTreeMap<String, Localized>,
    #[serde(default)]
    pub homepage: Option<String>,
    #[serde(default)]
    pub license: Option<String>,
    /// Optional screenshots / preview images (relative paths inside the plugin).
    #[serde(default, alias = "screenshots")]
    pub images: Vec<String>,
    /// Also register the plugin as a launcher pseudo-app that opens its detail window.
    #[serde(default, alias = "app")]
    pub pseudo_app: bool,
    /// Optional icon hint for the pseudo-app (defaults to the plugin id).
    #[serde(default)]
    pub app_icon: Option<String>,
    /// Editable settings schema rendered by Luna Settings.
    #[serde(default)]
    pub settings: Vec<SettingSpec>,
    /// Default widget style (user overrides live in `prefs.json`).
    #[serde(default)]
    pub style: WidgetStyle,
    #[serde(default = "default_api")]
    pub api: u32,
}

fn default_version() -> String {
    "0.0.0".to_owned()
}

fn default_entry() -> String {
    DEFAULT_ENTRY.to_owned()
}

fn default_refresh() -> u64 {
    DEFAULT_REFRESH_SECS
}

fn default_api() -> u32 {
    PLUGIN_API
}

impl Manifest {
    pub fn from_json(text: &str) -> Result<Self, String> {
        let manifest: Manifest =
            serde_json::from_str(text).map_err(|err| format!("invalid plugin.json: {err}"))?;
        manifest.validate()?;
        Ok(manifest)
    }

    pub fn validate(&self) -> Result<(), String> {
        if !valid_id(&self.id) {
            return Err(format!(
                "invalid plugin id `{}` (allowed: a-z 0-9 . _ -, must start with a letter/digit)",
                self.id
            ));
        }
        if self.name.trim().is_empty() {
            return Err("plugin name cannot be empty".to_owned());
        }
        if self.version.trim().is_empty() {
            return Err("plugin version cannot be empty".to_owned());
        }
        if self.api != PLUGIN_API {
            return Err(format!(
                "unsupported plugin API {} (host supports {PLUGIN_API})",
                self.api
            ));
        }
        if self.placements.is_empty() {
            return Err("at least one placement is required".to_owned());
        }
        if self.placements.len() > Placement::ALL.len() {
            return Err("too many placements".to_owned());
        }
        let mut seen = Vec::new();
        for placement in &self.placements {
            if seen.contains(placement) {
                return Err(format!("duplicate placement `{placement}`"));
            }
            seen.push(*placement);
        }
        if !valid_relative_path(&self.entry) {
            return Err(format!("invalid entry path `{}`", self.entry));
        }
        for permission in &self.permissions {
            if !matches!(permission.as_str(), "network" | "system") {
                return Err(format!("unknown permission `{permission}`"));
            }
        }
        if !self.network_hosts.is_empty() {
            if !self.has_permission("network") {
                return Err("network_hosts requires the `network` permission".to_owned());
            }
            if self.network_hosts.len() > MAX_NETWORK_HOSTS {
                return Err(format!("too many network_hosts (max {MAX_NETWORK_HOSTS})"));
            }
            for host in &self.network_hosts {
                if !valid_host_pattern(host) {
                    return Err(format!("invalid network host `{host}`"));
                }
            }
        }
        if self.images.len() > 8 {
            return Err("too many plugin images (max 8)".to_owned());
        }
        for image in &self.images {
            if !valid_relative_path(image) {
                return Err(format!("invalid image path `{image}`"));
            }
            if !has_image_extension(image) {
                return Err(format!(
                    "unsupported image `{image}` (allowed: png, jpg, jpeg, webp, gif)"
                ));
            }
        }
        if let Some(icon) = &self.app_icon {
            let icon = icon.trim();
            if icon.len() > 64 || icon.chars().any(|ch| ch.is_control()) {
                return Err("invalid app_icon".to_owned());
            }
        }
        let mut setting_keys = Vec::new();
        for setting in &self.settings {
            if !valid_setting_key(&setting.key) {
                return Err(format!("invalid setting key `{}`", setting.key));
            }
            if setting_keys.contains(&setting.key) {
                return Err(format!("duplicate setting key `{}`", setting.key));
            }
            setting_keys.push(setting.key.clone());
            match setting.kind_str() {
                "text" | "number" | "bool" => {}
                "select" => {
                    if setting.options.is_empty() {
                        return Err(format!("select setting `{}` requires options", setting.key));
                    }
                }
                other => {
                    return Err(format!("setting `{}`: unknown type `{other}`", setting.key));
                }
            }
            if let Some(min) = setting.min {
                if !min.is_finite() {
                    return Err(format!("setting `{}`: invalid min", setting.key));
                }
            }
            if let Some(max) = setting.max {
                if !max.is_finite() {
                    return Err(format!("setting `{}`: invalid max", setting.key));
                }
            }
            if let (Some(min), Some(max)) = (setting.min, setting.max) {
                if min > max {
                    return Err(format!("setting `{}`: min > max", setting.key));
                }
            }
        }
        if !self.style.accent.trim().is_empty() && self.style.accent_override().is_none() {
            return Err(format!(
                "style.accent must be #rrggbb (got `{}`)",
                self.style.accent
            ));
        }
        Ok(())
    }

    pub fn category_label(&self, locale: &str) -> String {
        if self.category.trim().is_empty() {
            return "General".to_owned();
        }
        self.localized(locale, |l| l.category.as_deref())
            .unwrap_or(&self.category)
            .to_owned()
    }

    pub fn display_name(&self, locale: &str) -> String {
        self.localized(locale, |l| l.name.as_deref())
            .unwrap_or(&self.name)
            .to_owned()
    }

    pub fn display_description(&self, locale: &str) -> String {
        self.localized(locale, |l| l.description.as_deref())
            .unwrap_or(&self.description)
            .to_owned()
    }

    pub fn has_permission(&self, permission: &str) -> bool {
        self.permissions.iter().any(|p| p == permission)
    }

    /// Whether the `network` permission may reach `host`.
    ///
    /// An empty `network_hosts` list allows any public HTTPS host; otherwise
    /// only listed hosts (and subdomains) are reachable.
    pub fn allows_host(&self, host: &str) -> bool {
        if self.network_hosts.is_empty() {
            return true;
        }
        let host = host.trim().trim_end_matches('.').to_ascii_lowercase();
        if host.is_empty() {
            return false;
        }
        self.network_hosts.iter().any(|pattern| {
            let pattern = pattern.to_ascii_lowercase();
            match pattern.strip_prefix("*.") {
                Some(suffix) => {
                    host.len() > suffix.len() + 1
                        && host.ends_with(suffix)
                        && host.as_bytes()[host.len() - suffix.len() - 1] == b'.'
                }
                None => host == pattern || host.ends_with(&format!(".{pattern}")),
            }
        })
    }

    fn localized<'a>(
        &'a self,
        locale: &str,
        pick: impl Fn(&'a Localized) -> Option<&'a str>,
    ) -> Option<&'a str> {
        if self.i18n.is_empty() {
            return None;
        }
        let normalized = locale.replace('-', "_").to_ascii_lowercase();
        let base = normalized.split(['_', '.']).next().unwrap_or("");
        let mut candidates = vec![normalized.clone()];
        if !base.is_empty() && base != normalized {
            candidates.push(base.to_owned());
        }
        if !candidates.iter().any(|c| c == "en") {
            candidates.push("en".to_owned());
        }
        for key in &candidates {
            if let Some(value) = self.i18n.get(key.as_str()).and_then(|entry| pick(entry)) {
                if !value.trim().is_empty() {
                    return Some(value);
                }
            }
        }
        // Locale keys in manifests are usually lowercase (`pl`, `en`, `de`);
        // tolerate case differences without allocating in the common path.
        for (key, entry) in &self.i18n {
            if candidates.iter().any(|c| c.eq_ignore_ascii_case(key)) {
                if let Some(value) = pick(entry) {
                    if !value.trim().is_empty() {
                        return Some(value);
                    }
                }
            }
        }
        None
    }
}

/// Plugin id used in paths and URLs: `[a-z0-9][a-z0-9._-]*`.
pub fn valid_id(id: &str) -> bool {
    let mut chars = id.chars();
    let Some(first) = chars.next() else {
        return false;
    };
    if !(first.is_ascii_lowercase() || first.is_ascii_digit()) {
        return false;
    }
    id.len() <= 64
        && chars.all(|ch| ch.is_ascii_lowercase() || ch.is_ascii_digit() || "._-".contains(ch))
}

/// Relative path that cannot escape the plugin directory.
pub fn valid_relative_path(path: &str) -> bool {
    if path.is_empty() || path.starts_with('/') || path.contains('\\') || path.contains('\0') {
        return false;
    }
    path.split('/')
        .all(|part| !part.is_empty() && part != "." && part != "..")
}

/// Host pattern accepted in `network_hosts`: `api.example.com` or `*.example.com`.
pub fn valid_host_pattern(pattern: &str) -> bool {
    let host = pattern.strip_prefix("*.").unwrap_or(pattern);
    if host.is_empty()
        || host.len() > 253
        || host.starts_with('.')
        || host.ends_with('.')
        || host.contains('*')
    {
        return false;
    }
    host.split('.').all(|label| {
        !label.is_empty()
            && label.len() <= 63
            && !label.starts_with('-')
            && !label.ends_with('-')
            && label
                .chars()
                .all(|ch| ch.is_ascii_alphanumeric() || ch == '-')
    })
}

/// Setting keys are identifiers stored in plugin config JSON.
pub fn valid_setting_key(key: &str) -> bool {
    let mut chars = key.chars();
    let Some(first) = chars.next() else {
        return false;
    };
    if !(first.is_ascii_lowercase() || first.is_ascii_alphabetic()) {
        return false;
    }
    key.len() <= 64
        && chars.all(|ch| {
            ch.is_ascii_lowercase() || ch.is_ascii_digit() || ch == '_' || ch == '-' || ch == '.'
        })
}

pub fn has_image_extension(path: &str) -> bool {
    let lower = path.to_ascii_lowercase();
    [".png", ".jpg", ".jpeg", ".webp", ".gif"]
        .iter()
        .any(|ext| lower.ends_with(ext))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> Manifest {
        Manifest {
            id: "weather".into(),
            name: "Weather".into(),
            version: "1.0.0".into(),
            author: "Luna".into(),
            description: "Forecast widget".into(),
            category: "Widgets".into(),
            entry: "main.lua".into(),
            placements: vec![Placement::Desktop, Placement::PopupCalendar],
            refresh_secs: 600,
            permissions: vec!["network".into()],
            network_hosts: Vec::new(),
            i18n: BTreeMap::from([
                (
                    "pl".into(),
                    Localized {
                        name: Some("Pogoda".into()),
                        description: Some("Widget pogody".into()),
                        category: Some("Widgety".into()),
                    },
                ),
                (
                    "en".into(),
                    Localized {
                        name: Some("Weather".into()),
                        description: None,
                        category: None,
                    },
                ),
            ]),
            homepage: None,
            license: None,
            images: Vec::new(),
            pseudo_app: false,
            app_icon: None,
            settings: Vec::new(),
            style: WidgetStyle::default(),
            api: PLUGIN_API,
        }
    }

    #[test]
    fn parses_placements_and_i18n() {
        let json = serde_json::to_string(&sample()).unwrap();
        let manifest = Manifest::from_json(&json).unwrap();
        assert_eq!(
            manifest.placements,
            vec![Placement::Desktop, Placement::PopupCalendar]
        );
        assert_eq!(manifest.display_name("pl_PL.UTF-8"), "Pogoda");
        assert_eq!(manifest.display_description("pl"), "Widget pogody");
        assert_eq!(manifest.category_label("pl"), "Widgety");
        assert_eq!(manifest.display_name("de"), "Weather");
    }

    #[test]
    fn accepts_popup_quick_alias() {
        let manifest: Manifest =
            serde_json::from_str(r#"{"id":"x","name":"X","placements":["popup-quick"]}"#).unwrap();
        manifest.validate().unwrap();
        assert_eq!(manifest.placements, vec![Placement::PopupSettings]);
    }

    #[test]
    fn rejects_dangerous_ids_and_paths() {
        assert!(valid_id("weather"));
        assert!(valid_id("my.widget-2"));
        assert!(!valid_id("../evil"));
        assert!(!valid_id("Upper"));
        assert!(!valid_id(""));
        assert!(valid_relative_path("main.lua"));
        assert!(valid_relative_path("lib/util.lua"));
        assert!(!valid_relative_path("../escape.lua"));
        assert!(!valid_relative_path("/etc/passwd"));
        assert!(!valid_relative_path("a//b"));
    }

    #[test]
    fn validation_rejects_unknown_permissions_and_empty_placements() {
        let mut manifest = sample();
        manifest.permissions = vec!["shell".into()];
        assert!(manifest.validate().is_err());
        let mut manifest = sample();
        manifest.placements.clear();
        assert!(manifest.validate().is_err());
    }

    #[test]
    fn network_hosts_must_be_valid_and_need_permission() {
        let mut manifest = sample();
        manifest.network_hosts = vec!["api.open-meteo.com".into()];
        manifest.validate().unwrap();
        assert!(manifest.allows_host("api.open-meteo.com"));
        assert!(manifest.allows_host("sub.api.open-meteo.com"));
        assert!(!manifest.allows_host("evil.example"));
        assert!(!manifest.allows_host("api.open-meteo.com.evil.example"));

        manifest.network_hosts = vec!["*.open-meteo.com".into()];
        manifest.validate().unwrap();
        assert!(manifest.allows_host("api.open-meteo.com"));
        assert!(!manifest.allows_host("open-meteo.com"));

        manifest.network_hosts = vec!["https://api.open-meteo.com/path".into()];
        assert!(manifest.validate().is_err());

        manifest.network_hosts = vec!["api.open-meteo.com".into()];
        manifest.permissions.clear();
        assert!(manifest.validate().is_err());
    }

    #[test]
    fn accepts_system_permission() {
        let mut manifest = sample();
        manifest.permissions = vec!["network".into(), "system".into()];
        manifest.validate().unwrap();
        assert!(manifest.has_permission("system"));
    }

    #[test]
    fn empty_network_hosts_allows_any_host() {
        let manifest = sample();
        assert!(manifest.allows_host("anything.example"));
    }

    #[test]
    fn parses_images_and_settings_schema() {
        let json = r#"{
            "id":"weather","name":"Weather","placements":["desktop"],
            "images":["screenshots/desktop.png"],
            "settings":[
                {"key":"city","type":"text","label":"City","label_key":"settings.city","default":"Warszawa"},
                {"key":"lat","type":"number","label":"Latitude","min":-90,"max":90,"default":52.2297},
                {"key":"units","type":"select","label":"Units","default":"metric","options":[{"value":"metric","label":"Metric"},"imperial"]}
            ]
        }"#;
        let manifest = Manifest::from_json(json).unwrap();
        assert_eq!(manifest.images, vec!["screenshots/desktop.png".to_owned()]);
        assert_eq!(manifest.settings.len(), 3);
        assert_eq!(
            manifest.settings[0].label_key.as_deref(),
            Some("settings.city")
        );
        assert_eq!(manifest.settings[2].options[0].value(), "metric");
        assert_eq!(manifest.settings[2].options[1].value(), "imperial");
    }

    #[test]
    fn parses_manifest_style_and_rejects_bad_accent() {
        let manifest = Manifest::from_json(
            r##"{"id":"weather","name":"Weather","placements":["desktop"],"style":{"accent":"#4aa3ff","compact":true}}"##,
        )
        .unwrap();
        assert_eq!(manifest.style.accent_override(), Some("#4aa3ff"));
        assert!(manifest.style.compact);
        assert!(manifest.style.show_title);
        let bad = Manifest::from_json(
            r##"{"id":"weather","name":"Weather","placements":["desktop"],"style":{"accent":"blue"}}"##,
        );
        assert!(bad.is_err());
    }

    #[test]
    fn rejects_bad_images_and_settings() {
        let mut manifest = sample();
        manifest.images = vec!["../evil.png".into()];
        assert!(manifest.validate().is_err());
        let mut manifest = sample();
        manifest.images = vec!["notes.txt".into()];
        assert!(manifest.validate().is_err());
        let mut manifest = sample();
        manifest.settings = vec![SettingSpec {
            key: "mode".into(),
            kind: "select".into(),
            label: "Mode".into(),
            label_key: None,
            description: None,
            description_key: None,
            default: None,
            options: Vec::new(),
            min: None,
            max: None,
            step: None,
            unit: None,
        }];
        assert!(manifest.validate().is_err());
    }
}
