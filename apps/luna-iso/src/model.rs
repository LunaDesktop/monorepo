//! Model planu ISO: tożsamość dystrybucji, repozytoria, pakiety, styl i budowa.
//!
//! Ten moduł nie uruchamia procesów ani nie zna UI — dzięki temu walidację
//! i serializację planu dla backendu można testować bez okna i bez roota.

use std::cmp::Ordering;
use std::path::Path;

use serde::{Deserialize, Serialize};

/// Pole formularza, którego dotyczy problem walidacji.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Field {
    Name,
    Id,
    Version,
    VersionId,
    PrettyName,
    Homepage,
    Logo,
    Hostname,
    Locale,
    Timezone,
    KeyboardLayout,
    KeyboardVariant,
    KeyboardModel,
    LiveUser,
    LiveFullName,
    RepoUrl,
    RepoName,
    ThemeId,
    Wallpaper,
    LogoPath,
    Accent,
    Output,
    VolumeLabel,
    WorkDir,
}

/// Problem z planem. `blocking` zatrzymuje przejście dalej i budowę.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Issue {
    pub field: Option<Field>,
    pub message: String,
    pub blocking: bool,
}

impl Issue {
    pub fn blocking(message: impl Into<String>) -> Self {
        Self {
            field: None,
            message: message.into(),
            blocking: true,
        }
    }

    pub fn warning(message: impl Into<String>) -> Self {
        Self {
            field: None,
            message: message.into(),
            blocking: false,
        }
    }

    pub fn at(field: Field, message: impl Into<String>) -> Self {
        Self {
            field: Some(field),
            message: message.into(),
            blocking: true,
        }
    }
}

/// Pakiety, których wykluczenie uniemożliwi uruchomienie systemu.
///
/// `reason` to identyfikator tłumaczenia (msgid), tłumaczony dopiero w UI.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CriticalPackage {
    pub name: &'static str,
    pub reason: &'static str,
}

pub const CRITICAL_PACKAGES: &[CriticalPackage] = &[
    CriticalPackage {
        name: "kernel",
        reason: "the kernel is required to boot",
    },
    CriticalPackage {
        name: "systemd",
        reason: "PID 1 — the system cannot start without it",
    },
    CriticalPackage {
        name: "glibc",
        reason: "the base C library used by every program",
    },
    CriticalPackage {
        name: "pag",
        reason: "the package manager used to repair and update the system",
    },
    CriticalPackage {
        name: "pagan-initramfs",
        reason: "builds the live initramfs",
    },
    CriticalPackage {
        name: "pagan-release",
        reason: "PaganOS identity and release metadata",
    },
    CriticalPackage {
        name: "luna",
        reason: "the Luna desktop environment",
    },
    CriticalPackage {
        name: "luna-branding",
        reason: "Luna branding and default configuration",
    },
    CriticalPackage {
        name: "luna-desktop",
        reason: "the Luna desktop surface",
    },
    CriticalPackage {
        name: "luna-greeter",
        reason: "the login screen",
    },
    CriticalPackage {
        name: "greetd",
        reason: "the login manager",
    },
    CriticalPackage {
        name: "wayland",
        reason: "the display server",
    },
];

pub fn critical_reason(name: &str) -> Option<&'static str> {
    CRITICAL_PACKAGES
        .iter()
        .find(|package| package.name == name)
        .map(|package| package.reason)
}

/// Środowisko graficzne, które można dołożyć do obrazu.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DesktopOption {
    pub id: &'static str,
    pub label: &'static str,
    /// Pakiety dokładane do planu przy wyborze tego środowiska.
    pub packages: &'static [&'static str],
}

pub const DESKTOP_OPTIONS: &[DesktopOption] = &[
    DesktopOption {
        id: "luna",
        label: "Luna",
        packages: &[],
    },
    DesktopOption {
        id: "kde",
        label: "KDE Plasma",
        packages: &["kde-plasma"],
    },
    DesktopOption {
        id: "xfce",
        label: "Xfce",
        packages: &["xfce4", "pagan-xfce-look", "pagan-xfce-panel-layout"],
    },
];

pub fn desktop_option(id: &str) -> Option<&'static DesktopOption> {
    DESKTOP_OPTIONS.iter().find(|option| option.id == id)
}

fn default_desktop() -> String {
    "luna".to_owned()
}

pub fn desktop_label(id: &str) -> &'static str {
    desktop_option(id)
        .map(|option| option.label)
        .unwrap_or("Custom")
}

/// Tożsamość tworzonej dystrybucji.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Identity {
    pub name: String,
    pub id: String,
    pub version: String,
    pub version_id: String,
    pub pretty_name: String,
    pub homepage: String,
    pub logo: String,
    pub hostname: String,
    pub locale: String,
    pub timezone: String,
    pub keyboard_layout: String,
    pub keyboard_variant: String,
    pub keyboard_model: String,
    pub live_user: String,
    pub live_full_name: String,
    pub live_sudo: bool,
}

impl Default for Identity {
    fn default() -> Self {
        Self {
            name: "PaganOS Luna".to_owned(),
            id: "luna".to_owned(),
            version: "1.0".to_owned(),
            version_id: "1.0".to_owned(),
            pretty_name: "PaganOS Luna 1.0".to_owned(),
            homepage: "https://paganlinux.eu".to_owned(),
            logo: "paganlinux".to_owned(),
            hostname: "luna-live".to_owned(),
            locale: "pl_PL.UTF-8".to_owned(),
            timezone: "Europe/Warsaw".to_owned(),
            keyboard_layout: "pl".to_owned(),
            keyboard_variant: String::new(),
            keyboard_model: "pc105".to_owned(),
            live_user: "luna".to_owned(),
            live_full_name: "Luna Live".to_owned(),
            live_sudo: true,
        }
    }
}

impl Identity {
    /// `NAME VERSION`, jeśli użytkownik nie ustawił własnego `PRETTY_NAME`.
    pub fn derived_pretty_name(&self) -> String {
        let pretty = self.pretty_name.trim();
        if pretty.is_empty() {
            format!("{} {}", self.name.trim(), self.version.trim())
                .trim()
                .to_owned()
        } else {
            pretty.to_owned()
        }
    }
}

/// Odpis oficjalnego klucza repozytorium PaganOS (`/etc/pag/trusted.json`).
pub const PAGAN_STABLE_FINGERPRINT: &str = "157FDE15A424C89FFA9401D4A14CBE52BE0D63F5";

/// Repozytorium PAG. `url` + opcjonalny przypięty fingerprint klucza.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Repository {
    pub id: String,
    pub name: String,
    pub url: String,
    pub fingerprint: String,
    pub builtin: bool,
    /// Dodaj repozytorium także do `/etc/pag/repos.conf` w gotowym ISO.
    pub include_in_system: bool,
}

impl Repository {
    pub fn pagan() -> Self {
        Self {
            id: "pagan".to_owned(),
            name: "PaganOS".to_owned(),
            url: "https://repo.paganlinux.eu/stable".to_owned(),
            // Oficjalny klucz stabilnego repozytorium PaganOS. Systemowy
            // `/etc/pag/trusted.json` może go nadpisać po rotacji klucza.
            fingerprint: PAGAN_STABLE_FINGERPRINT.to_owned(),
            builtin: true,
            include_in_system: true,
        }
    }

    pub fn custom(id: impl Into<String>, name: impl Into<String>, url: impl Into<String>) -> Self {
        Self {
            id: id.into(),
            name: name.into(),
            url: url.into(),
            fingerprint: String::new(),
            builtin: false,
            include_in_system: true,
        }
    }
}

/// Styl/branding przenoszony do ISO.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StyleOptions {
    pub clone_current: bool,
    pub theme_id: String,
    pub wallpaper: String,
    pub logo_path: String,
    /// Nazwa akcentu Luna (`blue`, `purple`, ...).
    pub accent: String,
}

impl Default for StyleOptions {
    fn default() -> Self {
        Self {
            clone_current: true,
            theme_id: String::new(),
            wallpaper: String::new(),
            logo_path: String::new(),
            accent: "purple".to_owned(),
        }
    }
}

/// Parametry budowy ISO.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BuildOptions {
    pub output: String,
    pub volume_label: String,
    pub work_dir: String,
    /// `zstd`, `xz`, `gzip` albo `none`.
    pub compression: String,
    /// Uruchamiaj hooki pakietów w chroot (zaawansowane, wolniejsze).
    pub run_hooks: bool,
    /// Nie usuwaj katalogu roboczego po sukcesie.
    pub keep_workdir: bool,
    /// Pozwól na repozytoria bez poprawnego podpisu GPG (niezalecane).
    pub allow_unsigned_repos: bool,
    /// Zachowaj konta użytkowników z systemu bazowego (zahashowane hasła!).
    pub keep_existing_users: bool,
    /// Opcjonalna binarka instalatora do wbudowania, gdy nie ma jej w bazie.
    #[serde(default)]
    pub installer_bin: String,
    /// Opcjonalny backend instalatora do wbudowania.
    #[serde(default)]
    pub installer_backend: String,
}

impl Default for BuildOptions {
    fn default() -> Self {
        let home = std::env::var("HOME").unwrap_or_else(|_| "/root".to_owned());
        Self {
            output: format!("{home}/luna-custom.iso"),
            volume_label: "LUNA_LIVE".to_owned(),
            work_dir: "/var/tmp/luna-iso".to_owned(),
            compression: "zstd".to_owned(),
            run_hooks: false,
            keep_workdir: false,
            allow_unsigned_repos: false,
            keep_existing_users: false,
            installer_bin: String::new(),
            installer_backend: String::new(),
        }
    }
}

impl BuildOptions {
    pub fn compression_label(&self) -> &str {
        match self.compression.as_str() {
            "xz" => "xz",
            "gzip" => "gzip",
            "none" => "none",
            _ => "zstd",
        }
    }

    pub fn next_compression(&mut self) {
        self.compression = match self.compression.as_str() {
            "zstd" => "xz",
            "xz" => "gzip",
            "gzip" => "none",
            _ => "zstd",
        }
        .to_owned();
    }
}

/// Pełny plan przekazywany backendowi jako JSON.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct IsoPlan {
    pub identity: Identity,
    pub base_source: String,
    pub repositories: Vec<Repository>,
    /// Nazwy dodatkowych pakietów (bez zależności — te dolicza backend).
    pub packages: Vec<String>,
    /// Pakiety z systemu bazowego, których nie kopiujemy do obrazu.
    #[serde(default)]
    pub exclude_packages: Vec<String>,
    /// Docelowe środowisko graficzne (`luna`, `kde`, `xfce`).
    #[serde(default = "default_desktop")]
    pub desktop_environment: String,
    /// Wykryte środowisko systemu, z którego klonujemy styl.
    #[serde(default = "default_desktop")]
    pub source_desktop: String,
    pub style: StyleOptions,
    pub build: BuildOptions,
}

impl Default for IsoPlan {
    fn default() -> Self {
        Self {
            identity: Identity::default(),
            base_source: "/".to_owned(),
            repositories: vec![Repository::pagan()],
            packages: Vec::new(),
            exclude_packages: Vec::new(),
            desktop_environment: default_desktop(),
            source_desktop: default_desktop(),
            style: StyleOptions::default(),
            build: BuildOptions::default(),
        }
    }
}

impl IsoPlan {
    pub fn pretty_name(&self) -> String {
        self.identity.derived_pretty_name()
    }

    /// Posortowana, unikalna lista pakietów.
    pub fn selected_packages(&self) -> Vec<String> {
        let mut names = self.packages.clone();
        names.sort();
        names.dedup();
        names
    }

    pub fn set_selected(&mut self, name: &str, selected: bool) {
        self.packages.retain(|candidate| candidate != name);
        if selected {
            self.packages.push(name.to_owned());
        }
    }

    pub fn is_selected(&self, name: &str) -> bool {
        self.packages.iter().any(|candidate| candidate == name)
    }

    /// Posortowana, unikalna lista wykluczeń.
    pub fn excluded_packages(&self) -> Vec<String> {
        let mut names = self.exclude_packages.clone();
        names.sort();
        names.dedup();
        names
    }

    pub fn set_excluded(&mut self, name: &str, excluded: bool) {
        self.exclude_packages.retain(|candidate| candidate != name);
        if excluded && critical_reason(name).is_none() {
            self.exclude_packages.push(name.to_owned());
        }
    }

    pub fn is_excluded(&self, name: &str) -> bool {
        self.exclude_packages
            .iter()
            .any(|candidate| candidate == name)
    }

    /// Ustawia docelowe środowisko i podmienia przypisane mu pakiety.
    pub fn set_desktop(&mut self, id: &str) {
        let Some(option) = desktop_option(id) else {
            return;
        };
        for candidate in DESKTOP_OPTIONS {
            for package in candidate.packages {
                self.packages.retain(|existing| existing != package);
            }
        }
        for package in option.packages {
            self.packages.push((*package).to_owned());
        }
        self.desktop_environment = option.id.to_owned();
        self.packages.sort();
        self.packages.dedup();
    }

    /// Czy repozytorium o danym URL już istnieje.
    pub fn has_repo(&self, url: &str) -> bool {
        self.repositories
            .iter()
            .any(|repo| repo.url.trim_end_matches('/') == url.trim_end_matches('/'))
    }

    /// JSON przekazywany backendowi (`--plan`).
    pub fn to_backend_json(&self) -> String {
        serde_json::to_string_pretty(self).unwrap_or_else(|_| "{}".to_owned())
    }

    /// Walidacja całego planu. Błędy blokujące uniemożliwiają budowę.
    pub fn validate(&self) -> Vec<Issue> {
        let mut issues = Vec::new();
        let id = &self.identity;

        if id.name.trim().is_empty() {
            issues.push(Issue::at(Field::Name, "Distribution name is required."));
        }
        if !valid_id(&id.id) {
            issues.push(Issue::at(
                Field::Id,
                "ID must be lowercase letters/digits/hyphens (e.g. luna).",
            ));
        }
        if id.version.trim().is_empty() {
            issues.push(Issue::at(Field::Version, "Version is required."));
        }
        if id.version_id.trim().is_empty() {
            issues.push(Issue::at(Field::VersionId, "VERSION_ID is required."));
        }
        if !valid_hostname(&id.hostname) {
            issues.push(Issue::at(
                Field::Hostname,
                "Hostname may contain letters, digits and hyphens.",
            ));
        }
        if !valid_locale(&id.locale) {
            issues.push(Issue::at(
                Field::Locale,
                "Locale must look like pl_PL.UTF-8.",
            ));
        }
        if !valid_path_component(&id.timezone, true) {
            issues.push(Issue::at(Field::Timezone, "Invalid timezone."));
        }
        if !valid_keyboard(&id.keyboard_layout) {
            issues.push(Issue::at(Field::KeyboardLayout, "Invalid keyboard layout."));
        }
        if !id.keyboard_variant.trim().is_empty() && !valid_keyboard(&id.keyboard_variant) {
            issues.push(Issue::at(
                Field::KeyboardVariant,
                "Invalid keyboard variant.",
            ));
        }
        if !valid_keyboard(&id.keyboard_model) {
            issues.push(Issue::at(Field::KeyboardModel, "Invalid keyboard model."));
        }
        if !valid_user(&id.live_user) {
            issues.push(Issue::at(
                Field::LiveUser,
                "Live user must be a valid lowercase login name.",
            ));
        }
        if !id.homepage.trim().is_empty() && !valid_url(&id.homepage) {
            issues.push(Issue::at(
                Field::Homepage,
                "Homepage must be an https:// URL.",
            ));
        }

        if self.repositories.is_empty() {
            issues.push(Issue::blocking("Add at least one package repository."));
        }
        for repo in &self.repositories {
            if !valid_repo_url(&repo.url) {
                issues.push(Issue::at(
                    Field::RepoUrl,
                    format!("Repository {} needs an https:// URL.", repo.name),
                ));
            }
            if repo.id.trim().is_empty() {
                issues.push(Issue::at(Field::RepoName, "Repository name is required."));
            }
        }

        for package in &self.packages {
            if !valid_package_name(package) {
                issues.push(Issue::blocking(format!("Invalid package name: {package}")));
            }
        }

        for package in self.excluded_packages() {
            if !valid_package_name(&package) {
                issues.push(Issue::blocking(format!("Invalid package name: {package}")));
            } else if let Some(reason) = critical_reason(&package) {
                issues.push(Issue::blocking(format!(
                    "Cannot exclude {package}: {reason}."
                )));
            }
        }

        if !self.style.accent.trim().is_empty() && !valid_accent(&self.style.accent) {
            issues.push(Issue::at(
                Field::Accent,
                "Accent must be one of: blue, teal, green, yellow, orange, red, pink, purple, slate.",
            ));
        }
        if !self.style.wallpaper.trim().is_empty()
            && !Path::new(&self.style.wallpaper).is_absolute()
        {
            issues.push(Issue::at(
                Field::Wallpaper,
                "Wallpaper path must be absolute.",
            ));
        }
        if !self.style.logo_path.trim().is_empty()
            && !Path::new(&self.style.logo_path).is_absolute()
        {
            issues.push(Issue::at(Field::LogoPath, "Logo path must be absolute."));
        }

        if self.build.output.trim().is_empty()
            || !self.build.output.to_ascii_lowercase().ends_with(".iso")
        {
            issues.push(Issue::at(Field::Output, "Output file must end with .iso."));
        } else if !Path::new(&self.build.output).is_absolute() {
            issues.push(Issue::at(Field::Output, "Output path must be absolute."));
        }
        if !valid_volume_label(&self.build.volume_label) {
            issues.push(Issue::at(
                Field::VolumeLabel,
                "Volume label: 1–32 characters, A–Z, 0–9, _ or -.",
            ));
        }
        if !Path::new(&self.build.work_dir).is_absolute() {
            issues.push(Issue::at(
                Field::WorkDir,
                "Work directory must be absolute.",
            ));
        }
        if !matches!(
            self.build.compression.as_str(),
            "zstd" | "xz" | "gzip" | "none"
        ) {
            issues.push(Issue::blocking("Unsupported ISO compression."));
        }

        issues
    }

    pub fn blocking_issues(&self) -> Vec<Issue> {
        self.validate()
            .into_iter()
            .filter(|issue| issue.blocking)
            .collect()
    }

    pub fn is_valid(&self) -> bool {
        self.blocking_issues().is_empty()
    }

    /// Czy pole jest poprawne (do podświetlania formularza).
    pub fn field_ok(&self, field: Field) -> bool {
        !self
            .validate()
            .iter()
            .any(|issue| issue.blocking && issue.field == Some(field))
    }
}

pub fn valid_id(value: &str) -> bool {
    let value = value.trim();
    !value.is_empty()
        && value.len() <= 64
        && value
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
        && !value.starts_with('-')
        && !value.ends_with('-')
}

pub fn valid_hostname(value: &str) -> bool {
    let value = value.trim();
    !value.is_empty()
        && value.len() <= 63
        && value.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')
        && !value.starts_with('-')
        && !value.ends_with('-')
}

pub fn valid_locale(value: &str) -> bool {
    let value = value.trim();
    !value.is_empty()
        && value.len() <= 64
        && value
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '.' | '@'))
}

pub fn valid_keyboard(value: &str) -> bool {
    let value = value.trim();
    !value.is_empty()
        && value.len() <= 32
        && value
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-'))
}

pub fn valid_user(value: &str) -> bool {
    let value = value.trim();
    !value.is_empty()
        && value.len() <= 32
        && value
            .chars()
            .next()
            .is_some_and(|c| c.is_ascii_lowercase() || c == '_')
        && value
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || matches!(c, '_' | '-'))
        && !matches!(value, "root" | "daemon" | "bin" | "sys" | "nobody")
}

pub fn valid_package_name(value: &str) -> bool {
    let value = value.trim();
    !value.is_empty()
        && value.len() <= 128
        && value
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '@' | '+' | '.' | '_' | '-'))
        && !value.starts_with('-')
}

pub fn valid_url(value: &str) -> bool {
    let value = value.trim();
    value.starts_with("https://") && value.len() > 8
}

pub fn valid_repo_url(value: &str) -> bool {
    let value = value.trim();
    // Repozytoria PAG wymagają HTTPS; wyjątek: lokalny katalog (dev/test).
    if value.starts_with("file://") {
        return value.len() > 7;
    }
    valid_url(value)
}

pub fn valid_volume_label(value: &str) -> bool {
    let value = value.trim();
    !value.is_empty()
        && value.len() <= 32
        && value
            .chars()
            .all(|c| c.is_ascii_uppercase() || c.is_ascii_digit() || matches!(c, '_' | '-'))
}

pub fn valid_accent(value: &str) -> bool {
    matches!(
        value.trim(),
        "blue" | "teal" | "green" | "yellow" | "orange" | "red" | "pink" | "purple" | "slate"
    )
}

fn valid_path_component(value: &str, allow_slash: bool) -> bool {
    let value = value.trim();
    !value.is_empty()
        && !value.contains("..")
        && value.chars().all(|c| {
            c.is_ascii_alphanumeric()
                || matches!(c, '_' | '-' | '.' | '+')
                || (allow_slash && c == '/')
        })
}

/// Porównanie wersji `a` i `b` (numeryczne fragmenty porównywane liczbowo).
pub fn compare_versions(a: &str, b: &str) -> Ordering {
    let mut ai = a.split(|c: char| !c.is_ascii_alphanumeric());
    let mut bi = b.split(|c: char| !c.is_ascii_alphanumeric());
    loop {
        match (ai.next(), bi.next()) {
            (None, None) => return Ordering::Equal,
            (None, Some(_)) => return Ordering::Less,
            (Some(_), None) => return Ordering::Greater,
            (Some(pa), Some(pb)) => {
                let ord = match (pa.parse::<u64>(), pb.parse::<u64>()) {
                    (Ok(na), Ok(nb)) => na.cmp(&nb),
                    _ => pa.to_ascii_lowercase().cmp(&pb.to_ascii_lowercase()),
                };
                if ord != Ordering::Equal {
                    return ord;
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn valid_plan() -> IsoPlan {
        IsoPlan::default()
    }

    #[test]
    fn default_plan_is_valid() {
        let plan = valid_plan();
        assert!(plan.is_valid(), "{:?}", plan.validate());
        assert_eq!(plan.repositories.len(), 1);
        assert_eq!(plan.pretty_name(), "PaganOS Luna 1.0");
    }

    #[test]
    fn identity_validation_catches_bad_id_and_hostname() {
        let mut plan = valid_plan();
        plan.identity.id = "Luna OS".to_owned();
        plan.identity.hostname = "-bad".to_owned();
        let fields: Vec<Field> = plan
            .validate()
            .into_iter()
            .filter_map(|issue| issue.field)
            .collect();
        assert!(fields.contains(&Field::Id));
        assert!(fields.contains(&Field::Hostname));
    }

    #[test]
    fn repo_url_requires_https_unless_file() {
        let mut plan = valid_plan();
        plan.repositories.push(Repository::custom(
            "local",
            "Local",
            "http://example.invalid/repo",
        ));
        assert!(!plan.is_valid());
        plan.repositories.last_mut().unwrap().url = "https://example.invalid/repo".to_owned();
        assert!(plan.is_valid(), "{:?}", plan.validate());
        plan.repositories.last_mut().unwrap().url = "file:///tmp/repo".to_owned();
        assert!(plan.is_valid(), "{:?}", plan.validate());
    }

    #[test]
    fn volume_label_and_output_are_validated() {
        let mut plan = valid_plan();
        plan.build.output = "relative.iso".to_owned();
        plan.build.volume_label = "lower case".to_owned();
        let fields: Vec<Field> = plan
            .validate()
            .into_iter()
            .filter_map(|issue| issue.field)
            .collect();
        assert!(fields.contains(&Field::Output));
        assert!(fields.contains(&Field::VolumeLabel));
    }

    #[test]
    fn selected_packages_are_sorted_and_deduped() {
        let mut plan = valid_plan();
        plan.packages = vec!["zlib".to_owned(), "firefox".to_owned(), "zlib".to_owned()];
        assert_eq!(plan.selected_packages(), vec!["firefox", "zlib"]);
        plan.set_selected("zlib", false);
        assert!(!plan.is_selected("zlib"));
        assert!(plan.is_selected("firefox"));
    }

    #[test]
    fn backend_json_contains_repositories_and_packages() {
        let mut plan = valid_plan();
        plan.packages.push("firefox".to_owned());
        let json = plan.to_backend_json();
        assert!(json.contains("\"repositories\""));
        assert!(json.contains("https://repo.paganlinux.eu/stable"));
        assert!(json.contains("\"firefox\""));
        let parsed: IsoPlan = serde_json::from_str(&json).unwrap();
        assert_eq!(parsed, plan);
    }

    #[test]
    fn version_comparison_handles_numbers() {
        assert_eq!(compare_versions("7.3.10", "7.3.9"), Ordering::Greater);
        assert_eq!(compare_versions("1.0", "1.0"), Ordering::Equal);
        assert_eq!(compare_versions("1.0rc1", "1.0"), Ordering::Greater);
    }

    #[test]
    fn compression_cycles() {
        let mut build = BuildOptions::default();
        assert_eq!(build.compression_label(), "zstd");
        build.next_compression();
        assert_eq!(build.compression_label(), "xz");
        build.next_compression();
        assert_eq!(build.compression_label(), "gzip");
        build.next_compression();
        assert_eq!(build.compression_label(), "none");
        build.next_compression();
        assert_eq!(build.compression_label(), "zstd");
    }

    #[test]
    fn pagan_repository_is_pinned() {
        let repo = Repository::pagan();
        assert_eq!(repo.fingerprint.len(), 40);
        assert!(repo.fingerprint.chars().all(|ch| ch.is_ascii_hexdigit()));
        assert!(!repo.fingerprint.chars().all(|ch| ch == 'A'));
    }

    #[test]
    fn critical_packages_cannot_be_excluded() {
        let mut plan = valid_plan();
        plan.exclude_packages.push("kernel".to_owned());
        assert!(!plan.is_valid());
        plan.exclude_packages = vec!["bash".to_owned()];
        assert!(plan.is_valid(), "{:?}", plan.validate());
        assert_eq!(plan.excluded_packages(), vec!["bash"]);
    }

    #[test]
    fn desktop_selection_swaps_its_packages() {
        let mut plan = valid_plan();
        plan.set_desktop("xfce");
        assert!(plan.is_selected("xfce4"));
        assert_eq!(plan.desktop_environment, "xfce");
        plan.set_desktop("kde");
        assert!(!plan.is_selected("xfce4"));
        assert!(plan.is_selected("kde-plasma"));
        assert_eq!(plan.desktop_environment, "kde");
    }
}
