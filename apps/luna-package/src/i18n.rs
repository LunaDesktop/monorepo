//! Per-package translation catalog for `luna-package`.
//!
//! Shared interface vocabulary is bundled in `luna-i18n`; this module embeds
//! strings owned by this package.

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

/// Ostrzeżenie wypisywane przez bibliotekę, gdy brakuje `bwrap`.
pub fn no_sandbox_warning(language: &str) -> &'static str {
    match language {
        "pl" => "luna-package: brak `bwrap` — uruchamiam bez sandboxa (ryzyko: paczka widzi system gospodarza)",
        "de" => "luna-package: `bwrap` fehlt — Start ohne Sandbox (Risiko: Paket sieht das Host-System)",
        _ => "luna-package: `bwrap` is missing — running without sandbox (risk: package can see host system)",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn package_catalog_translates() {
        let pl = new("pl");
        assert_eq!(pl.tr("Format"), "Format");
        assert_eq!(pl.tr("Source"), "Źródło");
        assert_eq!(
            pl.tr_args(
                "Removed {name} ({id}) — {dir}",
                &[("name", "foo"), ("id", "foo-1"), ("dir", "/tmp/foo")]
            ),
            "Usunięto foo (foo-1) — /tmp/foo"
        );
        let de = new("de");
        assert_eq!(de.tr("Program"), "Programm");
    }
}
