//! Per-package translation catalog for `luna-region`.
//!
//! Shared interface vocabulary is bundled in `luna-i18n`; this module embeds
//! strings owned by this package.

pub const SOURCES: &[(&str, &str)] = &[
    ("en", include_str!("../i18n/en.lang")),
    ("pl", include_str!("../i18n/pl.lang")),
    ("de", include_str!("../i18n/de.lang")),
];

/// All catalogs needed by this package (own catalog + required library catalogs).
pub fn all_sources() -> Vec<(&'static str, &'static str)> {
    SOURCES.to_vec()
}

/// Runtime with this package's catalog and bundled common strings.
pub fn new(language: impl Into<luna_i18n::Language>) -> luna_i18n::LunaI18n {
    luna_i18n::LunaI18n::new_with(language, &all_sources())
}

/// Runtime from the environment with this package's catalog.
pub fn from_env() -> luna_i18n::LunaI18n {
    luna_i18n::LunaI18n::from_env_with(&all_sources())
}

/// Runtime from `locale.conf` with this package's catalog and user overrides.
pub fn from_config() -> luna_i18n::LunaI18n {
    luna_i18n::LunaI18n::from_config_with(&all_sources())
}
