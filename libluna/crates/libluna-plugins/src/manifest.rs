//! Plugin manifest (`plugin.json`) and placement model.

use std::collections::BTreeMap;
use std::fmt;

use serde::{Deserialize, Serialize};

pub const PLUGIN_API: u32 = 1;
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

/// Plugin manifest stored as `plugin.json` next to the Lua entry file.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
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
    #[serde(default)]
    pub i18n: BTreeMap<String, Localized>,
    #[serde(default)]
    pub homepage: Option<String>,
    #[serde(default)]
    pub license: Option<String>,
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
            if !matches!(permission.as_str(), "network") {
                return Err(format!("unknown permission `{permission}`"));
            }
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
}
