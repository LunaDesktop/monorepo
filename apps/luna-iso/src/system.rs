//! Wykrywanie systemu bazowego, pakietów, narzędzi i stylu.
//!
//! Wszystko tutaj jest tylko do odczytu — aplikacja nie potrzebuje roota, żeby
//! pokazać, z czego powstanie ISO. Backend dostaje gotowy plan i wykonuje pracę.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use serde::Deserialize;

use crate::model::{compare_versions, Identity, IsoPlan, Repository, StyleOptions};

/// Pakiet zainstalowany w systemie bazowym (z bazy PAG).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InstalledPackage {
    pub name: String,
    pub version: String,
    pub description: String,
    pub size_bytes: u64,
}

/// Pakiet widoczny w katalogu (repo PAG albo system bazowy).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CatalogPackage {
    pub name: String,
    pub version: String,
    pub description: String,
    pub size_bytes: u64,
    pub depends: Vec<String>,
    pub provides: Vec<String>,
    pub installed_version: Option<String>,
    pub from_system: bool,
}

impl CatalogPackage {
    pub fn is_installed(&self) -> bool {
        self.installed_version.is_some() || self.from_system
    }

    pub fn matches(&self, query: &str) -> bool {
        let query = query.trim().to_ascii_lowercase();
        if query.is_empty() {
            return true;
        }
        self.name.to_ascii_lowercase().contains(&query)
            || self.description.to_ascii_lowercase().contains(&query)
    }

    pub fn size_label(&self) -> String {
        format_size(self.size_bytes)
    }
}

/// Narzędzie/plik wymagany do zbudowania bootowalnego ISO.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CriticalTool {
    pub label: String,
    pub detail: String,
    pub ok: bool,
    pub required: bool,
}

impl CriticalTool {
    fn new(label: impl Into<String>, detail: impl Into<String>, ok: bool, required: bool) -> Self {
        Self {
            label: label.into(),
            detail: detail.into(),
            ok,
            required,
        }
    }
}

/// Wykryte środowisko graficzne systemu bazowego.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DesktopInfo {
    /// `luna`, `kde`, `xfce`, `gnome` albo `unknown`.
    pub id: String,
    pub name: String,
}

impl DesktopInfo {
    fn luna() -> Self {
        Self {
            id: "luna".to_owned(),
            name: "Luna".to_owned(),
        }
    }
}

/// Wszystko, co aplikacja wie o systemie bazowym.
#[derive(Debug, Clone)]
pub struct SystemFacts {
    pub os_name: String,
    pub os_version: String,
    pub os_id: String,
    pub os_pretty: String,
    pub os_homepage: String,
    pub os_logo: String,
    pub live: bool,
    pub live_reason: String,
    pub base_source: PathBuf,
    pub installed: BTreeMap<String, InstalledPackage>,
    pub catalog: Vec<CatalogPackage>,
    pub tools: Vec<CriticalTool>,
    pub themes: Vec<(String, String)>,
    pub current_theme: String,
    pub current_accent: String,
    pub current_wallpaper: String,
    pub current_locale: String,
    pub current_timezone: String,
    pub keyboard_layout: String,
    pub keyboard_variant: String,
    pub keyboard_model: String,
    pub desktop: DesktopInfo,
}

impl SystemFacts {
    /// Wykrywa system i buduje listę narzędzi.
    pub fn detect() -> Self {
        let release = Release::load();
        let installed = load_installed();
        let catalog = load_catalog(&installed);
        let base_source = base_source_root();
        let (live, live_reason) = detect_live();
        let tools = detect_tools(&base_source);
        let themes: Vec<(String, String)> = libluna_core::theme_file::available()
            .into_iter()
            .map(|theme| (theme.id, theme.name))
            .collect();
        let settings = libluna_core::ThemeSettings::load();
        let desktop = detect_desktop(&installed);

        Self {
            os_name: release.name.clone(),
            os_version: release.version.clone(),
            os_id: release.id.clone(),
            os_pretty: release.pretty_name.clone(),
            os_homepage: release.homepage.clone(),
            os_logo: release.logo.clone(),
            live,
            live_reason,
            base_source,
            installed,
            catalog,
            tools,
            themes,
            current_theme: settings.style().unwrap_or("").to_owned(),
            current_accent: settings.accent().name().to_owned(),
            current_wallpaper: libluna_render::wallpaper::configured_path()
                .filter(|path| path.is_file())
                .map(|path| path.display().to_string())
                .unwrap_or_default(),
            current_locale: read_locale(),
            current_timezone: read_timezone(),
            keyboard_layout: keyboard("XKBLAYOUT").unwrap_or_else(|| "us".to_owned()),
            keyboard_variant: keyboard("XKBVARIANT").unwrap_or_default(),
            keyboard_model: keyboard("XKBMODEL").unwrap_or_else(|| "pc105".to_owned()),
            desktop,
        }
    }

    pub fn required_ok(&self) -> bool {
        self.tools
            .iter()
            .filter(|tool| tool.required)
            .all(|tool| tool.ok)
    }

    pub fn required_missing(&self) -> Vec<&CriticalTool> {
        self.tools
            .iter()
            .filter(|tool| tool.required && !tool.ok)
            .collect()
    }

    pub fn installed_count(&self) -> usize {
        self.installed.len()
    }

    /// Ścieżka do logo systemu (do sklonowania w ISO).
    pub fn logo_path(&self) -> String {
        detect_logo_path(&self.os_logo)
    }

    /// Pusty zestaw faktów — używany w testach i renderze bez dostępu do systemu.
    pub fn empty() -> Self {
        Self {
            os_name: "PaganOS Luna".to_owned(),
            os_version: "1.0".to_owned(),
            os_id: "luna".to_owned(),
            os_pretty: "PaganOS Luna 1.0".to_owned(),
            os_homepage: "https://paganlinux.eu".to_owned(),
            os_logo: "paganlinux".to_owned(),
            live: false,
            live_reason: "test".to_owned(),
            base_source: PathBuf::from("/"),
            installed: BTreeMap::new(),
            catalog: Vec::new(),
            tools: Vec::new(),
            themes: Vec::new(),
            current_theme: String::new(),
            current_accent: "purple".to_owned(),
            current_wallpaper: String::new(),
            current_locale: "pl_PL.UTF-8".to_owned(),
            current_timezone: "Europe/Warsaw".to_owned(),
            keyboard_layout: "pl".to_owned(),
            keyboard_variant: String::new(),
            keyboard_model: "pc105".to_owned(),
            desktop: DesktopInfo::luna(),
        }
    }

    pub fn catalog_count(&self) -> usize {
        self.catalog.len()
    }

    /// Domyślny plan wypełniony danymi z bieżącego systemu.
    pub fn default_plan(&self) -> IsoPlan {
        let mut plan = IsoPlan::default();
        let mut identity = Identity::default();
        identity.name = self.os_name.clone();
        identity.id = if self.os_id.is_empty() {
            "luna".to_owned()
        } else {
            self.os_id.clone()
        };
        identity.version = if self.os_version.is_empty() {
            "1.0".to_owned()
        } else {
            self.os_version.clone()
        };
        identity.version_id = identity.version.clone();
        identity.pretty_name = if self.os_pretty.is_empty() {
            identity.derived_pretty_name()
        } else {
            self.os_pretty.clone()
        };
        identity.homepage = self.os_homepage.clone();
        identity.logo = self.os_logo.clone();
        identity.locale = self.current_locale.clone();
        identity.timezone = self.current_timezone.clone();
        identity.keyboard_layout = self.keyboard_layout.clone();
        identity.keyboard_variant = self.keyboard_variant.clone();
        identity.keyboard_model = self.keyboard_model.clone();
        if let Some((user, full_name)) = current_user() {
            identity.live_user = user;
            if !full_name.is_empty() {
                identity.live_full_name = full_name;
            }
        }
        plan.identity = identity;
        plan.base_source = self.base_source.display().to_string();
        plan.source_desktop = self.desktop.id.clone();
        plan.desktop_environment = self.desktop.id.clone();
        plan.repositories = load_repositories();
        plan.style = StyleOptions {
            clone_current: true,
            theme_id: self.current_theme.clone(),
            wallpaper: self.current_wallpaper.clone(),
            logo_path: detect_logo_path(&self.os_logo),
            accent: if self.current_accent.is_empty() {
                "blue".to_owned()
            } else {
                self.current_accent.clone()
            },
        };
        plan.build.installer_bin = detect_installer_bin()
            .map(|path| path.display().to_string())
            .unwrap_or_default();
        plan.build.installer_backend = detect_installer_backend()
            .map(|path| path.display().to_string())
            .unwrap_or_default();
        plan
    }
}

/// Wartości z `/etc/os-release`.
#[derive(Debug, Clone, Default)]
struct Release {
    name: String,
    version: String,
    id: String,
    pretty_name: String,
    homepage: String,
    logo: String,
}

impl Release {
    fn load() -> Self {
        let text = std::fs::read_to_string("/etc/os-release").unwrap_or_default();
        let pairs = parse_pairs(&text);
        let get = |key: &str| {
            pairs
                .iter()
                .rev()
                .find(|(candidate, _)| candidate == key)
                .map(|(_, value)| value.clone())
                .unwrap_or_default()
        };
        Self {
            name: get("NAME"),
            version: get("VERSION"),
            id: get("ID"),
            pretty_name: get("PRETTY_NAME"),
            homepage: get("HOME_URL"),
            logo: get("LOGO"),
        }
    }
}

fn parse_pairs(text: &str) -> Vec<(String, String)> {
    text.lines()
        .filter_map(|line| {
            let line = line.trim();
            if line.is_empty() || line.starts_with('#') {
                return None;
            }
            let (key, value) = line.split_once('=')?;
            let value = value.trim().trim_matches('"').trim_matches('\'').trim();
            Some((key.trim().to_owned(), value.to_owned()))
        })
        .collect()
}

#[derive(Debug, Deserialize)]
struct InstalledEntry {
    #[serde(default)]
    version: String,
    #[serde(default)]
    description: String,
    #[serde(default)]
    size_bytes: u64,
}

fn load_installed() -> BTreeMap<String, InstalledPackage> {
    let text = std::fs::read_to_string("/var/lib/pag/installed.json").unwrap_or_default();
    let Ok(entries) = serde_json::from_str::<BTreeMap<String, InstalledEntry>>(&text) else {
        return BTreeMap::new();
    };
    entries
        .into_iter()
        .map(|(name, entry)| {
            (
                name.clone(),
                InstalledPackage {
                    name,
                    version: entry.version,
                    description: entry.description,
                    size_bytes: entry.size_bytes,
                },
            )
        })
        .collect()
}

#[derive(Debug, Deserialize)]
struct RepoIndex {
    #[serde(default)]
    packages: Vec<RepoPackage>,
}

#[derive(Debug, Deserialize)]
struct RepoPackage {
    #[serde(default)]
    name: String,
    #[serde(default)]
    version: String,
    #[serde(default)]
    release: String,
    #[serde(default)]
    description: String,
    #[serde(default)]
    size: u64,
    #[serde(default)]
    depends: Vec<String>,
    #[serde(default)]
    provides: Vec<String>,
}

/// Scala wszystkie indeksy z cache PAG i dokłada pakiety systemowe.
fn load_catalog(installed: &BTreeMap<String, InstalledPackage>) -> Vec<CatalogPackage> {
    let mut packages: BTreeMap<String, CatalogPackage> = BTreeMap::new();
    let cache = Path::new("/var/cache/pag/repos");
    if let Ok(entries) = std::fs::read_dir(cache) {
        let mut files: Vec<PathBuf> = entries
            .flatten()
            .map(|entry| entry.path())
            .filter(|path| path.extension().and_then(|ext| ext.to_str()) == Some("json"))
            .collect();
        files.sort();
        for file in files {
            let Ok(text) = std::fs::read_to_string(&file) else {
                continue;
            };
            let Ok(index) = serde_json::from_str::<RepoIndex>(&text) else {
                continue;
            };
            for pkg in index.packages {
                if pkg.name.is_empty() {
                    continue;
                }
                let version = if pkg.release.is_empty() {
                    pkg.version.clone()
                } else {
                    format!("{}-{}", pkg.version, pkg.release)
                };
                let installed_version = installed.get(&pkg.name).map(|entry| entry.version.clone());
                let candidate = CatalogPackage {
                    name: pkg.name.clone(),
                    version: version.clone(),
                    description: pkg.description,
                    size_bytes: pkg.size,
                    depends: pkg.depends,
                    provides: pkg.provides,
                    installed_version: installed_version.clone(),
                    from_system: false,
                };
                match packages.get(&pkg.name) {
                    Some(existing) if compare_versions(&existing.version, &version).is_ge() => {}
                    _ => {
                        packages.insert(pkg.name, candidate);
                    }
                }
            }
        }
    }

    // Pakiety zainstalowane, których nie ma w cache repo — pokaż jako systemowe.
    for pkg in installed.values() {
        if !packages.contains_key(&pkg.name) {
            packages.insert(
                pkg.name.clone(),
                CatalogPackage {
                    name: pkg.name.clone(),
                    version: pkg.version.clone(),
                    description: pkg.description.clone(),
                    size_bytes: pkg.size_bytes,
                    depends: Vec::new(),
                    provides: Vec::new(),
                    installed_version: Some(pkg.version.clone()),
                    from_system: true,
                },
            );
        }
    }

    let mut list: Vec<CatalogPackage> = packages.into_values().collect();
    list.sort_by(|a, b| a.name.cmp(&b.name));
    list
}

fn detect_live() -> (bool, String) {
    let override_value = std::env::var("LUNA_LIVE").ok();
    if let Some(value) = override_value {
        let value = value.trim().to_ascii_lowercase();
        if matches!(value.as_str(), "1" | "true" | "yes" | "live") {
            return (true, "forced by LUNA_LIVE".to_owned());
        }
        if matches!(value.as_str(), "0" | "false" | "no" | "installed") {
            return (false, "disabled by LUNA_LIVE".to_owned());
        }
    }
    for marker in [
        "/run/live/medium",
        "/lib/live/mount/medium",
        "/run/live/rootfs",
        "/run/initramfs/live",
        "/cdrom/casper/filesystem.squashfs",
        "/etc/luna/live",
    ] {
        if Path::new(marker).exists() {
            return (true, format!("live marker: {marker}"));
        }
    }
    let cmdline = std::fs::read_to_string("/proc/cmdline").unwrap_or_default();
    for token in ["boot=live", "casper", "rd.live.image", "live-media="] {
        if cmdline.split_whitespace().any(|arg| arg.contains(token)) {
            return (true, format!("kernel parameter: {token}"));
        }
    }
    (false, "no live markers".to_owned())
}

fn base_source_root() -> PathBuf {
    if let Some(value) = std::env::var_os("LUNA_ISO_SOURCE") {
        let path = PathBuf::from(value);
        if path.is_dir() {
            return path;
        }
    }
    for candidate in [
        "/run/live/rootfs",
        "/lib/live/mount/rootfs",
        "/run/initramfs/live/rootfs",
        "/live/rootfs",
    ] {
        let path = PathBuf::from(candidate);
        if path.is_dir() {
            return path;
        }
    }
    PathBuf::from("/")
}

fn detect_tools(base: &Path) -> Vec<CriticalTool> {
    let kernel = newest_kernel(base);
    let initramfs = find_any(base, &["initramfs-", "initrd.img-"]);
    let installer = detect_installer_bin();
    let backend = detect_installer_backend();
    let session = first_file(&[
        "/usr/bin/luna-session",
        "/usr/local/bin/luna-session",
        "/usr/bin/selene",
    ]);

    vec![
        CriticalTool::new(
            "Kernel",
            kernel
                .as_ref()
                .map(|path| path.display().to_string())
                .unwrap_or_else(|| "no /boot/vmlinuz-*".to_owned()),
            kernel.is_some(),
            true,
        ),
        CriticalTool::new(
            "Initramfs",
            initramfs
                .as_ref()
                .map(|path| path.display().to_string())
                .unwrap_or_else(|| "no /boot/initramfs-*.img".to_owned()),
            initramfs.is_some(),
            true,
        ),
        CriticalTool::new(
            "luna-installer",
            installer
                .as_ref()
                .map(|path| path.display().to_string())
                .unwrap_or_else(|| "not installed".to_owned()),
            installer.is_some(),
            true,
        ),
        CriticalTool::new(
            "Install backend",
            backend
                .as_ref()
                .map(|path| path.display().to_string())
                .unwrap_or_else(|| "not found".to_owned()),
            backend.is_some(),
            true,
        ),
        CriticalTool::new(
            "Luna session",
            session
                .as_ref()
                .map(|path| path.display().to_string())
                .unwrap_or_else(|| "not installed".to_owned()),
            session.is_some(),
            false,
        ),
        command_tool("pag", true),
        command_tool("dracut", true),
        command_tool("mksquashfs", true),
        command_tool("grub-mkrescue", true),
        command_tool("xorriso", true),
        command_tool("mtools", true),
        command_tool("rsync", true),
        command_tool("tar", true),
        command_tool("chroot", true),
        command_tool("gpg", false),
    ]
}

fn command_tool(name: &str, required: bool) -> CriticalTool {
    let path = in_path(name);
    CriticalTool::new(
        name,
        path.as_ref()
            .map(|path| path.display().to_string())
            .unwrap_or_else(|| "not in PATH".to_owned()),
        path.is_some(),
        required,
    )
}

fn in_path(name: &str) -> Option<PathBuf> {
    let path = std::env::var_os("PATH")?;
    std::env::split_paths(&path)
        .map(|dir| dir.join(name))
        .find(|candidate| candidate.is_file())
}

/// Binarka instalatora: systemowa albo z drzewa źródeł (dev).
pub fn detect_installer_bin() -> Option<PathBuf> {
    let mut candidates = vec![
        PathBuf::from("/usr/bin/luna-installer"),
        PathBuf::from("/usr/local/bin/luna-installer"),
        PathBuf::from("/bin/luna-installer"),
    ];
    if let Some(home) = std::env::var_os("HOME") {
        candidates.push(PathBuf::from(home).join(".local/bin/luna-installer"));
    }
    candidates
        .into_iter()
        .find(|path| path.is_file())
        .or_else(|| {
            let root = Path::new(env!("CARGO_MANIFEST_DIR"));
            [
                root.join("../../target/release/luna-installer"),
                root.join("../../target/debug/luna-installer"),
                root.join("../luna-installer/target/release/luna-installer"),
                root.join("../luna-installer/target/debug/luna-installer"),
            ]
            .into_iter()
            .find(|path| path.is_file())
        })
}

/// Backend instalatora: systemowy, użytkownika albo z drzewa źródeł (dev).
pub fn detect_installer_backend() -> Option<PathBuf> {
    let mut candidates = vec![
        PathBuf::from("/usr/libexec/luna/luna-install-backend"),
        PathBuf::from("/usr/lib/luna/luna-install-backend"),
        PathBuf::from("/usr/local/libexec/luna/luna-install-backend"),
    ];
    if let Some(home) = std::env::var_os("HOME") {
        candidates.push(PathBuf::from(home).join(".local/libexec/luna/luna-install-backend"));
    }
    candidates
        .into_iter()
        .find(|path| path.is_file())
        .or_else(|| {
            let dev = Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../luna-installer/data/luna-install-backend");
            dev.is_file().then_some(dev)
        })
}

fn first_file(candidates: &[&str]) -> Option<PathBuf> {
    candidates
        .iter()
        .map(PathBuf::from)
        .find(|path| path.is_file())
}

fn newest_kernel(base: &Path) -> Option<PathBuf> {
    let dir = base.join("boot");
    let mut kernels: Vec<PathBuf> = std::fs::read_dir(&dir)
        .ok()?
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| {
            path.file_name()
                .and_then(|name| name.to_str())
                .is_some_and(|name| name.starts_with("vmlinuz-") && name != "vmlinuz-linux")
        })
        .collect();
    kernels.sort();
    if kernels.is_empty() {
        for fallback in ["vmlinuz-linux", "vmlinuz"] {
            let path = dir.join(fallback);
            if path.is_file() {
                return Some(path);
            }
        }
    }
    kernels.pop()
}

fn find_any(base: &Path, prefixes: &[&str]) -> Option<PathBuf> {
    let dir = base.join("boot");
    std::fs::read_dir(dir)
        .ok()?
        .flatten()
        .map(|entry| entry.path())
        .find(|path| {
            path.file_name()
                .and_then(|name| name.to_str())
                .is_some_and(|name| prefixes.iter().any(|prefix| name.starts_with(prefix)))
        })
}

fn detect_desktop(installed: &BTreeMap<String, InstalledPackage>) -> DesktopInfo {
    let env = [
        "XDG_CURRENT_DESKTOP",
        "XDG_SESSION_DESKTOP",
        "DESKTOP_SESSION",
    ]
    .iter()
    .filter_map(|key| std::env::var(key).ok())
    .collect::<Vec<_>>()
    .join(":")
    .to_ascii_lowercase();
    let has = |name: &str| installed.contains_key(name);
    let id = if env.contains("kde") || env.contains("plasma") {
        "kde"
    } else if env.contains("xfce") {
        "xfce"
    } else if env.contains("gnome") {
        "gnome"
    } else if env.contains("luna") {
        "luna"
    } else if has("luna") {
        "luna"
    } else if has("kde-plasma") || has("plasma-workspace") {
        "kde"
    } else if has("xfce4") || has("xfce4-session") {
        "xfce"
    } else if has("gnome-shell") {
        "gnome"
    } else {
        "unknown"
    };
    let name = match id {
        "luna" => "Luna",
        "kde" => "KDE Plasma",
        "xfce" => "Xfce",
        "gnome" => "GNOME",
        _ => "Unknown",
    };
    DesktopInfo {
        id: id.to_owned(),
        name: name.to_owned(),
    }
}

/// Login i imię bieżącego użytkownika z `/etc/passwd` (GECOS).
fn current_user() -> Option<(String, String)> {
    let user = std::env::var("USER")
        .or_else(|_| std::env::var("LOGNAME"))
        .ok()
        .filter(|value| !value.trim().is_empty())?;
    let mut login: String = user
        .trim()
        .to_ascii_lowercase()
        .chars()
        .map(|ch| {
            if ch.is_ascii_alphanumeric() || ch == '_' || ch == '-' {
                ch
            } else {
                '-'
            }
        })
        .collect();
    while login.starts_with('-') {
        login.remove(0);
    }
    if login.is_empty() || !login.as_bytes()[0].is_ascii_alphabetic() && login.as_bytes()[0] != b'_'
    {
        login = format!("user-{login}");
    }
    let full_name = std::fs::read_to_string("/etc/passwd")
        .ok()
        .and_then(|text| {
            text.lines().find_map(|line| {
                let fields: Vec<&str> = line.split(':').collect();
                if fields.len() >= 5 && fields[0] == user {
                    Some(fields[4].split(',').next().unwrap_or("").trim().to_owned())
                } else {
                    None
                }
            })
        })
        .unwrap_or_default();
    Some((login, full_name))
}

fn read_locale() -> String {
    if let Ok(text) = std::fs::read_to_string("/etc/locale.conf") {
        for line in text.lines() {
            if let Some(value) = line.trim().strip_prefix("LANG=") {
                let value = value.trim().trim_matches('"').trim_matches('\'');
                if !value.is_empty() {
                    return value.to_owned();
                }
            }
        }
    }
    for key in ["LC_ALL", "LANG"] {
        if let Ok(value) = std::env::var(key) {
            if !value.is_empty() && value != "C" && value != "POSIX" {
                return value;
            }
        }
    }
    "en_US.UTF-8".to_owned()
}

fn read_timezone() -> String {
    if let Ok(value) = std::fs::read_to_string("/etc/timezone") {
        let value = value.trim();
        if !value.is_empty() {
            return value.to_owned();
        }
    }
    if let Ok(link) = std::fs::read_link("/etc/localtime") {
        let text = link.display().to_string();
        if let Some(index) = text.find("zoneinfo/") {
            return text[index + "zoneinfo/".len()..].to_owned();
        }
    }
    "UTC".to_owned()
}

fn keyboard(key: &str) -> Option<String> {
    let text = std::fs::read_to_string("/etc/default/keyboard").ok()?;
    text.lines().find_map(|line| {
        let (candidate, value) = line.split_once('=')?;
        if candidate.trim() != key {
            return None;
        }
        let value = value.trim().trim_matches('"').trim_matches('\'').trim();
        (!value.is_empty()).then(|| value.to_owned())
    })
}

fn detect_logo_path(logo: &str) -> String {
    if logo.trim().is_empty() {
        return String::new();
    }
    for dir in [
        "/usr/share/icons/hicolor/scalable/apps",
        "/usr/share/icons/hicolor/256x256/apps",
        "/usr/share/pixmaps",
    ] {
        for ext in ["svg", "png"] {
            let path = Path::new(dir).join(format!("{logo}.{ext}"));
            if path.is_file() {
                return path.display().to_string();
            }
        }
    }
    String::new()
}

/// Repozytoria z aktywnej konfiguracji PAG; pierwsze (PaganOS) jest wbudowane.
pub fn load_repositories() -> Vec<Repository> {
    let mut urls: Vec<String> = Vec::new();
    if let Ok(text) = std::fs::read_to_string("/etc/pag/repos.conf") {
        urls.extend(parse_repo_lines(&text));
    }
    if let Ok(entries) = std::fs::read_dir("/etc/pag/repos") {
        let mut files: Vec<PathBuf> = entries
            .flatten()
            .map(|entry| entry.path())
            .filter(|path| path.extension().and_then(|ext| ext.to_str()) == Some("conf"))
            .collect();
        files.sort();
        for file in files {
            if let Ok(text) = std::fs::read_to_string(&file) {
                urls.extend(parse_repo_lines(&text));
            }
        }
    }
    urls.retain(|url| url.starts_with("https://") || url.starts_with("file://"));
    urls.dedup();

    let mut repos = Vec::new();
    let trusted = trusted_fingerprints();
    for (index, url) in urls.into_iter().enumerate() {
        let mut repo = if url == "https://repo.paganlinux.eu/stable" {
            Repository::pagan()
        } else {
            let id = format!("repo{}", index + 1);
            let name = url
                .trim_end_matches('/')
                .rsplit('/')
                .next()
                .unwrap_or(&id)
                .to_owned();
            Repository::custom(id, name, url.clone())
        };
        if let Some(fingerprint) = trusted.get(repo.url.trim_end_matches('/')) {
            repo.fingerprint = fingerprint.clone();
        }
        repos.push(repo);
    }
    if repos.is_empty() {
        repos.push(Repository::pagan());
    }
    repos
}

/// Fingerprinty zaufane przez systemowy PAG (`/etc/pag/trusted.json`).
fn trusted_fingerprints() -> BTreeMap<String, String> {
    let mut map = BTreeMap::new();
    let Ok(text) = std::fs::read_to_string("/etc/pag/trusted.json") else {
        return map;
    };
    let Ok(entries) = serde_json::from_str::<BTreeMap<String, String>>(&text) else {
        return map;
    };
    for (url, fingerprint) in entries {
        let fingerprint = fingerprint.trim().to_ascii_uppercase();
        if fingerprint.len() == 40 || fingerprint.len() == 64 {
            map.insert(url.trim_end_matches('/').to_owned(), fingerprint);
        }
    }
    map
}

fn parse_repo_lines(text: &str) -> Vec<String> {
    text.lines()
        .filter_map(|line| {
            let line = line.split('#').next()?.trim();
            if line.is_empty() {
                return None;
            }
            let url = line.split_whitespace().next()?;
            Some(url.trim_end_matches('/').to_owned())
        })
        .collect()
}

pub fn format_size(bytes: u64) -> String {
    const UNITS: [&str; 5] = ["B", "KiB", "MiB", "GiB", "TiB"];
    let mut value = bytes as f64;
    let mut unit = 0;
    while value >= 1024.0 && unit + 1 < UNITS.len() {
        value /= 1024.0;
        unit += 1;
    }
    if unit == 0 {
        format!("{bytes} {}", UNITS[unit])
    } else {
        format!("{value:.1} {}", UNITS[unit])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn os_release_pairs_are_parsed() {
        let pairs = parse_pairs("NAME=\"PaganOS\"\nID=pagan\nHOME_URL=https://example.org\n");
        assert_eq!(pairs[0], ("NAME".to_owned(), "PaganOS".to_owned()));
        assert_eq!(pairs[1], ("ID".to_owned(), "pagan".to_owned()));
    }

    #[test]
    fn repo_lines_ignore_comments_and_fingerprints() {
        let urls = parse_repo_lines(
            "# komentarz\nhttps://repo.example.org/stable deadbeef\n\nfile:///tmp/repo\n",
        );
        assert_eq!(
            urls,
            vec![
                "https://repo.example.org/stable".to_owned(),
                "file:///tmp/repo".to_owned()
            ]
        );
    }

    #[test]
    fn size_labels_are_human_readable() {
        assert_eq!(format_size(0), "0 B");
        assert_eq!(format_size(1536), "1.5 KiB");
        assert_eq!(format_size(2 * 1024 * 1024), "2.0 MiB");
    }

    #[test]
    fn detect_does_not_panic_and_builds_a_plan() {
        let facts = SystemFacts::detect();
        let plan = facts.default_plan();
        assert!(!plan.identity.id.is_empty());
        assert!(!plan.repositories.is_empty());
    }

    #[test]
    fn catalog_matches_name_and_description() {
        let pkg = CatalogPackage {
            name: "firefox".to_owned(),
            version: "100".to_owned(),
            description: "Web browser".to_owned(),
            size_bytes: 1,
            depends: Vec::new(),
            provides: Vec::new(),
            installed_version: None,
            from_system: false,
        };
        assert!(pkg.matches("fire"));
        assert!(pkg.matches("browser"));
        assert!(!pkg.matches("gimp"));
        assert!(!pkg.is_installed());
    }
}
