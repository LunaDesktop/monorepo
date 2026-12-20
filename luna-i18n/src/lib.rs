//! # luna-i18n
//!
//! Luna's multilingual runtime — no gettext and no external dependencies.
//!
//! The engine (`libluna-i18n`) is instance-based and does not own any global state.
//! This crate adds Luna desktop policy on top of it: `locale.conf`, bundled common
//! interface strings, system catalog directories and the instance API ([`LunaI18n`])
//! that applications should own. Package-specific strings live in each package's
//! own `i18n/<lang>.lang` and are composed with [`LunaI18n::from_config_with`].
//! The legacy global helpers (`tr`, `tr_args`, `set_locale`,
//! `refresh_from_config`, `t!`) are available only with the opt-in `legacy-global`
//! feature; they are disabled by default.
//!
//! ```no_run
//! use luna_i18n::LunaI18n;
//! let runtime = LunaI18n::from_config();
//! assert_eq!(runtime.tr("Appearance"), "Wygląd");
//! ```
//!
//! Argument substitution: `tr_args("Hello, {name}", &[("name", "Ania")])`.
//! Each catalog may define `__name__` — the native language name for the UI.

use std::io;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
#[cfg(feature = "legacy-global")]
use std::sync::{OnceLock, RwLock};
use std::time::SystemTime;

pub use libluna_i18n::{Catalog, I18n, Language, Locale, Translations};

/// Bundled common catalogs shared across Luna packages.
///
/// Package-specific strings live in each package's own `i18n/<lang>.lang`.
pub const BUNDLED_SOURCES: &[(&str, &str)] = &[
    ("en", include_str!("../i18n/en.lang")),
    ("pl", include_str!("../i18n/pl.lang")),
    ("de", include_str!("../i18n/de.lang")),
];

/// Standard search directories for languages loaded at runtime.
pub fn catalog_dirs() -> Vec<PathBuf> {
    let mut dirs = Vec::new();
    dirs.push(PathBuf::from("/usr/share/luna/i18n"));
    if let Some(data) = std::env::var_os("XDG_DATA_HOME")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".local/share")))
    {
        dirs.push(data.join("luna/i18n"));
    }
    if let Some(config) = std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config")))
    {
        dirs.push(config.join("luna/i18n"));
    }
    dirs
}

/// Luna Settings language choice file: `$XDG_CONFIG_HOME/luna/locale.conf`.
pub fn locale_config_path() -> Option<PathBuf> {
    if let Some(dir) = std::env::var_os("XDG_CONFIG_HOME").filter(|d| !d.is_empty()) {
        return Some(PathBuf::from(dir).join("luna/locale.conf"));
    }
    std::env::var_os("HOME")
        .filter(|h| !h.is_empty())
        .map(|h| PathBuf::from(h).join(".config/luna/locale.conf"))
}

fn locale_config_stamp() -> Option<SystemTime> {
    locale_config_path()
        .and_then(|p| std::fs::metadata(p).ok())
        .and_then(|m| m.modified().ok())
}

/// Parses the simple `key = value` format from `locale.conf`.
fn parse_language(text: &str) -> Option<String> {
    for line in text.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let Some((key, value)) = line.split_once('=') else {
            continue;
        };
        if key.trim() != "language" {
            continue;
        }
        let value = value.trim();
        if !value.is_empty()
            && value
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
        {
            return Some(value.to_owned());
        }
    }
    None
}

fn read_language(path: &Path) -> Option<String> {
    std::fs::read_to_string(path)
        .ok()
        .and_then(|text| parse_language(&text))
}

fn write_language(path: &Path, language: &str) -> io::Result<()> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let text = format!("# Luna — język interfejsu\nlanguage = {language}\n");
    // Zapis przez plik tymczasowy: przerwany zapis nie zostawia pustej konfiguracji.
    let tmp = path.with_extension("conf.tmp");
    std::fs::write(&tmp, text)?;
    std::fs::rename(tmp, path)
}

/// Language selected in Settings (or detected from the environment when the file is missing).
pub fn preferred_locale() -> Locale {
    locale_config_path()
        .and_then(|path| read_language(&path))
        .map(Locale::new)
        .unwrap_or_else(Locale::from_env)
}

/// Saves the language choice to `$XDG_CONFIG_HOME/luna/locale.conf` and propagates it to the session.
pub fn save_language(language: &Language) -> io::Result<()> {
    let Some(path) = locale_config_path() else {
        return Ok(());
    };
    write_language(&path, language.as_str())?;
    propagate_locale(language.as_str());
    Ok(())
}

/// Saves the locale choice to `$XDG_CONFIG_HOME/luna/locale.conf`.
///
/// Additionally propagates `LANGUAGE` to the **entire user session**:
/// - `~/.config/environment.d/00-luna-locale.conf` (new services/processes),
/// - the D-Bus activation environment (`dbus-update-activation-environment`),
/// - the systemd user manager (`systemctl --user import-environment`).
///
/// Thanks to this, new applications (even outside Luna) start immediately in the new language;
/// already running programs must be restarted — just like in GNOME/KDE.
pub fn save_preferred_locale(locale: &Locale) -> io::Result<()> {
    save_language(locale.language_tag())
}

/// Path to the `environment.d` file for Luna's language.
fn environment_locale_path() -> Option<PathBuf> {
    let config = std::env::var_os("XDG_CONFIG_HOME")
        .filter(|value| !value.is_empty())
        .map(PathBuf::from)
        .or_else(|| {
            std::env::var_os("HOME")
                .filter(|value| !value.is_empty())
                .map(|home| PathBuf::from(home).join(".config"))
        })?;
    Some(config.join("environment.d").join("00-luna-locale.conf"))
}

/// Full locale tag for the language (if we know the mapping).
fn full_locale(language: &str) -> Option<&'static str> {
    match language {
        "pl" => Some("pl_PL.UTF-8"),
        "en" => Some("en_US.UTF-8"),
        "de" => Some("de_DE.UTF-8"),
        _ => None,
    }
}

/// Directory for user-generated locales (no root required).
fn user_locale_root() -> Option<PathBuf> {
    std::env::var_os("HOME")
        .filter(|value| !value.is_empty())
        .map(|home| PathBuf::from(home).join(".local/share/locale"))
}

fn user_locale_exists(full: &str) -> bool {
    user_locale_root()
        .map(|root| root.join(full).is_dir())
        .unwrap_or(false)
}

/// Generates a locale in the user directory when it is missing from the system.
///
/// Works without root (`localedef` writes to `~/.local/share/locale`), so
/// e.g. German can work in Qt/GTK even on a system where only
/// `pl_PL`/`en_US` were generated. Returns `true` if the locale is available.
fn ensure_user_locale(full: &str) -> bool {
    if locale_available(full) || user_locale_exists(full) {
        return true;
    }
    let Some(root) = user_locale_root() else {
        return false;
    };
    let Some(source) = full.split('.').next() else {
        return false;
    };
    if let Some(parent) = root.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let _ = std::fs::create_dir_all(&root);
    let target = root.join(full);
    for program in ["localedef", "/usr/sbin/localedef", "/usr/bin/localedef"] {
        if Command::new(program)
            .args(["-i", source, "-f", "UTF-8"])
            .arg(&target)
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .is_ok_and(|status| status.success())
        {
            return target.is_dir();
        }
    }
    false
}

/// Prepares user locales for known languages (called on change).
fn prepare_user_locales() {
    for full in ["pl_PL.UTF-8", "en_US.UTF-8", "de_DE.UTF-8", "C.UTF-8"] {
        let _ = ensure_user_locale(full);
    }
}

/// Sets `LANGUAGE`/`LANG` in the **current process** (without writing files).
///
/// Called after detecting a `locale.conf` change (see [`LunaI18n::poll_config`] and
/// [`refresh_from_config`]) so that processes launched from the shell (launcher,
/// terminal) inherit the language even when they do not use gettext (`LANGUAGE`).
pub fn sync_environment(locale: &Locale) {
    let language = locale.language();
    std::env::set_var("LANGUAGE", language);
    let Some(full) = full_locale(language) else {
        return;
    };
    if locale_available(full) {
        std::env::set_var("LANG", full);
    } else if user_locale_exists(full) {
        std::env::set_var("LANG", full);
        if let Some(root) = user_locale_root() {
            std::env::set_var("LOCPATH", root);
        }
    }
}

fn propagate_locale(language: &str) {
    // Bieżący proces i wszystkie uruchamiane z niego dzieci.
    prepare_user_locales();
    sync_environment(&Locale::new(language));

    // Gdy locale języka jest wygenerowane w systemie lub w katalogu użytkownika,
    // ustawiamy też `LANG` — z tego korzystają m.in. aplikacje Qt.
    let full = full_locale(language)
        .filter(|locale| locale_available(locale) || user_locale_exists(locale));
    if let Some(locale) = full {
        std::env::set_var("LANG", locale);
    }
    // `LOCPATH` jest potrzebne tylko wtedy, gdy locale pochodzi z katalogu użytkownika.
    let user_locale = full.is_some_and(|locale| !locale_available(locale));
    if user_locale {
        if let Some(root) = user_locale_root() {
            std::env::set_var("LOCPATH", &root);
        }
    }

    if let Some(path) = environment_locale_path() {
        if let Some(dir) = path.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        let mut body = format!(
            "# Wygenerowane przez Luna Settings — język interfejsu.\nLANGUAGE={language}\n"
        );
        if let Some(locale) = full {
            body.push_str(&format!("LANG={locale}\n"));
        }
        if user_locale {
            if let Some(root) = user_locale_root() {
                body.push_str(&format!("LOCPATH={}\n", root.display()));
            }
        }
        let _ = std::fs::write(path, body);
    }

    // Aplikacje aktywowane przez D-Busa i usługi użytkownika mają widzieć nowy język.
    let mut vars: Vec<&str> = vec!["LANGUAGE"];
    if full.is_some() {
        vars.push("LANG");
    }
    if user_locale {
        vars.push("LOCPATH");
    }
    const DBUS_UPDATE: [&str; 3] = [
        "dbus-update-activation-environment",
        "/usr/bin/dbus-update-activation-environment",
        "/usr/sbin/dbus-update-activation-environment",
    ];
    for program in DBUS_UPDATE {
        let mut command = Command::new(program);
        command.arg("--systemd").args(&vars);
        if command
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .is_ok_and(|status| status.success())
        {
            break;
        }
    }
    const SYSTEMCTL: [&str; 3] = ["systemctl", "/usr/bin/systemctl", "/usr/sbin/systemctl"];
    for program in SYSTEMCTL {
        let mut command = Command::new(program);
        command.args(["--user", "import-environment"]).args(&vars);
        if command
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .is_ok_and(|status| status.success())
        {
            break;
        }
    }
}

/// Is the locale generated on the system (`locale -a`)?
fn locale_available(name: &str) -> bool {
    fn normalize(value: &str) -> String {
        value
            .chars()
            .filter(|c| *c != '-' && *c != '.')
            .flat_map(char::to_lowercase)
            .collect()
    }
    let wanted = normalize(name);
    Command::new("locale")
        .arg("-a")
        .output()
        .ok()
        .map(|output| {
            String::from_utf8_lossy(&output.stdout)
                .lines()
                .any(|line| normalize(line.trim()) == wanted)
        })
        .unwrap_or(false)
}

/// Luna's translation runtime wrapping an application-owned [`I18n`] instance.
///
/// This is the recommended API for Luna applications: it loads bundled common
/// catalogs (and optional package catalogs via [`LunaI18n::from_config_with`]),
/// reads/writes `locale.conf` and reports when the configured language changed.
/// Each runtime is independent — no global state is involved.
#[derive(Debug, Clone)]
pub struct LunaI18n {
    i18n: I18n,
    stamp: Option<SystemTime>,
}

impl LunaI18n {
    /// Creates a runtime for the given language with bundled common catalogs.
    pub fn new(language: impl Into<Language>) -> Self {
        Self::from_locale(Locale::from(language.into()))
    }

    /// Creates a runtime for the given language with an additional package catalog.
    pub fn new_with(language: impl Into<Language>, sources: &[(&str, &str)]) -> Self {
        Self::from_locale_with(Locale::from(language.into()), sources)
    }

    /// Creates a runtime for the given locale with bundled common catalogs.
    pub fn from_locale(locale: Locale) -> Self {
        Self::from_locale_with(locale, &[])
    }

    /// Creates a runtime for the given locale with bundled common catalogs and
    /// additional package catalogs (package catalogs override common strings).
    pub fn from_locale_with(locale: Locale, sources: &[(&str, &str)]) -> Self {
        let mut i18n = I18n::from_locale(locale);
        for (language, source) in BUNDLED_SOURCES {
            i18n.add_source(language, source);
        }
        for (language, source) in sources {
            i18n.add_source(language, source);
        }
        Self {
            i18n,
            stamp: locale_config_stamp(),
        }
    }

    /// Creates a runtime for the language detected from the environment.
    pub fn from_env() -> Self {
        Self::from_locale(Locale::from_env())
    }

    /// Like [`LunaI18n::from_env`], with additional package catalogs.
    pub fn from_env_with(sources: &[(&str, &str)]) -> Self {
        Self::from_locale_with(Locale::from_env(), sources)
    }

    /// Loads the language from `locale.conf` (or the environment), overlays system
    /// catalogs and synchronizes `LANGUAGE`/`LANG` in the current process.
    pub fn from_config() -> Self {
        Self::from_config_with(&[])
    }

    /// Like [`LunaI18n::from_config`], with package catalogs loaded before user
    /// and system overrides.
    pub fn from_config_with(sources: &[(&str, &str)]) -> Self {
        let locale = preferred_locale();
        let mut runtime = Self::from_locale_with(locale, sources);
        runtime.reload_catalogs();
        runtime.sync_environment();
        runtime
    }

    /// Access the underlying engine instance.
    pub fn i18n(&self) -> &I18n {
        &self.i18n
    }

    /// Mutable access to the underlying engine instance.
    pub fn i18n_mut(&mut self) -> &mut I18n {
        &mut self.i18n
    }

    pub fn locale(&self) -> &Locale {
        self.i18n.locale()
    }

    pub fn language(&self) -> &Language {
        self.i18n.language()
    }

    pub fn language_code(&self) -> &str {
        self.i18n.language_code()
    }

    /// Changes the runtime language without writing `locale.conf`.
    pub fn set_language(&mut self, language: impl Into<Language>) {
        self.i18n.set_language(language);
    }

    /// Changes the runtime locale without writing `locale.conf`.
    pub fn set_locale(&mut self, locale: Locale) {
        self.i18n.set_locale(locale);
    }

    /// Adds/overlays a catalog from text.
    pub fn add_source(&mut self, language: &str, src: &str) -> &mut Self {
        self.i18n.add_source(language, src);
        self
    }

    /// Loads all `*.lang` files from one directory.
    pub fn load_dir(&mut self, dir: &Path) -> usize {
        self.i18n.load_dir(dir)
    }

    /// Loads languages from standard Luna directories (they override bundled ones).
    pub fn reload_catalogs(&mut self) -> usize {
        catalog_dirs()
            .iter()
            .map(|dir| self.i18n.load_dir(dir))
            .sum()
    }

    pub fn languages(&self) -> Vec<String> {
        self.i18n.languages()
    }

    pub fn language_name(&self, language: &str) -> Option<&str> {
        self.i18n.language_name(language)
    }

    /// Translated string.
    pub fn tr<'a>(&'a self, key: &'a str) -> &'a str {
        self.i18n.tr(key)
    }

    /// Translated string with argument substitution.
    pub fn tr_args(&self, key: &str, args: &[(&str, &str)]) -> String {
        self.i18n.tr_args(key, args)
    }

    /// Sets `LANGUAGE`/`LANG` in the current process from the current runtime locale.
    pub fn sync_environment(&self) {
        sync_environment(self.i18n.locale());
    }

    /// Saves the language to `locale.conf`, propagates it to the session and applies it.
    pub fn save_language(&mut self, language: &Language) -> io::Result<()> {
        crate::save_language(language)?;
        self.i18n.set_language(language.clone());
        self.stamp = locale_config_stamp();
        Ok(())
    }

    /// Immediately applies the preferred locale from `locale.conf`, reloads catalogs
    /// and synchronizes the environment. Returns `true` when the language changed.
    pub fn load_from_config(&mut self) -> bool {
        let previous = self.i18n.language().clone();
        let locale = preferred_locale();
        let changed = previous != *locale.language_tag();
        self.i18n.set_locale(locale);
        self.reload_catalogs();
        self.sync_environment();
        self.stamp = locale_config_stamp();
        changed
    }

    /// Cheap poll for event loops: reloads catalogs when `locale.conf` changed.
    /// Returns `true` when the configured UI language changed (redraw needed).
    pub fn poll_config(&mut self) -> bool {
        let stamp = locale_config_stamp();
        if stamp == self.stamp {
            return false;
        }
        self.stamp = stamp;
        let previous = self.i18n.language().clone();
        let locale = preferred_locale();
        let changed = previous != *locale.language_tag();
        if changed {
            self.i18n.set_locale(locale);
        }
        self.reload_catalogs();
        self.sync_environment();
        changed
    }
}

impl Default for LunaI18n {
    fn default() -> Self {
        Self::from_config()
    }
}

/// Global translations instance (compatibility shim for existing applications).
#[cfg(feature = "legacy-global")]
fn global() -> &'static RwLock<LunaI18n> {
    static GLOBAL: OnceLock<RwLock<LunaI18n>> = OnceLock::new();
    GLOBAL.get_or_init(|| RwLock::new(LunaI18n::from_locale(Locale::from_env())))
}

/// Sets the global language.
#[cfg(feature = "legacy-global")]
pub fn set_locale(locale: impl Into<Locale>) {
    if let Ok(mut guard) = global().write() {
        guard.set_locale(locale.into());
    }
}

/// Current global language.
#[cfg(feature = "legacy-global")]
pub fn locale() -> Locale {
    global()
        .read()
        .map(|g| g.locale().clone())
        .unwrap_or_default()
}

/// Loads languages from standard directories (they override built-in ones).
/// Returns the number of files loaded.
#[cfg(feature = "legacy-global")]
pub fn load_catalogs_from_dirs() -> usize {
    match global().write() {
        Ok(mut guard) => guard.reload_catalogs(),
        Err(_) => 0,
    }
}

/// Polls `locale.conf` for changes and reloads the global runtime when needed.
///
/// Legacy compatibility entry point for `AppConfig::poll`; new code should own a
/// [`LunaI18n`] instance and call [`LunaI18n::poll_config`] instead.
/// Returns `true` when the effective UI language changed, so the caller can request
/// a redraw.
#[cfg(feature = "legacy-global")]
pub fn refresh_from_config() -> bool {
    match global().write() {
        Ok(mut guard) => guard.poll_config(),
        Err(_) => false,
    }
}

/// Available language codes (global).
#[cfg(feature = "legacy-global")]
pub fn languages() -> Vec<String> {
    global().read().map(|g| g.languages()).unwrap_or_default()
}

/// Native language name (global).
#[cfg(feature = "legacy-global")]
pub fn language_name(language: &str) -> Option<String> {
    global()
        .read()
        .ok()
        .and_then(|g| g.language_name(language).map(str::to_owned))
}

/// Translated string (global).
#[cfg(feature = "legacy-global")]
pub fn tr(key: &str) -> String {
    global()
        .read()
        .map(|g| g.tr(key).to_owned())
        .unwrap_or_else(|_| key.to_owned())
}

/// Translated string with argument substitution (global).
#[cfg(feature = "legacy-global")]
pub fn tr_args(key: &str, args: &[(&str, &str)]) -> String {
    global()
        .read()
        .map(|g| g.tr_args(key, args))
        .unwrap_or_else(|_| key.to_owned())
}

/// Shorthand for [`tr`] / [`tr_args`].
///
/// ```ignore
/// let s = t!("Appearance");
/// let s = t!("Witaj, {name}", name = "Ania");
/// ```
#[cfg(feature = "legacy-global")]
#[macro_export]
macro_rules! t {
    ($key:expr) => {
        $crate::tr($key)
    };
    ($key:expr, $($k:ident = $v:expr),+ $(,)?) => {
        $crate::tr_args($key, &[$( (stringify!($k), $v) ),+])
    };
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    #[test]
    fn locale_normalization() {
        assert_eq!(Locale::new("pl_PL.UTF-8").language(), "pl");
        assert_eq!(Locale::new("de-DE").language(), "de");
        assert_eq!(Locale::new("en_US").language(), "en");
        assert_eq!(Locale::new("C").language(), "c");
    }

    #[test]
    fn language_and_locale_are_split() {
        let locale = Locale::parse("pl_PL.UTF-8");
        assert_eq!(locale.language_tag(), &Language::new("pl"));
        assert_eq!(locale.region(), Some("PL"));
        assert_eq!(locale.encoding(), Some("UTF-8"));
        assert_eq!(Language::new("pl_PL.UTF-8").as_str(), "pl");
    }

    #[test]
    fn catalog_parses_and_ignores_comments() {
        let c = Catalog::parse("# komentarz\nA = B\n\nC = D = E\n");
        assert_eq!(c.get("A"), Some("B"));
        // Dzielimy tylko po pierwszym `=`.
        assert_eq!(c.get("C"), Some("D = E"));
    }

    #[test]
    fn builtin_translates_and_falls_back() {
        let t = LunaI18n::new("pl");
        assert_eq!(t.tr("Appearance"), "Wygląd");
        assert_eq!(t.tr("Nieznany klucz"), "Nieznany klucz");
    }

    #[test]
    fn package_catalog_overrides_common_and_user_overrides_package() {
        let mut t = LunaI18n::new_with("en", &[("en", "Appearance = Package")]);
        assert_eq!(t.tr("Appearance"), "Package");
        assert_eq!(t.tr("Dark"), "Dark");
        t.add_source("en", "Appearance = User");
        assert_eq!(t.tr("Appearance"), "User");
    }

    #[test]
    fn switching_locale_changes_output() {
        let mut t = LunaI18n::new("en");
        t.set_language("de");
        assert_eq!(t.tr("Dark"), "Dunkel");
        t.set_language("pl");
        assert_eq!(t.tr("Dark"), "Ciemny");
    }

    #[test]
    fn language_names_and_listing() {
        let t = LunaI18n::new("en");
        assert_eq!(t.language_name("pl"), Some("Polski"));
        assert_eq!(t.language_name("de"), Some("Deutsch"));
        assert_eq!(t.language_name("en"), Some("English"));
        assert!(t.languages().contains(&"pl".to_owned()));
    }

    #[test]
    fn instances_are_independent() {
        let mut pl = LunaI18n::new("pl");
        let mut de = LunaI18n::new("de");
        assert_eq!(pl.tr("Dark"), "Ciemny");
        assert_eq!(de.tr("Dark"), "Dunkel");
        de.set_language("en");
        assert_eq!(pl.language_code(), "pl");
        assert_eq!(de.language_code(), "en");
        pl.add_source("xx", "Dark = X");
        assert_eq!(pl.tr("Dark"), "Ciemny");
    }

    #[test]
    fn locale_tags_accept_encoding_and_priority_list() {
        assert_eq!(Locale::new("pl_PL.UTF-8").language(), "pl");
        assert_eq!(Locale::new("de_DE@euro").language(), "de");
        assert_eq!(Locale::new("pl:en").language(), "pl");
    }

    #[test]
    fn args_substitution() {
        let t = LunaI18n::new("en");
        assert_eq!(t.tr_args("Hi, {name}!", &[("name", "Ada")]), "Hi, Ada!");
    }

    #[test]
    fn load_file_overrides_and_adds() {
        let dir = std::env::temp_dir().join(format!(
            "luna-i18n-test-{}-{:?}",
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

        let mut t = LunaI18n::new("en");
        t.i18n_mut().load_file(&path).unwrap();
        t.set_locale(Locale::new("xx"));
        assert_eq!(t.tr("Appearance"), "Xyglad");
        assert_eq!(t.language_name("xx"), Some("Testish"));
        // Klucz nieprzetłumaczony w `xx` spada do bazy `en`.
        assert_eq!(t.tr("System"), "System");

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn locale_config_parses_and_roundtrips() {
        assert_eq!(parse_language("language = pl\n").as_deref(), Some("pl"));
        assert_eq!(
            parse_language("# komentarz\n language=de_DE \n").as_deref(),
            Some("de_DE")
        );
        assert_eq!(parse_language("language = \n"), None);
        assert_eq!(parse_language("language = ../zle\n"), None);
        assert_eq!(parse_language("appearance = dark\n"), None);

        let dir = std::env::temp_dir().join(format!(
            "luna-i18n-locale-{}-{:?}",
            std::process::id(),
            std::thread::current().id()
        ));
        let path = dir.join("luna/locale.conf");
        write_language(&path, "de").unwrap();
        assert_eq!(read_language(&path).as_deref(), Some("de"));
        std::fs::write(&path, "# ręcznie\nlanguage=pl\n").unwrap();
        assert_eq!(read_language(&path).as_deref(), Some("pl"));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
