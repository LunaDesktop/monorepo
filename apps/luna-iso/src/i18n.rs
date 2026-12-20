//! Per-package translation catalog for `luna-iso`.
//!
//! Shared interface vocabulary is bundled in `luna-i18n`; this module embeds
//! strings owned by this package.

use std::cell::RefCell;
use std::rc::Rc;

use libluna_i18n::LunaI18n;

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
pub fn new(language: impl Into<libluna_i18n::Language>) -> LunaI18n {
    LunaI18n::new_with(language, &all_sources())
}

/// Runtime from the environment with this package's catalog.
pub fn from_env() -> LunaI18n {
    LunaI18n::from_env_with(&all_sources())
}

/// Runtime from `locale.conf` with this package's catalog and user overrides.
pub fn from_config() -> LunaI18n {
    LunaI18n::from_config_with(&all_sources())
}

/// Shared runtime handle owned by the application.
pub type Shared = Rc<RefCell<LunaI18n>>;

pub fn shared() -> Shared {
    Rc::new(RefCell::new(from_config()))
}

pub fn tr(i18n: &Shared, key: &str) -> String {
    i18n.borrow().tr(key).to_owned()
}

pub fn tr_args(i18n: &Shared, key: &str, args: &[(&str, &str)]) -> String {
    i18n.borrow().tr_args(key, args)
}

/// Translates a critical-package reason (static key or propagated template).
pub fn tr_critical_reason(i18n: &Shared, reason: &str) -> String {
    if let Some(root) = reason.strip_prefix("Required by critical package ") {
        tr_args(
            i18n,
            "Required by critical package {root}",
            &[("root", root)],
        )
    } else {
        tr(i18n, reason)
    }
}

const HELP_EN: &str = include_str!("../i18n/help/en.txt");
const HELP_PL: &str = include_str!("../i18n/help/pl.txt");
const HELP_DE: &str = include_str!("../i18n/help/de.txt");

/// Help text for the CLI entry point.
pub fn usage(language: &str) -> &'static str {
    match language {
        "pl" => HELP_PL,
        "de" => HELP_DE,
        _ => HELP_EN,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn package_catalog_translates() {
        let pl = new("pl");
        assert_eq!(pl.tr("Packages"), "Pakiety");
        assert_eq!(pl.tr("Settings"), "Ustawienia");
        let de = new("de");
        assert_eq!(de.tr("Settings"), "Einstellungen");
    }
}
