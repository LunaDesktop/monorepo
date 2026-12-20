//! Interfejs i rejestr detektorów systemu.
//!
//! Dodanie nowej dystrybucji polega na zaimplementowaniu [`DistroDetector`]
//! i zarejestrowaniu go w [`DetectionRegistry`] — wspólna logika bazowa
//! (hardware, narzędzia, pakiety, sesje graficzne) jest współdzielona.

pub mod os_release;

use std::path::{Path, PathBuf};
use std::time::Duration;

use serde::{Deserialize, Serialize};

use crate::core::{LunaError, Result, find_trusted, run_capture};
use crate::security::sensitive_reason;
use crate::system::filesystem::{DiskUsage, ToolStatus, detect_key_mounts, detect_tools};
use crate::system::hardware::{HardwareInfo, detect_hardware};

pub use os_release::{OsRelease, parse_os_release, read_os_release};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct PackageManagerInfo {
    pub backend_id: String,
    pub display_name: String,
    pub version: Option<String>,
    pub available: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct RepositoryInfo {
    pub name: String,
    pub url: String,
    pub enabled: bool,
    pub trusted_fingerprint: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct DesktopSession {
    pub id: String,
    pub name: String,
    pub exec: String,
    pub desktop_names: Vec<String>,
    pub kind: String,
    pub source: String,
    pub environment: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct KernelInfo {
    pub version: String,
    pub vmlinuz: PathBuf,
    pub initramfs: Option<PathBuf>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SystemFacts {
    pub root: PathBuf,
    pub os: OsRelease,
    pub hardware: HardwareInfo,
    pub init_system: Option<String>,
    pub bootloader: Option<String>,
    pub efi: bool,
    pub is_live: bool,
    pub package_manager: Option<PackageManagerInfo>,
    pub repositories: Vec<RepositoryInfo>,
    pub desktop_sessions: Vec<DesktopSession>,
    pub installed_desktop_environments: Vec<String>,
    pub available_desktop_environments: Vec<String>,
    pub active_services: Vec<String>,
    pub kernels: Vec<KernelInfo>,
    pub disk_usage: Vec<DiskUsage>,
    pub tools: Vec<ToolStatus>,
    pub detected_by: String,
}

impl SystemFacts {
    pub fn missing_required_tools(&self) -> Vec<&str> {
        self.tools
            .iter()
            .filter(|t| t.required && !t.available)
            .map(|t| t.name.as_str())
            .collect()
    }

    pub fn tool(&self, name: &str) -> Option<&ToolStatus> {
        self.tools.iter().find(|t| t.name == name)
    }
}

pub struct DetectionContext {
    pub root: PathBuf,
    pub os: OsRelease,
}

/// Interfejs detektora dystrybucji. `matches` decyduje, czy detektor obsługuje
/// daną dystrybucję; `detect` może wzbogacić wynik bazowy.
pub trait DistroDetector: Send + Sync {
    fn id(&self) -> &'static str;

    fn matches(&self, os: &OsRelease) -> bool;

    fn detect(&self, context: &DetectionContext) -> Result<SystemFacts>;
}

/// Rejestr detektorów — pierwszy pasujący wygrywa.
pub struct DetectionRegistry {
    detectors: Vec<Box<dyn DistroDetector>>,
}

pub type DetectorRegistry = DetectionRegistry;

impl Default for DetectionRegistry {
    fn default() -> Self {
        Self::new()
    }
}

impl DetectionRegistry {
    pub fn new() -> Self {
        Self {
            detectors: vec![Box::new(PaganDetector), Box::new(GenericLinuxDetector)],
        }
    }

    pub fn with_detector(mut self, detector: Box<dyn DistroDetector>) -> Self {
        // Niestandardowe detektory mają pierwszeństwo przed generycznym.
        let insert_at = self.detectors.len().saturating_sub(1);
        self.detectors.insert(insert_at, detector);
        self
    }

    pub fn detect(&self, root: &Path) -> Result<SystemFacts> {
        let os = read_os_release(root)?;
        let context = DetectionContext {
            root: root.to_path_buf(),
            os,
        };
        for detector in &self.detectors {
            if detector.matches(&context.os) {
                let mut facts = detector.detect(&context)?;
                facts.detected_by = detector.id().to_owned();
                return Ok(facts);
            }
        }
        Err(LunaError::NotFound(
            "brak detektora pasującego do systemu".into(),
        ))
    }
}

/// Domyślne wykrywanie systemu (rejestr z PaganDetector + GenericLinuxDetector).
pub fn detect_system(root: &Path) -> Result<SystemFacts> {
    DetectionRegistry::new().detect(root)
}

pub struct PaganDetector;

impl DistroDetector for PaganDetector {
    fn id(&self) -> &'static str {
        "pagan"
    }

    fn matches(&self, os: &OsRelease) -> bool {
        os.id.eq_ignore_ascii_case("pagan")
            || os.id_like.iter().any(|v| v.eq_ignore_ascii_case("pagan"))
    }

    fn detect(&self, context: &DetectionContext) -> Result<SystemFacts> {
        let mut facts = collect_base(context)?;
        if facts.package_manager.is_none() {
            facts.package_manager = Some(probe_pag(&context.root));
        }
        facts.available_desktop_environments =
            known_environments_present(&facts.desktop_sessions, &[]);
        facts.install_pag_details();
        Ok(facts)
    }
}

pub struct GenericLinuxDetector;

impl DistroDetector for GenericLinuxDetector {
    fn id(&self) -> &'static str {
        "generic-linux"
    }

    fn matches(&self, _os: &OsRelease) -> bool {
        true
    }

    fn detect(&self, context: &DetectionContext) -> Result<SystemFacts> {
        let mut facts = collect_base(context)?;
        if facts.package_manager.is_none() {
            facts.package_manager = detect_package_manager(&context.root);
        }
        Ok(facts)
    }
}

trait PaganExtras {
    fn install_pag_details(&mut self);
}

impl PaganExtras for SystemFacts {
    fn install_pag_details(&mut self) {
        // Uzupełnianie informacji PAG jest realizowane przez PagBackend
        // w warstwie pakietów; tutaj jedynie upewniamy się, że repozytoria
        // zostały odczytane z konfiguracji PAG.
        if self.repositories.is_empty() {
            self.repositories = read_pag_repositories(&self.root);
        }
    }
}

fn collect_base(context: &DetectionContext) -> Result<SystemFacts> {
    let root = &context.root;
    let hardware = detect_hardware();
    let init_system = detect_init(root);
    let efi = root.join("sys/firmware/efi").exists() || Path::new("/sys/firmware/efi").exists();
    let bootloader = detect_bootloader(root);
    let is_live = root.join("etc/luna/live").exists()
        || root.join("run/initramfs/live").exists()
        || root.join("run/live/medium").exists()
        || std::fs::read_to_string("/proc/cmdline")
            .map(|c| c.contains("boot=live") || c.contains("rd.live.image"))
            .unwrap_or(false);
    let package_manager = detect_package_manager(root);
    let repositories = read_pag_repositories(root);
    let desktop_sessions = scan_desktop_sessions(root);
    let installed_desktop_environments = known_environments_present(&desktop_sessions, &[]);
    let active_services = detect_active_services(root);
    let kernels = detect_kernels(root);
    let disk_usage = detect_key_mounts();
    let tools = detect_tools();

    Ok(SystemFacts {
        root: root.to_path_buf(),
        os: context.os.clone(),
        hardware,
        init_system,
        bootloader,
        efi,
        is_live,
        package_manager,
        repositories,
        desktop_sessions,
        installed_desktop_environments,
        available_desktop_environments: Vec::new(),
        active_services,
        kernels,
        disk_usage,
        tools,
        detected_by: String::new(),
    })
}

fn probe_pag(root: &Path) -> PackageManagerInfo {
    let binary = root.join("usr/bin/pag");
    let available = binary.exists()
        || find_trusted("pag").is_some()
        || root.join("var/lib/pag/installed.json").exists();
    let version = if available {
        run_capture("pag", &["--version"], Duration::from_secs(2))
            .ok()
            .filter(|r| r.success)
            .and_then(|r| {
                r.stdout
                    .lines()
                    .find(|l| l.to_ascii_lowercase().contains("pag"))
                    .map(|l| l.trim().to_owned())
            })
    } else {
        None
    };
    PackageManagerInfo {
        backend_id: "pag".into(),
        display_name: "PAG (Pagan Linux Package Manager)".into(),
        version,
        available,
    }
}

fn detect_package_manager(root: &Path) -> Option<PackageManagerInfo> {
    let pag = probe_pag(root);
    pag.available.then_some(pag)
}

fn detect_init(root: &Path) -> Option<String> {
    if root.join("run/systemd/system").exists() || root.join("usr/lib/systemd/systemd").exists() {
        return Some("systemd".into());
    }
    for (marker, name) in [
        ("sbin/openrc", "openrc"),
        ("sbin/runit", "runit"),
        ("sbin/init", "sysvinit"),
    ] {
        if root.join(marker).exists() {
            return Some(name.into());
        }
    }
    if let Ok(comm) = std::fs::read_to_string("/proc/1/comm") {
        let comm = comm.trim();
        if !comm.is_empty() {
            return Some(comm.to_owned());
        }
    }
    None
}

fn detect_bootloader(root: &Path) -> Option<String> {
    let grub = root.join("boot/grub/grub.cfg").exists()
        || root.join("boot/grub2/grub.cfg").exists()
        || root
            .join("boot/efi/EFI")
            .read_dir()
            .map(|mut d| {
                d.any(|e| {
                    e.ok()
                        .map(|e| {
                            e.path().join("grubx64.efi").exists()
                                || e.path().join("grubaa64.efi").exists()
                        })
                        .unwrap_or(false)
                })
            })
            .unwrap_or(false);
    if grub {
        return Some("grub".into());
    }
    if root.join("boot/limine.conf").exists()
        || root.join("boot/limine/limine.conf").exists()
        || root.join("boot/limine").is_dir()
    {
        return Some("limine".into());
    }
    if root
        .join("boot/efi/EFI/systemd/systemd-bootx64.efi")
        .exists()
        || root.join("boot/loader/loader.conf").exists()
    {
        return Some("systemd-boot".into());
    }
    None
}

pub fn read_pag_repositories(root: &Path) -> Vec<RepositoryInfo> {
    let mut urls: Vec<String> = Vec::new();
    let conf = root.join("etc/pag/repos.conf");
    if let Ok(content) = std::fs::read_to_string(&conf) {
        for line in content.lines() {
            let line = line.trim();
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            if !urls.contains(&line.to_owned()) {
                urls.push(line.to_owned());
            }
        }
    }
    // Drop-iny /etc/pag/repos/*.conf (jedno URL na linię lub URL=...).
    if let Ok(entries) = std::fs::read_dir(root.join("etc/pag/repos")) {
        let mut files: Vec<PathBuf> = entries
            .filter_map(std::result::Result::ok)
            .map(|e| e.path())
            .filter(|p| {
                p.extension().map(|x| x == "conf").unwrap_or(false) || p.extension().is_none()
            })
            .collect();
        files.sort();
        for file in files {
            if let Ok(content) = std::fs::read_to_string(&file) {
                for line in content.lines() {
                    let line = line.trim();
                    if line.is_empty() || line.starts_with('#') || line.starts_with('[') {
                        continue;
                    }
                    let value = line.split_once('=').map(|(_, v)| v.trim()).unwrap_or(line);
                    if value.starts_with("https://")
                        || value.starts_with("http://")
                        || value.starts_with("file://")
                    {
                        if !urls.contains(&value.to_owned()) {
                            urls.push(value.to_owned());
                        }
                    }
                }
            }
        }
    }

    let trusted = root.join("etc/pag/trusted.json");
    let fingerprints: std::collections::BTreeMap<String, String> =
        std::fs::read_to_string(&trusted)
            .ok()
            .and_then(|c| serde_json::from_str(&c).ok())
            .unwrap_or_default();

    urls.into_iter()
        .map(|url| {
            let name = url
                .rsplit('/')
                .find(|s| !s.is_empty())
                .unwrap_or(&url)
                .to_owned();
            RepositoryInfo {
                name,
                trusted_fingerprint: fingerprints.get(&url).cloned(),
                enabled: true,
                url,
            }
        })
        .collect()
}

fn scan_desktop_sessions(root: &Path) -> Vec<DesktopSession> {
    let mut sessions = Vec::new();
    for (kind_dir, kind) in [("wayland-sessions", "wayland"), ("xsessions", "x11")] {
        let dir = root.join("usr/share").join(kind_dir);
        let Ok(entries) = std::fs::read_dir(&dir) else {
            continue;
        };
        let mut files: Vec<PathBuf> = entries
            .filter_map(std::result::Result::ok)
            .map(|e| e.path())
            .filter(|p| p.extension().map(|e| e == "desktop").unwrap_or(false))
            .collect();
        files.sort();
        for file in files {
            let Some(session) = parse_desktop_session(&file, kind) else {
                continue;
            };
            sessions.push(session);
        }
    }
    sessions
}

fn parse_desktop_session(path: &Path, kind: &str) -> Option<DesktopSession> {
    let content = std::fs::read_to_string(path).ok()?;
    let mut name = String::new();
    let mut exec = String::new();
    let mut desktop_names = Vec::new();
    let mut in_desktop_entry = false;
    for line in content.lines() {
        let line = line.trim();
        if line.starts_with('[') {
            in_desktop_entry = line == "[Desktop Entry]";
            continue;
        }
        if !in_desktop_entry {
            continue;
        }
        if let Some((key, value)) = line.split_once('=') {
            let key = key.trim();
            let value = value.trim();
            match key {
                "Name" => name = value.to_owned(),
                "Exec" if exec.is_empty() => exec = value.to_owned(),
                "DesktopNames" => {
                    desktop_names.extend(
                        value
                            .split(';')
                            .map(|s| s.trim().to_owned())
                            .filter(|s| !s.is_empty()),
                    );
                }
                _ => {}
            }
        }
    }
    if exec.is_empty() {
        return None;
    }
    let id = path
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_else(|| "session".into());
    let environment = identify_environment(&id, &name, &exec, &desktop_names);
    Some(DesktopSession {
        id,
        name: if name.is_empty() {
            "Unknown session".into()
        } else {
            name
        },
        exec,
        desktop_names,
        kind: kind.to_owned(),
        source: path.display().to_string(),
        environment,
    })
}

pub fn identify_environment(id: &str, name: &str, exec: &str, desktop_names: &[String]) -> String {
    let haystack = format!(
        "{} {} {} {}",
        id.to_ascii_lowercase(),
        name.to_ascii_lowercase(),
        exec.to_ascii_lowercase(),
        desktop_names.join(" ").to_ascii_lowercase()
    );
    let checks: &[(&[&str], &str)] = &[
        (&["luna", "selene", "luna-session"], "luna"),
        (&["plasma", "kde"], "kde"),
        (&["gnome"], "gnome"),
        (&["xfce", "xfwm4"], "xfce"),
        (&["lxqt"], "lxqt"),
        (&["hyprland"], "hyprland"),
        (&["sway"], "sway"),
        (&["labwc"], "labwc"),
        (&["cinnamon"], "cinnamon"),
        (&["mate"], "mate"),
        (&["i3"], "i3"),
    ];
    for (needles, env_id) in checks {
        if needles.iter().any(|n| haystack.contains(n)) {
            return (*env_id).to_owned();
        }
    }
    id.to_owned()
}

fn known_environments_present(sessions: &[DesktopSession], extra: &[String]) -> Vec<String> {
    let mut result: Vec<String> = Vec::new();
    for session in sessions {
        if session.environment != "unknown"
            && !session.environment.is_empty()
            && !result.contains(&session.environment)
        {
            result.push(session.environment.clone());
        }
    }
    for item in extra {
        if !result.contains(item) {
            result.push(item.clone());
        }
    }
    result.sort();
    result
}

fn detect_active_services(root: &Path) -> Vec<String> {
    if root == Path::new("/") {
        if let Ok(result) = run_capture(
            "systemctl",
            &[
                "list-units",
                "--type=service",
                "--state=running",
                "--no-legend",
                "--no-pager",
                "--plain",
            ],
            Duration::from_secs(2),
        ) {
            if result.success {
                let mut services: Vec<String> = result
                    .stdout
                    .lines()
                    .filter_map(|line| line.split_whitespace().next())
                    .filter(|unit| unit.ends_with(".service"))
                    .map(|unit| unit.trim_start_matches('●').to_owned())
                    .collect();
                services.sort();
                services.dedup();
                if !services.is_empty() {
                    return services;
                }
            }
        }
    }
    // Fallback: odczyt katalogów wants (działa też dla rootfs).
    let mut services = Vec::new();
    for base in [
        root.join("etc/systemd/system/multi-user.target.wants"),
        root.join("etc/systemd/system/graphical.target.wants"),
    ] {
        if let Ok(entries) = std::fs::read_dir(&base) {
            for entry in entries.filter_map(std::result::Result::ok) {
                let name = entry.file_name().to_string_lossy().into_owned();
                if name.ends_with(".service") && !services.contains(&name) {
                    services.push(name);
                }
            }
        }
    }
    services.sort();
    services
}

fn detect_kernels(root: &Path) -> Vec<KernelInfo> {
    let mut kernels: Vec<KernelInfo> = Vec::new();
    let boot = root.join("boot");
    let Ok(entries) = std::fs::read_dir(&boot) else {
        return kernels;
    };
    for entry in entries.filter_map(std::result::Result::ok) {
        let name = entry.file_name().to_string_lossy().into_owned();
        let Some(version) = name
            .strip_prefix("vmlinuz-")
            .or_else(|| name.strip_prefix("vmlinuz-"))
        else {
            continue;
        };
        if version == "linux" {
            continue;
        }
        let vmlinuz = entry.path();
        let initramfs = [
            format!("initramfs-{version}.img"),
            format!("initrd.img-{version}"),
            format!("initramfs-{version}"),
        ]
        .into_iter()
        .map(|n| boot.join(n))
        .find(|p| p.exists());
        if !kernels.iter().any(|k| k.version == version) {
            kernels.push(KernelInfo {
                version: version.to_owned(),
                vmlinuz,
                initramfs,
            });
        }
    }
    kernels.sort_by(|a, b| b.version.cmp(&a.version));
    kernels
}

/// Pomocnik: czy ścieżka (względna w rootfs) wygląda na sekret.
pub fn path_is_sensitive(relative: &Path) -> bool {
    sensitive_reason(relative).is_some()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn generic_detector_works_on_this_host() {
        let facts = detect_system(Path::new("/")).unwrap();
        assert!(!facts.hardware.arch.is_empty());
        assert!(!facts.os.id.is_empty());
        assert!(facts.tools.iter().any(|t| t.name == "xorriso"));
    }

    #[test]
    fn detects_repositories_from_pag_config() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join("etc/pag")).unwrap();
        std::fs::write(
            dir.path().join("etc/pag/repos.conf"),
            "# komentarz\nhttps://repo.example.invalid/stable\n",
        )
        .unwrap();
        let repos = read_pag_repositories(dir.path());
        assert_eq!(repos.len(), 1);
        assert_eq!(repos[0].url, "https://repo.example.invalid/stable");
    }

    #[test]
    fn identifies_environment_from_session() {
        assert_eq!(
            identify_environment("selene", "Luna", "luna-session", &[]),
            "luna"
        );
        assert_eq!(
            identify_environment("plasma", "Plasma", "startplasma-wayland", &[]),
            "kde"
        );
        assert_eq!(
            identify_environment("custom", "Custom", "my-wm", &[]),
            "custom"
        );
    }
}
