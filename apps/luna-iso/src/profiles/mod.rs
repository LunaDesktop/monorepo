//! Profil projektu Luna-ISO (TOML/YAML) — uproszczony do realnego MVP.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::core::{LunaError, Result};
use crate::system::SystemFacts;
use crate::utils::{
    sanitize_component, validate_iso_label, validate_relative_path, validate_simple_name,
};

pub const SCHEMA_VERSION: u32 = 1;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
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
}

impl Default for Identity {
    fn default() -> Self {
        Self {
            name: "Luna Custom".into(),
            id: "luna-custom".into(),
            version: "1.0".into(),
            version_id: "1.0".into(),
            pretty_name: "Luna Custom 1.0".into(),
            homepage: "https://example.invalid".into(),
            logo: "luna".into(),
            hostname: "luna-live".into(),
            locale: "en_US.UTF-8".into(),
            timezone: "UTC".into(),
            keyboard_layout: "us".into(),
            keyboard_variant: String::new(),
            keyboard_model: "pc105".into(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum BuildMode {
    #[default]
    Rebuild,
    Snapshot,
}

impl BuildMode {
    pub fn label(&self) -> &'static str {
        match self {
            Self::Rebuild => "Rebuild (z repozytoriów)",
            Self::Snapshot => "Snapshot (z bieżącego systemu)",
        }
    }

    pub fn key(&self) -> &'static str {
        match self {
            Self::Rebuild => "Rebuild (from repositories)",
            Self::Snapshot => "Snapshot (from current system)",
        }
    }
}

fn default_true() -> bool {
    true
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct RepositoryConfig {
    pub name: String,
    pub url: String,
    #[serde(default = "default_true")]
    pub enabled: bool,
    #[serde(default)]
    pub trusted_fingerprint: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct BaseSystem {
    #[serde(default)]
    pub mode: BuildMode,
    #[serde(default = "default_root")]
    pub source_root: PathBuf,
    #[serde(default)]
    pub package_manager: String,
    #[serde(default)]
    pub repositories: Vec<RepositoryConfig>,
}

fn default_root() -> PathBuf {
    PathBuf::from("/")
}

impl Default for BaseSystem {
    fn default() -> Self {
        Self {
            mode: BuildMode::Rebuild,
            source_root: PathBuf::from("/"),
            package_manager: "pag".into(),
            repositories: Vec::new(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct PackageConfig {
    #[serde(default)]
    pub selected: Vec<String>,
    #[serde(default)]
    pub excluded: Vec<String>,
    #[serde(default = "default_true")]
    pub auto_resolve: bool,
    #[serde(default = "default_true")]
    pub include_live_tools: bool,
}

impl Default for PackageConfig {
    fn default() -> Self {
        Self {
            selected: Vec::new(),
            excluded: Vec::new(),
            auto_resolve: true,
            include_live_tools: true,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum LiveVariant {
    LiveNoInstaller,
    #[default]
    LiveWithInstaller,
    MinimalInstaller,
    Rescue,
}

impl LiveVariant {
    pub fn label(&self) -> &'static str {
        match self {
            Self::LiveNoInstaller => "Live ISO bez instalatora",
            Self::LiveWithInstaller => "Live ISO z instalatorem",
            Self::MinimalInstaller => "Minimalne ISO instalacyjne",
            Self::Rescue => "ISO ratunkowe",
        }
    }

    pub fn key(&self) -> &'static str {
        match self {
            Self::LiveNoInstaller => "Live ISO without installer",
            Self::LiveWithInstaller => "Live ISO with installer",
            Self::MinimalInstaller => "Minimal installation ISO",
            Self::Rescue => "Rescue ISO",
        }
    }

    pub fn all() -> &'static [LiveVariant] {
        &[
            Self::LiveNoInstaller,
            Self::LiveWithInstaller,
            Self::MinimalInstaller,
            Self::Rescue,
        ]
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct LiveConfig {
    #[serde(default = "default_true")]
    pub enabled: bool,
    #[serde(default)]
    pub variant: LiveVariant,
    #[serde(default)]
    pub kernel: Option<String>,
    #[serde(default)]
    pub initramfs: Option<String>,
    #[serde(default = "default_true")]
    pub rebuild_initramfs: bool,
    #[serde(default = "default_true")]
    pub use_uefi: bool,
    #[serde(default)]
    pub use_legacy_bios: bool,
    #[serde(default)]
    pub persistence: bool,
    #[serde(default = "default_true")]
    pub hardware_detect: bool,
    #[serde(default = "default_true")]
    pub autostart_services: bool,
    #[serde(default = "default_live_user")]
    pub live_user: String,
    #[serde(default = "default_live_full_name")]
    pub live_user_full_name: String,
    /// Hasło nie jest zapisywane w profilu.
    #[serde(default, skip_serializing)]
    pub live_password: String,
    #[serde(default = "default_true")]
    pub autologin: bool,
    #[serde(default = "default_resolution")]
    pub resolution: String,
    #[serde(default = "default_timezone")]
    pub timezone: String,
    #[serde(default = "default_locale")]
    pub locale: String,
    #[serde(default = "default_keyboard")]
    pub keyboard_layout: String,
    #[serde(default)]
    pub keyboard_variant: String,
    #[serde(default = "default_live_hostname")]
    pub hostname: String,
    #[serde(default)]
    pub logo: String,
    #[serde(default)]
    pub wallpaper: String,
    #[serde(default)]
    pub extra_kernel_cmdline: String,
}

fn default_live_user() -> String {
    "live".into()
}
fn default_live_full_name() -> String {
    "Live User".into()
}
fn default_resolution() -> String {
    "1920x1080".into()
}
fn default_timezone() -> String {
    "UTC".into()
}
fn default_locale() -> String {
    "en_US.UTF-8".into()
}
fn default_keyboard() -> String {
    "us".into()
}
fn default_live_hostname() -> String {
    "luna-live".into()
}

impl LiveConfig {
    pub fn password_configured(&self) -> bool {
        !self.live_password.trim().is_empty()
    }
}

impl Default for LiveConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            variant: LiveVariant::LiveWithInstaller,
            kernel: None,
            initramfs: None,
            rebuild_initramfs: true,
            use_uefi: true,
            use_legacy_bios: false,
            persistence: false,
            hardware_detect: true,
            autostart_services: true,
            live_user: default_live_user(),
            live_user_full_name: default_live_full_name(),
            live_password: String::new(),
            autologin: true,
            resolution: default_resolution(),
            timezone: default_timezone(),
            locale: default_locale(),
            keyboard_layout: default_keyboard(),
            keyboard_variant: String::new(),
            hostname: default_live_hostname(),
            logo: String::new(),
            wallpaper: String::new(),
            extra_kernel_cmdline: String::new(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct BootloaderConfig {
    #[serde(default = "default_true")]
    pub uefi: bool,
    #[serde(default)]
    pub legacy_bios: bool,
    #[serde(default = "default_timeout")]
    pub timeout_secs: u32,
    #[serde(default)]
    pub default_entry: String,
    #[serde(default)]
    pub kernel_cmdline: String,
    #[serde(default = "default_true")]
    pub safe_graphics_entry: bool,
}

fn default_timeout() -> u32 {
    5
}

impl Default for BootloaderConfig {
    fn default() -> Self {
        Self {
            uefi: true,
            legacy_bios: false,
            timeout_secs: default_timeout(),
            default_entry: "Live".into(),
            kernel_cmdline: String::new(),
            safe_graphics_entry: true,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum SquashfsCompression {
    #[default]
    Xz,
    Gzip,
    Zstd,
    Lz4,
}

impl SquashfsCompression {
    pub fn label(&self) -> &'static str {
        match self {
            Self::Xz => "xz",
            Self::Gzip => "gzip",
            Self::Zstd => "zstd",
            Self::Lz4 => "lz4",
        }
    }

    pub fn all() -> &'static [SquashfsCompression] {
        &[Self::Xz, Self::Gzip, Self::Zstd, Self::Lz4]
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct IsoOutputConfig {
    #[serde(default = "default_iso_filename")]
    pub filename: String,
    #[serde(default = "default_output_dir")]
    pub output_dir: PathBuf,
    #[serde(default = "default_label")]
    pub volume_label: String,
    #[serde(default = "default_version")]
    pub version: String,
    #[serde(default = "default_arch")]
    pub architecture: String,
    #[serde(default)]
    pub compression: SquashfsCompression,
    #[serde(default)]
    pub compression_level: u8,
    #[serde(default = "default_block")]
    pub block_size_kb: u32,
    #[serde(default = "default_true")]
    pub write_checksum: bool,
}

fn default_iso_filename() -> String {
    format!("luna-custom-1.0-{}.iso", std::env::consts::ARCH)
}
fn default_output_dir() -> PathBuf {
    std::env::var_os("HOME")
        .map(|h| PathBuf::from(h).join("luna-iso-output"))
        .unwrap_or_else(|| PathBuf::from("/var/tmp"))
}
fn default_label() -> String {
    "LUNA_ISO".into()
}
fn default_version() -> String {
    "1.0".into()
}
fn default_arch() -> String {
    std::env::consts::ARCH.to_owned()
}
fn default_block() -> u32 {
    1024
}

impl Default for IsoOutputConfig {
    fn default() -> Self {
        Self {
            filename: default_iso_filename(),
            output_dir: default_output_dir(),
            volume_label: default_label(),
            version: default_version(),
            architecture: default_arch(),
            compression: SquashfsCompression::Xz,
            compression_level: 0,
            block_size_kb: default_block(),
            write_checksum: true,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct ExtraFile {
    pub source: PathBuf,
    pub destination: String,
    #[serde(default)]
    pub optional: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct BuildSettings {
    #[serde(default)]
    pub dry_run: bool,
    #[serde(default)]
    pub keep_work_dir: bool,
    #[serde(default = "default_true")]
    pub verify_signatures: bool,
    #[serde(default)]
    pub verbose_logging: bool,
    #[serde(default)]
    pub work_dir: Option<PathBuf>,
}

impl Default for BuildSettings {
    fn default() -> Self {
        Self {
            dry_run: false,
            keep_work_dir: false,
            verify_signatures: true,
            verbose_logging: false,
            work_dir: None,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Profile {
    #[serde(default = "default_schema_version")]
    pub schema_version: u32,
    #[serde(default)]
    pub identity: Identity,
    #[serde(default)]
    pub base: BaseSystem,
    #[serde(default)]
    pub packages: PackageConfig,
    #[serde(default)]
    pub live: LiveConfig,
    #[serde(default)]
    pub bootloader: BootloaderConfig,
    #[serde(default)]
    pub iso: IsoOutputConfig,
    #[serde(default)]
    pub extra_files: Vec<ExtraFile>,
    #[serde(default)]
    pub build: BuildSettings,
}

fn default_schema_version() -> u32 {
    SCHEMA_VERSION
}

impl Default for Profile {
    fn default() -> Self {
        Self {
            schema_version: SCHEMA_VERSION,
            identity: Identity::default(),
            base: BaseSystem::default(),
            packages: PackageConfig::default(),
            live: LiveConfig::default(),
            bootloader: BootloaderConfig::default(),
            iso: IsoOutputConfig::default(),
            extra_files: Vec::new(),
            build: BuildSettings::default(),
        }
    }
}

fn read_locale_conf() -> Option<String> {
    let content = std::fs::read_to_string("/etc/locale.conf").ok()?;
    for line in content.lines() {
        if let Some(value) = line.trim().strip_prefix("LANG=") {
            let value = value.trim().trim_matches('"').trim_matches('\'');
            if !value.is_empty() {
                return Some(value.to_owned());
            }
        }
    }
    None
}

fn read_keymap_conf() -> Option<String> {
    let content = std::fs::read_to_string("/etc/vconsole.conf").ok()?;
    for line in content.lines() {
        if let Some(value) = line.trim().strip_prefix("KEYMAP=") {
            let value = value.trim().trim_matches('"').trim_matches('\'');
            if !value.is_empty() {
                return Some(value.to_owned());
            }
        }
    }
    None
}

fn read_timezone() -> Option<String> {
    let target = std::fs::read_link("/etc/localtime").ok()?;
    let text = target.to_string_lossy();
    let pos = text.find("zoneinfo/")?;
    let zone = &text[pos + "zoneinfo/".len()..];
    if zone.is_empty() || zone.contains("..") {
        None
    } else {
        Some(zone.to_owned())
    }
}

impl Profile {
    pub fn for_system(facts: &SystemFacts) -> Self {
        let mut profile = Self::default();
        let os = &facts.os;
        profile.identity.name = if os.pretty_name.is_empty() {
            "Luna Custom".into()
        } else {
            format!("{} Remix", os.name)
        };
        profile.identity.id = if os.id.is_empty() {
            "luna-custom".into()
        } else {
            format!("{}-custom", os.id)
        };
        profile.identity.version = if os.version_id.is_empty() {
            "1.0".into()
        } else {
            os.version_id.clone()
        };
        profile.identity.version_id = profile.identity.version.clone();
        profile.identity.pretty_name =
            format!("{} {}", profile.identity.name, profile.identity.version);
        profile.identity.homepage = os.home_url.clone().unwrap_or_default();
        profile.identity.logo = os.logo.clone().unwrap_or_else(|| "luna".into());
        profile.identity.hostname = "luna-live".into();
        profile.base.repositories = facts
            .repositories
            .iter()
            .map(|r| RepositoryConfig {
                name: r.name.clone(),
                url: r.url.clone(),
                enabled: r.enabled,
                trusted_fingerprint: r.trusted_fingerprint.clone(),
            })
            .collect();
        profile.base.source_root = facts.root.clone();
        if let Some(pm) = &facts.package_manager {
            profile.base.package_manager = pm.backend_id.clone();
        }
        profile.bootloader.uefi = true;
        profile.bootloader.legacy_bios = true;
        profile.live.use_uefi = true;
        profile.live.use_legacy_bios = true;
        profile.live.hostname = "luna-live".into();
        profile.live.logo = profile.identity.logo.clone();
        profile.iso.architecture = facts.hardware.arch.clone();
        profile.iso.version = profile.identity.version.clone();
        profile.iso.filename = format!(
            "{}-{}-{}.iso",
            profile.identity.id, profile.identity.version, facts.hardware.arch
        );
        if facts.root == Path::new("/") {
            if let Some(locale) = read_locale_conf() {
                profile.identity.locale = locale.clone();
                profile.live.locale = locale;
            }
            if let Some(keyboard) = read_keymap_conf() {
                profile.identity.keyboard_layout = keyboard.clone();
                profile.live.keyboard_layout = keyboard;
            }
            if let Some(timezone) = read_timezone() {
                profile.identity.timezone = timezone.clone();
                profile.live.timezone = timezone;
            }
        }
        profile
    }

    pub fn validate(&self) -> Vec<ProfileIssue> {
        let mut issues = Vec::new();
        macro_rules! block {
            ($field:expr, $key:expr $(, $name:ident = $value:expr)* $(,)?) => {
                issues.push(ProfileIssue {
                    field: $field.to_owned(),
                    message: $key.to_owned(),
                    blocking: true,
                    args: vec![$( (stringify!($name).to_owned(), ($value).to_string()) ),*],
                })
            };
        }

        if self.identity.name.trim().is_empty() {
            block!("identity.name", "Distribution name cannot be empty");
        }
        if self.identity.id.trim().is_empty()
            || !self
                .identity
                .id
                .chars()
                .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-' || c == '_')
        {
            block!(
                "identity.id",
                "Distribution ID may contain only lowercase letters, digits, '-' and '_'"
            );
        }
        if self.identity.version.trim().is_empty() {
            block!("identity.version", "Version cannot be empty");
        }
        if validate_simple_name(&self.live.live_user, "live user").is_err() {
            block!(
                "live.live_user",
                "Invalid live user: {value}",
                value = self.live.live_user
            );
        }
        if validate_simple_name(&self.live.hostname, "hostname").is_err() {
            block!(
                "live.hostname",
                "Invalid hostname: {value}",
                value = self.live.hostname
            );
        }
        if validate_simple_name(&self.live.locale.replace('.', "_"), "locale").is_err() {
            block!(
                "live.locale",
                "Invalid locale: {value}",
                value = self.live.locale
            );
        }
        let timezone = &self.live.timezone;
        if timezone.is_empty()
            || timezone.contains("..")
            || !timezone
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || "/_+-".contains(c))
        {
            block!(
                "live.timezone",
                "Invalid time zone (allowed: letters, digits, '/', '_', '+', '-')"
            );
        }
        if validate_simple_name(&self.live.keyboard_layout, "keyboard layout").is_err() {
            block!(
                "live.keyboard_layout",
                "Invalid keyboard layout: {value}",
                value = self.live.keyboard_layout
            );
        }
        if self.iso.filename.trim().is_empty()
            || self.iso.filename.contains('/')
            || self.iso.filename.contains("..")
        {
            block!("iso.filename", "ISO file name must be a simple file name");
        }
        if validate_iso_label(&self.iso.volume_label).is_err() {
            block!("iso.volume_label", "ISO volume label cannot be empty");
        }
        if self.iso.block_size_kb == 0 || self.iso.block_size_kb > 16 * 1024 {
            block!(
                "iso.block_size_kb",
                "SquashFS block size must be 1..16384 KiB"
            );
        }
        if let Some(work) = &self.build.work_dir {
            if !work.is_absolute() {
                block!("build.work_dir", "Work directory must be absolute");
            }
        }
        if !self.bootloader.uefi
            && !self.bootloader.legacy_bios
            && !self.live.use_uefi
            && !self.live.use_legacy_bios
        {
            block!(
                "bootloader",
                "Choose at least one boot mode: UEFI or Legacy BIOS"
            );
        }
        for extra in &self.extra_files {
            if validate_relative_path(Path::new(&extra.destination)).is_err() {
                block!(
                    "extra_files.destination",
                    "Invalid destination path: {path}",
                    path = extra.destination
                );
            }
            if !extra.source.is_absolute() {
                block!(
                    "extra_files.source",
                    "Source {path} must be an absolute path",
                    path = extra.source.display()
                );
            }
        }
        if self.base.mode == BuildMode::Snapshot && !self.base.source_root.is_dir() {
            block!(
                "base.source_root",
                "Snapshot source directory does not exist: {path}",
                path = self.base.source_root.display()
            );
        }
        issues
    }

    pub fn has_blocking_issues(&self) -> bool {
        self.validate().iter().any(|i| i.blocking)
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ProfileIssue {
    pub field: String,
    /// Klucz katalogu tłumaczeń (albo gotowy tekst awaryjny).
    pub message: String,
    pub blocking: bool,
    #[serde(skip)]
    pub args: Vec<(String, String)>,
}

impl ProfileIssue {
    pub fn localized(&self, i18n: &libluna_i18n::LunaI18n) -> String {
        if self.args.is_empty() {
            return i18n.tr(&self.message).to_owned();
        }
        let refs: Vec<(&str, &str)> = self
            .args
            .iter()
            .map(|(name, value)| (name.as_str(), value.as_str()))
            .collect();
        i18n.tr_args(&self.message, &refs)
    }

    pub fn fallback(&self) -> String {
        let mut out = self.message.clone();
        for (name, value) in &self.args {
            out = out.replace(&format!("{{{name}}}"), value);
        }
        out
    }
}

pub fn save_profile(path: &Path, profile: &Profile) -> Result<()> {
    if let Some(parent) = path.parent() {
        if !parent.as_os_str().is_empty() {
            std::fs::create_dir_all(parent)?;
        }
    }
    let extension = path
        .extension()
        .map(|e| e.to_string_lossy().to_ascii_lowercase())
        .unwrap_or_default();
    let content = if extension == "yaml" || extension == "yml" {
        serde_yaml::to_string(profile)?
    } else {
        toml::to_string_pretty(profile)?
    };
    std::fs::write(path, content)?;
    Ok(())
}

pub fn load_profile(path: &Path) -> Result<Profile> {
    let content = std::fs::read_to_string(path)?;
    let extension = path
        .extension()
        .map(|e| e.to_string_lossy().to_ascii_lowercase())
        .unwrap_or_default();
    if extension == "yaml" || extension == "yml" {
        return Ok(serde_yaml::from_str(&content)?);
    }
    if extension == "toml" {
        return Ok(toml::from_str(&content)?);
    }
    toml::from_str(&content)
        .map_err(LunaError::from)
        .or_else(|_| serde_yaml::from_str(&content).map_err(LunaError::from))
}

#[derive(Debug, Clone)]
pub struct ProfileEntry {
    pub name: String,
    pub path: PathBuf,
}

#[derive(Debug, Clone)]
pub struct ProfileStore {
    dir: PathBuf,
}

impl ProfileStore {
    pub fn new(dir: impl Into<PathBuf>) -> Self {
        Self { dir: dir.into() }
    }

    pub fn default_store() -> Self {
        let base = std::env::var_os("XDG_CONFIG_HOME")
            .map(PathBuf::from)
            .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config")))
            .unwrap_or_else(|| PathBuf::from("/var/tmp"));
        Self::new(base.join("luna-iso/profiles"))
    }

    pub fn dir(&self) -> &Path {
        &self.dir
    }

    pub fn list(&self) -> Vec<ProfileEntry> {
        let mut entries = Vec::new();
        let Ok(read_dir) = std::fs::read_dir(&self.dir) else {
            return entries;
        };
        for entry in read_dir.filter_map(std::result::Result::ok) {
            let path = entry.path();
            let ext = path
                .extension()
                .map(|e| e.to_string_lossy().to_ascii_lowercase())
                .unwrap_or_default();
            if !path.is_file() || (ext != "toml" && ext != "yaml" && ext != "yml") {
                continue;
            }
            if let Some(stem) = path.file_stem() {
                entries.push(ProfileEntry {
                    name: stem.to_string_lossy().into_owned(),
                    path,
                });
            }
        }
        entries.sort_by(|a, b| a.name.cmp(&b.name));
        entries
    }

    pub fn save_named(&self, name: &str, profile: &Profile, yaml: bool) -> Result<PathBuf> {
        let name = sanitize_component(name)?;
        std::fs::create_dir_all(&self.dir)?;
        let filename = if yaml {
            format!("{name}.yaml")
        } else {
            format!("{name}.toml")
        };
        let path = self.dir.join(filename);
        save_profile(&path, profile)?;
        Ok(path)
    }

    pub fn load_named(&self, name: &str) -> Result<Profile> {
        let name = sanitize_component(name)?;
        for ext in ["toml", "yaml", "yml"] {
            let path = self.dir.join(format!("{name}.{ext}"));
            if path.is_file() {
                return load_profile(&path);
            }
        }
        Err(LunaError::NotFound(format!("profil {name}")))
    }

    pub fn duplicate(&self, name: &str, new_name: &str, yaml: bool) -> Result<PathBuf> {
        let profile = self.load_named(name)?;
        self.save_named(new_name, &profile, yaml)
    }

    pub fn export(&self, name: &str, destination: &Path) -> Result<()> {
        let profile = self.load_named(name)?;
        save_profile(destination, &profile)
    }

    pub fn import(&self, source: &Path, new_name: &str, yaml: bool) -> Result<PathBuf> {
        let profile = load_profile(source)?;
        self.save_named(new_name, &profile, yaml)
    }

    pub fn delete(&self, name: &str) -> Result<()> {
        let name = sanitize_component(name)?;
        for ext in ["toml", "yaml", "yml"] {
            let path = self.dir.join(format!("{name}.{ext}"));
            if path.is_file() {
                std::fs::remove_file(path)?;
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn profile_roundtrips_toml_and_yaml() {
        let dir = tempfile::tempdir().unwrap();
        let mut profile = Profile::default();
        profile.identity.name = "Test Distro".into();
        profile.live.live_password = "secret".into();
        profile.packages.selected = vec!["bash".into(), "kernel".into()];

        let toml_path = dir.path().join("test.toml");
        save_profile(&toml_path, &profile).unwrap();
        let loaded = load_profile(&toml_path).unwrap();
        assert_eq!(loaded.identity.name, "Test Distro");
        assert!(loaded.live.live_password.is_empty());
        assert_eq!(loaded.packages.selected.len(), 2);

        let yaml_path = dir.path().join("test.yaml");
        save_profile(&yaml_path, &profile).unwrap();
        let loaded_yaml = load_profile(&yaml_path).unwrap();
        assert_eq!(loaded_yaml.identity.name, "Test Distro");
    }

    #[test]
    fn store_lists_duplicates_and_imports() {
        let dir = tempfile::tempdir().unwrap();
        let store = ProfileStore::new(dir.path().join("profiles"));
        let profile = Profile::default();
        store.save_named("base", &profile, false).unwrap();
        store.duplicate("base", "copy", true).unwrap();
        let names: Vec<_> = store.list().into_iter().map(|e| e.name).collect();
        assert_eq!(names, vec!["base".to_string(), "copy".to_string()]);
        let exported = dir.path().join("export.yaml");
        store.export("copy", &exported).unwrap();
        store.import(&exported, "imported", false).unwrap();
        assert!(store.load_named("imported").is_ok());
        store.delete("base").unwrap();
        assert!(store.load_named("base").is_err());
    }

    #[test]
    fn rejects_path_traversal_profile_name() {
        let dir = tempfile::tempdir().unwrap();
        let store = ProfileStore::new(dir.path());
        assert!(
            store
                .save_named("../evil", &Profile::default(), false)
                .is_err()
        );
    }

    #[test]
    fn validates_profile_fields() {
        let mut profile = Profile::default();
        profile.identity.id = "Bad ID".into();
        profile.live.live_user = "bad user".into();
        profile.live.timezone = "Europe/Warsaw".into();
        profile.iso.filename = "../escape.iso".into();
        let issues = profile.validate();
        assert!(
            issues
                .iter()
                .any(|i| i.field == "identity.id" && i.blocking)
        );
        assert!(issues.iter().any(|i| i.field == "live.live_user"));
        assert!(!issues.iter().any(|i| i.field == "live.timezone"));
        assert!(issues.iter().any(|i| i.field == "iso.filename"));
        profile.live.timezone = "../etc/passwd".into();
        assert!(
            profile
                .validate()
                .iter()
                .any(|i| i.field == "live.timezone")
        );
    }
}
