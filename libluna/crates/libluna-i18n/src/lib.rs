//! # libluna-i18n
//!
//! Lightweight, instance-based multilingual engine — no gettext, no global state.
//!
//! The model is deliberately simple, in the spirit of gettext:
//!
//! - **the key is an English string** (e.g. `"Appearance"`), so a missing translation
//!   degrades gracefully to English;
//! - each language is a **separate file** `i18n/<code>.lang` (format `key = translation`),
//!   which an application embeds or loads at runtime;
//! - every [`I18n`] instance owns its own catalogs and current language, so multiple
//!   windows, documents or tests never interfere with each other.
//!
//! [`Language`] is the normalized UI language code (`pl`, `de`, `en`), while [`Locale`]
//! keeps the full system tag (language, region, encoding, modifier). Use `Language` for
//! catalog selection and `Locale` at the environment boundary.
//!
//! ```no_run
//! use libluna_i18n::I18n;
//! let mut t = I18n::new("pl");
//! t.add_source("pl", "Appearance = Wygląd");
//! assert_eq!(t.tr("Appearance"), "Wygląd");
//! ```
//!
//! Argument substitution: `t.tr_args("Hello, {name}", &[("name", "Ania")])`.
//! Each catalog may define `__name__` — the native language name for the UI.
//!
//! Desktop policy (Luna's `locale.conf`, system catalog directories, bundled Luna
//! catalogs and the global `tr`/`set_locale` runtime) lives in the separate
//! `luna-i18n` crate, not here.

use std::collections::{BTreeMap, HashMap};
use std::fmt;
use std::io;
use std::path::Path;

/// Key for the language name in a given catalog (e.g. `Polski`).
const NAME_KEY: &str = "__name__";

/// Normalized UI language code, e.g. `pl`, `de`, `en`.
///
/// Parsed leniently from a full tag (`pl_PL.UTF-8` → `pl`) so existing inputs keep
/// working. Use [`Locale`] when region/encoding details matter.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Language(String);

impl Language {
    /// Creates a language from a tag (e.g. `pl_PL.UTF-8` → `pl`).
    pub fn new(tag: impl AsRef<str>) -> Self {
        let raw = tag.as_ref();
        // Utnij kodowanie (`.UTF-8`), modyfikator (`@euro`) i listę priorytetów (`pl:en`).
        let base = raw.split(['.', '@', ':']).next().unwrap_or(raw);
        let language = base.split(['_', '-']).next().unwrap_or(base);
        Self(language.to_ascii_lowercase())
    }

    /// Detects the language from the environment (`LC_ALL`, `LC_MESSAGES`, `LANGUAGE`, `LANG`).
    pub fn from_env() -> Self {
        for key in ["LC_ALL", "LC_MESSAGES", "LANGUAGE", "LANG"] {
            if let Ok(value) = std::env::var(key) {
                if !value.is_empty() && value != "C" && value != "POSIX" {
                    return Language::new(value);
                }
            }
        }
        Language::new("en")
    }

    /// Language code (e.g. `pl`).
    pub fn as_str(&self) -> &str {
        &self.0
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
}

impl Default for Language {
    fn default() -> Self {
        Language::new("en")
    }
}

impl fmt::Display for Language {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl AsRef<str> for Language {
    fn as_ref(&self) -> &str {
        &self.0
    }
}

impl From<&str> for Language {
    fn from(value: &str) -> Self {
        Language::new(value)
    }
}

impl From<String> for Language {
    fn from(value: String) -> Self {
        Language::new(value)
    }
}

/// Full locale tag, e.g. `pl_PL.UTF-8`, `de_DE@euro`, `en`.
///
/// Independent from [`Language`]: catalog lookup uses only the primary language code,
/// while the region/encoding/modifier remain available to environment-facing code.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Locale {
    language: Language,
    region: Option<String>,
    encoding: Option<String>,
    modifier: Option<String>,
}

impl Locale {
    /// Creates a locale from a tag (e.g. `pl_PL.UTF-8`).
    pub fn new(tag: impl AsRef<str>) -> Self {
        Self::parse(tag.as_ref())
    }

    /// Parses a full locale tag. A priority list (`pl:en`) selects its first entry.
    pub fn parse(tag: &str) -> Self {
        let first = tag.split(':').find(|part| !part.is_empty()).unwrap_or(tag);
        let (base_modifier, modifier) = match first.split_once('@') {
            Some((base, value)) if !value.is_empty() => (base, Some(value.to_owned())),
            Some((base, _)) => (base, None),
            None => (first, None),
        };
        let (base, encoding) = match base_modifier.split_once('.') {
            Some((base, value)) if !value.is_empty() => (base, Some(value.to_owned())),
            Some((base, _)) => (base, None),
            None => (base_modifier, None),
        };
        let mut parts = base.split(['_', '-']);
        let language = Language::new(parts.next().unwrap_or(base));
        let mut region = None;
        for part in parts {
            if part.is_empty() {
                continue;
            }
            // Czteroliterowy podznacznik to skrypt (np. `zh_Hant_TW`) — szukamy regionu dalej.
            if part.len() == 4 && part.chars().all(|c| c.is_ascii_alphabetic()) {
                continue;
            }
            region = Some(part.to_ascii_uppercase());
            break;
        }
        Self {
            language,
            region,
            encoding,
            modifier,
        }
    }

    /// Detects the full locale from the environment (`LC_ALL`, `LC_MESSAGES`, `LANGUAGE`, `LANG`).
    pub fn from_env() -> Self {
        for key in ["LC_ALL", "LC_MESSAGES", "LANGUAGE", "LANG"] {
            if let Ok(value) = std::env::var(key) {
                if !value.is_empty() && value != "C" && value != "POSIX" {
                    return Locale::new(value);
                }
            }
        }
        Locale::new("en")
    }

    /// Primary language code (e.g. `pl`) — compatibility shorthand for catalog lookup.
    pub fn language(&self) -> &str {
        self.language.as_str()
    }

    /// Structured [`Language`] value.
    pub fn language_tag(&self) -> &Language {
        &self.language
    }

    /// Primary language code (same as [`Locale::language`]).
    pub fn language_code(&self) -> &str {
        self.language.as_str()
    }

    /// Region subtag, normalized to uppercase (e.g. `PL`).
    pub fn region(&self) -> Option<&str> {
        self.region.as_deref()
    }

    /// Encoding suffix (e.g. `UTF-8`).
    pub fn encoding(&self) -> Option<&str> {
        self.encoding.as_deref()
    }

    /// Modifier suffix (e.g. `euro`).
    pub fn modifier(&self) -> Option<&str> {
        self.modifier.as_deref()
    }
}

impl Default for Locale {
    fn default() -> Self {
        Locale::from(Language::default())
    }
}

impl From<Language> for Locale {
    fn from(language: Language) -> Self {
        Self {
            language,
            region: None,
            encoding: None,
            modifier: None,
        }
    }
}

impl From<&str> for Locale {
    fn from(value: &str) -> Self {
        Locale::new(value)
    }
}

impl From<String> for Locale {
    fn from(value: String) -> Self {
        Locale::new(value)
    }
}

impl fmt::Display for Locale {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.language.as_str())?;
        if let Some(region) = &self.region {
            write!(f, "_{region}")?;
        }
        if let Some(encoding) = &self.encoding {
            write!(f, ".{encoding}")?;
        }
        if let Some(modifier) = &self.modifier {
            write!(f, "@{modifier}")?;
        }
        Ok(())
    }
}

/// Translation catalog for one language.
#[derive(Debug, Clone, Default)]
pub struct Catalog {
    entries: HashMap<String, String>,
}

impl Catalog {
    pub fn new() -> Self {
        Self::default()
    }

    /// Builds a catalog from text (format `key = translation`).
    pub fn parse(src: &str) -> Self {
        let mut catalog = Self::new();
        catalog.parse_into(src);
        catalog
    }

    /// Adds/updates entries from text (allows files to override each other).
    pub fn parse_into(&mut self, src: &str) {
        for line in src.lines() {
            let line = line.trim();
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            if let Some((key, value)) = line.split_once('=') {
                self.entries
                    .insert(key.trim().to_owned(), value.trim().to_owned());
            }
        }
    }

    /// Translation for a key, if it exists.
    pub fn get(&self, key: &str) -> Option<&str> {
        self.entries.get(key).map(String::as_str)
    }

    /// Native language name from `__name__` (if defined).
    pub fn name(&self) -> Option<&str> {
        self.get(NAME_KEY)
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }
}

/// Set of catalogs + current locale + fallback language.
#[derive(Debug, Clone)]
pub struct Translations {
    locale: Locale,
    catalogs: BTreeMap<String, Catalog>,
    fallback: String,
}

impl Translations {
    /// Creates an empty set with a fallback language (default `en`).
    pub fn new(locale: Locale) -> Self {
        Self {
            locale,
            catalogs: BTreeMap::new(),
            fallback: "en".to_owned(),
        }
    }

    /// Adds/overlays a language catalog from text.
    pub fn add_source(&mut self, language: &str, src: &str) -> &mut Self {
        self.catalogs
            .entry(Language::new(language).as_str().to_owned())
            .or_default()
            .parse_into(src);
        self
    }

    pub fn locale(&self) -> &Locale {
        &self.locale
    }

    /// Sets the current locale.
    pub fn set_locale(&mut self, locale: Locale) {
        self.locale = locale;
    }

    /// Sets the current language (drops region/encoding details).
    pub fn set_language(&mut self, language: impl Into<Language>) {
        self.locale = Locale::from(language.into());
    }

    /// Short code of the current language.
    pub fn language(&self) -> &str {
        self.locale.language()
    }

    /// Current [`Language`].
    pub fn language_tag(&self) -> &Language {
        self.locale.language_tag()
    }

    /// Available language codes (sorted).
    pub fn languages(&self) -> Vec<String> {
        self.catalogs.keys().cloned().collect()
    }

    /// Native language name from its catalog (e.g. `Polski`).
    pub fn language_name(&self, language: &str) -> Option<&str> {
        let key = Language::new(language);
        self.catalogs.get(key.as_str()).and_then(Catalog::name)
    }

    /// Translates a key; if an entry is missing, returns the key itself (English).
    pub fn translate<'a>(&'a self, key: &'a str) -> &'a str {
        if let Some(catalog) = self.catalogs.get(self.locale.language()) {
            if let Some(value) = catalog.get(key) {
                return value;
            }
        }
        if let Some(catalog) = self.catalogs.get(&self.fallback) {
            if let Some(value) = catalog.get(key) {
                return value;
            }
        }
        key
    }

    /// Translation with `{arguments}` substitution.
    pub fn translate_args(&self, key: &str, args: &[(&str, &str)]) -> String {
        let mut out = self.translate(key).to_owned();
        for (name, value) in args {
            out = out.replace(&format!("{{{name}}}"), value);
        }
        out
    }

    /// Loads a catalog from a single `*.lang` file (language code = file name).
    pub fn load_file(&mut self, path: &Path) -> io::Result<()> {
        const MAX_LANG_BYTES: u64 = 4 * 1024 * 1024;
        const MAX_LANG_LINES: usize = 200_000;
        let Some(code) = path.file_stem().and_then(|s| s.to_str()) else {
            return Ok(());
        };
        let metadata = std::fs::metadata(path)?;
        if !metadata.is_file() || metadata.len() > MAX_LANG_BYTES {
            return Err(io::Error::other("plik językowy jest za duży"));
        }
        let src = std::fs::read_to_string(path)?;
        if src.lines().count() > MAX_LANG_LINES {
            return Err(io::Error::other("plik językowy ma za dużo linii"));
        }
        self.add_source(code, &src);
        Ok(())
    }

    /// Loads all `*.lang` files from a directory; returns the number loaded.
    pub fn load_dir(&mut self, dir: &Path) -> usize {
        let Ok(entries) = std::fs::read_dir(dir) else {
            return 0;
        };
        let mut count = 0;
        for entry in entries.flatten() {
            let path = entry.path();
            if path.extension().and_then(|e| e.to_str()) == Some("lang")
                && self.load_file(&path).is_ok()
            {
                count += 1;
            }
        }
        count
    }
}

impl Default for Translations {
    fn default() -> Self {
        Translations::new(Locale::default())
    }
}

/// Application-owned translation stack: catalogs + current language + fallback.
///
/// This is the recommended entry point for applications. Each instance is independent;
/// no global state is involved.
#[derive(Debug, Clone)]
pub struct I18n {
    translations: Translations,
}

impl I18n {
    /// Creates an empty set for the given language (fallback is English).
    pub fn new(language: impl Into<Language>) -> Self {
        Self {
            translations: Translations::new(Locale::from(language.into())),
        }
    }

    /// Creates an empty set for the given full locale.
    pub fn from_locale(locale: Locale) -> Self {
        Self {
            translations: Translations::new(locale),
        }
    }

    /// Creates an empty set for the language detected from the environment.
    pub fn from_env() -> Self {
        Self::from_locale(Locale::from_env())
    }

    /// Adds/overlays a language catalog from text.
    pub fn add_source(&mut self, language: &str, src: &str) -> &mut Self {
        self.translations.add_source(language, src);
        self
    }

    /// Loads a catalog from a single `*.lang` file.
    pub fn load_file(&mut self, path: &Path) -> io::Result<()> {
        self.translations.load_file(path)
    }

    /// Loads all `*.lang` files from a directory; returns the number loaded.
    pub fn load_dir(&mut self, dir: &Path) -> usize {
        self.translations.load_dir(dir)
    }

    pub fn locale(&self) -> &Locale {
        self.translations.locale()
    }

    /// Current UI language.
    pub fn language(&self) -> &Language {
        self.translations.language_tag()
    }

    /// Current UI language code (e.g. `pl`).
    pub fn language_code(&self) -> &str {
        self.translations.language()
    }

    /// Sets the current full locale.
    pub fn set_locale(&mut self, locale: Locale) {
        self.translations.set_locale(locale);
    }

    /// Sets the current language (drops region/encoding details).
    pub fn set_language(&mut self, language: impl Into<Language>) {
        self.translations.set_language(language);
    }

    /// Available language codes (sorted).
    pub fn languages(&self) -> Vec<String> {
        self.translations.languages()
    }

    /// Native language name from its catalog (e.g. `Polski`).
    pub fn language_name(&self, language: &str) -> Option<&str> {
        self.translations.language_name(language)
    }

    /// Translates a key; missing entries fall back to English and finally to the key.
    pub fn tr<'a>(&'a self, key: &'a str) -> &'a str {
        self.translations.translate(key)
    }

    /// Translation with `{arguments}` substitution.
    pub fn tr_args(&self, key: &str, args: &[(&str, &str)]) -> String {
        self.translations.translate_args(key, args)
    }

    /// Access the underlying catalog set.
    pub fn translations(&self) -> &Translations {
        &self.translations
    }

    /// Mutable access to the underlying catalog set.
    pub fn translations_mut(&mut self) -> &mut Translations {
        &mut self.translations
    }
}

impl Default for I18n {
    fn default() -> Self {
        Self::from_env()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    const EN: &str = "__name__ = English\nAppearance = Appearance\nDark = Dark\nSystem = System\n";
    const PL: &str = "__name__ = Polski\nAppearance = Wygląd\nDark = Ciemny\n";
    const DE: &str = "__name__ = Deutsch\nAppearance = Erscheinungsbild\nDark = Dunkel\n";

    #[test]
    fn locale_normalization() {
        assert_eq!(Locale::new("pl_PL.UTF-8").language(), "pl");
        assert_eq!(Locale::new("pl_PL.UTF-8").language_code(), "pl");
        assert_eq!(Locale::new("de-DE").language(), "de");
        assert_eq!(Locale::new("en_US").language(), "en");
        assert_eq!(Locale::new("C").language(), "c");
    }

    #[test]
    fn language_is_primary_code() {
        assert_eq!(Language::new("pl_PL.UTF-8").as_str(), "pl");
        assert_eq!(Language::new("de-DE").as_str(), "de");
        assert_eq!(Language::new("pl:en").as_str(), "pl");
    }

    #[test]
    fn locale_keeps_region_encoding_and_modifier() {
        let locale = Locale::parse("pl_PL.UTF-8");
        assert_eq!(locale.language_code(), "pl");
        assert_eq!(locale.language_tag(), &Language::new("pl"));
        assert_eq!(locale.region(), Some("PL"));
        assert_eq!(locale.encoding(), Some("UTF-8"));
        assert_eq!(locale.modifier(), None);
        assert_eq!(locale.to_string(), "pl_PL.UTF-8");

        let german = Locale::parse("de_DE@euro");
        assert_eq!(german.language_code(), "de");
        assert_eq!(german.region(), Some("DE"));
        assert_eq!(german.modifier(), Some("euro"));

        let plain = Locale::from(Language::new("pl"));
        assert_eq!(plain.to_string(), "pl");
        assert_eq!(plain.region(), None);
    }

    #[test]
    fn catalog_parses_and_ignores_comments() {
        let c = Catalog::parse("# komentarz\nA = B\n\nC = D = E\n");
        assert_eq!(c.get("A"), Some("B"));
        // Dzielimy tylko po pierwszym `=`.
        assert_eq!(c.get("C"), Some("D = E"));
    }

    #[test]
    fn translates_and_falls_back() {
        let mut t = I18n::new("pl");
        t.add_source("en", EN);
        t.add_source("pl", PL);
        t.add_source("de", DE);
        assert_eq!(t.tr("Appearance"), "Wygląd");
        assert_eq!(t.tr("System"), "System");
        assert_eq!(t.tr("Nieznany klucz"), "Nieznany klucz");
    }

    #[test]
    fn switching_locale_changes_output() {
        let mut t = I18n::new("en");
        t.add_source("pl", PL);
        t.add_source("de", DE);
        t.set_language("de");
        assert_eq!(t.tr("Dark"), "Dunkel");
        t.set_language("pl");
        assert_eq!(t.tr("Dark"), "Ciemny");
    }

    #[test]
    fn language_names_and_listing() {
        let mut t = I18n::new("en");
        t.add_source("en", EN);
        t.add_source("pl", PL);
        t.add_source("de", DE);
        assert_eq!(t.language_name("pl"), Some("Polski"));
        assert_eq!(t.language_name("de"), Some("Deutsch"));
        assert_eq!(t.language_name("en"), Some("English"));
        assert!(t.languages().contains(&"pl".to_owned()));
    }

    #[test]
    fn instances_are_independent() {
        let mut polish = I18n::new("pl");
        polish.add_source("pl", PL);
        let german = {
            let mut t = I18n::new("de");
            t.add_source("de", DE);
            t
        };
        assert_eq!(polish.tr("Dark"), "Ciemny");
        assert_eq!(german.tr("Dark"), "Dunkel");
        assert_eq!(german.language_code(), "de");
        assert_eq!(polish.language_code(), "pl");
    }

    #[test]
    fn locale_tags_accept_encoding_and_priority_list() {
        assert_eq!(Locale::new("pl_PL.UTF-8").language(), "pl");
        assert_eq!(Locale::new("de_DE@euro").language(), "de");
        assert_eq!(Locale::new("pl:en").language(), "pl");
    }

    #[test]
    fn args_substitution() {
        let t = I18n::new("en");
        assert_eq!(t.tr_args("Hi, {name}!", &[("name", "Ada")]), "Hi, Ada!");
    }

    #[test]
    fn load_file_overrides_and_adds() {
        let dir = std::env::temp_dir().join(format!(
            "libluna-i18n-engine-{}-{:?}",
            std::process::id(),
            std::thread::current().id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("xx.lang");
        let mut f = std::fs::File::create(&path).unwrap();
        writeln!(f, "__name__ = Testish").unwrap();
        writeln!(f, "Appearance = Xyglad").unwrap();
        drop(f);

        let mut t = I18n::new("en");
        t.add_source("en", EN);
        t.load_file(&path).unwrap();
        t.set_locale(Locale::new("xx"));
        assert_eq!(t.tr("Appearance"), "Xyglad");
        assert_eq!(t.language_name("xx"), Some("Testish"));
        // Klucz nieprzetłumaczony w `xx` spada do bazy `en`.
        assert_eq!(t.tr("System"), "System");

        let _ = std::fs::remove_dir_all(&dir);
    }
}
