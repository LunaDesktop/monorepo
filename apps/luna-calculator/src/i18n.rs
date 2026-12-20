//! Per-package translation catalog for `luna-calculator`.
//!
//! Shared interface vocabulary is bundled in `luna-i18n`; this module embeds
//! strings owned by this package.

pub const SOURCES: &[(&str, &str)] = &[
    ("en", include_str!("../i18n/en.lang")),
    ("pl", include_str!("../i18n/pl.lang")),
    ("de", include_str!("../i18n/de.lang")),
];

/// All catalogs needed by this package.
pub fn all_sources() -> Vec<(&'static str, &'static str)> {
    SOURCES.to_vec()
}

/// Runtime with this package's catalog and bundled common strings.
pub fn new(language: impl Into<libluna_i18n::Language>) -> libluna_i18n::LunaI18n {
    libluna_i18n::LunaI18n::new_with(language, &all_sources())
}

/// Runtime from the environment with this package's catalog.
pub fn from_env() -> libluna_i18n::LunaI18n {
    libluna_i18n::LunaI18n::from_env_with(&all_sources())
}

/// Runtime from `locale.conf` with this package's catalog and user overrides.
pub fn from_config() -> libluna_i18n::LunaI18n {
    libluna_i18n::LunaI18n::from_config_with(&all_sources())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn package_catalog_provides_calculator_strings() {
        let pl = new("pl");
        assert_eq!(pl.tr("Calculator Settings"), "Ustawienia kalkulatora");
        assert_eq!(pl.tr("Division by zero"), "Dzielenie przez zero");
        assert_eq!(pl.tr("Settings"), "Ustawienia");
        let de = new("de");
        assert_eq!(de.tr("Clear history"), "Verlauf löschen");
    }
}
