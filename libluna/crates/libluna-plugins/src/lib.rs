//! # libluna-plugins
//!
//! Lua widgets for the Luna desktop: a validated `plugin.json` manifest,
//! sandboxed Lua 5.4 rendering (`function render(ctx)`) and a verified plugin
//! registry client.
//!
//! A plugin declares one or more placements (`desktop`, `popup-calendar`,
//! `popup-settings`, `popup-notifications`, `panel`) and returns a declarative
//! widget table from Lua. The host paints it with the active theme; Lua never
//! gets filesystem or process access. Network access is opt-in via the
//! `"network"` permission (`luna.http_get`) and read-only system metrics via
//! the `"system"` permission (`luna.system()`).

pub mod install;
pub mod manifest;
pub mod net;
pub mod prefs;
pub mod pseudo_app;
pub mod runtime;
pub mod system;
pub mod ui;

pub use install::{
    default_config_dir, default_plugins_dir, fetch_catalog, install_archive, install_catalog_entry,
    remove_catalog_plugin, remove_plugin, Catalog, CatalogEntry, DEFAULT_CATALOG_URL,
};
pub use manifest::{
    has_image_extension, valid_relative_path, valid_setting_key, Localized, Manifest, Placement,
    SettingOption, SettingSpec, SettingValue, PLUGIN_API,
};
pub use prefs::{
    apply_detail_style, apply_style, PluginPreference, PluginPrefs, StylePatch, WidgetPosition,
    WidgetStyle, PREFS_FILE,
};
pub use pseudo_app::{
    default_apps_dir, desktop_entry as pseudo_app_desktop_entry,
    desktop_file_name as pseudo_app_desktop_file, pseudo_app_enabled, pseudo_app_id,
    sync_pseudo_apps, sync_pseudo_apps_in, DESKTOP_PREFIX,
};
pub use runtime::{
    load_plugin_default_style, load_plugin_locale, load_plugin_placement_style, DetailRow,
    DetailSection, DetailView, Plugin, PluginManager, RenderedDetail, RenderedWidget, WidgetItem,
    WidgetView,
};

/// Error with a human-readable description (shown to the user in the widget).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PluginError(pub String);

impl std::fmt::Display for PluginError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for PluginError {}

impl From<std::io::Error> for PluginError {
    fn from(err: std::io::Error) -> Self {
        Self(err.to_string())
    }
}
