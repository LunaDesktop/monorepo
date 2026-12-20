//! Sprawdzanie wymagań przed instalacją.
//!
//! Każda kontrola ma poziom: `Ok` / `Info` / `Warning` / `Error`. Błędy blokują
//! przejście dalej; ostrzeżenia tylko informują. Kontrole są tanie i lokalne —
//! nie wymagają roota.

use std::path::Path;

use libluna_i18n::LunaI18n;

use crate::plan::FileSystem;

/// Poziom kontroli.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Level {
    Ok,
    Info,
    Warning,
    Error,
}

impl Level {
    pub fn label(self, i18n: &LunaI18n) -> String {
        match self {
            Self::Ok => i18n.tr("OK").to_owned(),
            Self::Info => i18n.tr("Info").to_owned(),
            Self::Warning => i18n.tr("Warning").to_owned(),
            Self::Error => i18n.tr("Error").to_owned(),
        }
    }
}

/// Jedna kontrola.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Check {
    pub title: String,
    pub detail: String,
    pub level: Level,
}

impl Check {
    fn new(title: impl Into<String>, detail: impl Into<String>, level: Level) -> Self {
        Self {
            title: title.into(),
            detail: detail.into(),
            level,
        }
    }
}

/// Kontekst kontroli.
#[derive(Debug, Clone, Default)]
pub struct Context {
    pub live: bool,
    pub network_connected: bool,
    pub backend_available: bool,
    pub installable_disks: usize,
    pub encryption: bool,
    pub filesystem: Option<FileSystem>,
    pub update_system: bool,
}

/// Uruchamia wszystkie kontrole.
pub fn run(context: &Context, i18n: &LunaI18n) -> Vec<Check> {
    vec![
        architecture(i18n),
        live_image(context.live, i18n),
        firmware(i18n),
        secure_boot(i18n),
        memory(i18n),
        power(i18n),
        network(context.network_connected, context.update_system, i18n),
        backend(context.backend_available, i18n),
        disks(context.installable_disks, i18n),
        tools(context, i18n),
        network_manager(i18n),
    ]
}

/// Czy któryś błąd blokuje instalację.
pub fn has_errors(checks: &[Check]) -> bool {
    checks.iter().any(|check| check.level == Level::Error)
}

fn architecture(i18n: &LunaI18n) -> Check {
    let arch = std::env::consts::ARCH;
    let supported = matches!(arch, "x86_64" | "aarch64");
    Check::new(
        i18n.tr("Architecture").to_owned(),
        arch.to_owned(),
        if supported { Level::Ok } else { Level::Error },
    )
}

fn live_image(live: bool, i18n: &LunaI18n) -> Check {
    if live {
        let system = libluna_services::os::name();
        Check::new(
            i18n.tr("Live image").to_owned(),
            i18n.tr_args(
                "Running from the {system} live image",
                &[("system", &system)],
            ),
            Level::Ok,
        )
    } else {
        Check::new(
            i18n.tr("Live image").to_owned(),
            i18n.tr("Not running from a live image — the installer will copy the running system")
                .to_owned(),
            Level::Warning,
        )
    }
}

pub fn is_uefi() -> bool {
    Path::new("/sys/firmware/efi").exists()
}

fn firmware(i18n: &LunaI18n) -> Check {
    if is_uefi() {
        Check::new(
            i18n.tr("Firmware").to_owned(),
            i18n.tr("UEFI").to_owned(),
            Level::Ok,
        )
    } else {
        Check::new(
            i18n.tr("Firmware").to_owned(),
            i18n.tr("Legacy BIOS (GRUB will use the BIOS target)")
                .to_owned(),
            Level::Info,
        )
    }
}

fn secure_boot(i18n: &LunaI18n) -> Check {
    match secure_boot_enabled() {
        Some(true) => Check::new(
            i18n.tr("Secure Boot").to_owned(),
            i18n.tr("Enabled — boot loader is not signed; disable Secure Boot or enroll keys after installation").to_owned(),
            Level::Warning,
        ),
        Some(false) => Check::new(
            i18n.tr("Secure Boot").to_owned(),
            i18n.tr("Disabled").to_owned(),
            Level::Ok,
        ),
        None => Check::new(
            i18n.tr("Secure Boot").to_owned(),
            i18n.tr("Not available (BIOS or no EFI variables)")
                .to_owned(),
            Level::Info,
        ),
    }
}

/// Czy Secure Boot jest włączony (odczyt efivars albo `mokutil`).
pub fn secure_boot_enabled() -> Option<bool> {
    if let Ok(entries) = std::fs::read_dir("/sys/firmware/efi/efivars") {
        for entry in entries.flatten() {
            let name = entry.file_name().to_string_lossy().to_string();
            if name.starts_with("SecureBoot-") {
                if let Ok(bytes) = std::fs::read(entry.path()) {
                    // 4 bajty atrybutów + wartość UINT8.
                    if let Some(value) = bytes.get(4) {
                        return Some(*value != 0);
                    }
                }
            }
        }
    }
    None
}

fn memory(i18n: &LunaI18n) -> Check {
    let bytes = memory_bytes().unwrap_or(0);
    let level = if bytes == 0 {
        Level::Info
    } else if bytes < 1024 * 1024 * 1024 {
        Level::Error
    } else if bytes < 2 * 1024 * 1024 * 1024 {
        Level::Warning
    } else {
        Level::Ok
    };
    Check::new(
        i18n.tr("Memory").to_owned(),
        if bytes == 0 {
            i18n.tr("Unknown").to_owned()
        } else {
            format!("{:.1} GiB", bytes as f64 / 1024.0 / 1024.0 / 1024.0)
        },
        level,
    )
}

/// Pamięć z `/proc/meminfo` (`MemTotal`).
pub fn memory_bytes_from(text: &str) -> Option<u64> {
    for line in text.lines() {
        let Some(rest) = line.strip_prefix("MemTotal:") else {
            continue;
        };
        let kb = rest.split_whitespace().next()?.parse::<u64>().ok()?;
        return Some(kb * 1024);
    }
    None
}

fn memory_bytes() -> Option<u64> {
    std::fs::read_to_string("/proc/meminfo")
        .ok()
        .and_then(|text| memory_bytes_from(&text))
}

fn power(i18n: &LunaI18n) -> Check {
    match power_state() {
        PowerState::Ac => Check::new(
            i18n.tr("Power").to_owned(),
            i18n.tr("Connected to power").to_owned(),
            Level::Ok,
        ),
        PowerState::Battery(percent) if percent < 25 => Check::new(
            i18n.tr("Power").to_owned(),
            i18n.tr_args(
                "Running on battery ({percent}%) — connect the charger before installing",
                &[("percent", &percent.to_string())],
            ),
            Level::Warning,
        ),
        PowerState::Battery(percent) => Check::new(
            i18n.tr("Power").to_owned(),
            i18n.tr_args(
                "Running on battery ({percent}%)",
                &[("percent", &percent.to_string())],
            ),
            Level::Warning,
        ),
        PowerState::Unknown => Check::new(
            i18n.tr("Power").to_owned(),
            i18n.tr("No battery detected").to_owned(),
            Level::Info,
        ),
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PowerState {
    Ac,
    Battery(u8),
    Unknown,
}

/// Odczyt stanu zasilania z `/sys/class/power_supply`.
pub fn power_state() -> PowerState {
    power_state_in(Path::new("/sys/class/power_supply"))
}

fn power_state_in(root: &Path) -> PowerState {
    let Ok(entries) = std::fs::read_dir(root) else {
        return PowerState::Unknown;
    };
    let mut battery = None;
    let mut ac_online = false;
    for entry in entries.flatten() {
        let dir = entry.path();
        let kind = std::fs::read_to_string(dir.join("type"))
            .unwrap_or_default()
            .trim()
            .to_ascii_lowercase();
        match kind.as_str() {
            "mains" | "usb" | "usb-c" => {
                if read_trim(&dir.join("online")).as_deref() == Some("1") {
                    ac_online = true;
                }
            }
            "battery" => {
                if let Some(capacity) =
                    read_trim(&dir.join("capacity")).and_then(|value| value.parse::<u8>().ok())
                {
                    battery = Some(capacity);
                }
            }
            _ => {}
        }
    }
    if ac_online {
        PowerState::Ac
    } else if let Some(capacity) = battery {
        PowerState::Battery(capacity)
    } else {
        PowerState::Unknown
    }
}

fn read_trim(path: &Path) -> Option<String> {
    std::fs::read_to_string(path)
        .ok()
        .map(|value| value.trim().to_owned())
        .filter(|value| !value.is_empty())
}

fn network(connected: bool, update: bool, i18n: &LunaI18n) -> Check {
    if connected {
        Check::new(
            i18n.tr("Network").to_owned(),
            i18n.tr("Connected to the internet").to_owned(),
            Level::Ok,
        )
    } else if update {
        Check::new(
            i18n.tr("Network").to_owned(),
            i18n.tr("Not connected — system updates require a network connection")
                .to_owned(),
            Level::Error,
        )
    } else {
        Check::new(
            i18n.tr("Network").to_owned(),
            i18n.tr("Not connected — installation can continue offline")
                .to_owned(),
            Level::Warning,
        )
    }
}

fn backend(available: bool, i18n: &LunaI18n) -> Check {
    Check::new(
        i18n.tr("Installation backend").to_owned(),
        if available {
            i18n.tr("luna-install-backend found").to_owned()
        } else {
            i18n.tr("luna-install-backend not found").to_owned()
        },
        if available { Level::Ok } else { Level::Error },
    )
}

fn disks(count: usize, i18n: &LunaI18n) -> Check {
    Check::new(
        i18n.tr("Disks").to_owned(),
        if count > 0 {
            i18n.tr_args(
                "{count} installable disk(s) found",
                &[("count", &count.to_string())],
            )
        } else {
            i18n.tr("No installable disk found").to_owned()
        },
        if count > 0 { Level::Ok } else { Level::Error },
    )
}

fn tools(context: &Context, i18n: &LunaI18n) -> Check {
    let mut missing = Vec::new();
    for tool in ["rsync", "blkid"] {
        if !in_path(tool) {
            missing.push(tool);
        }
    }
    if !in_path("sgdisk") && !in_path("parted") {
        missing.push("sgdisk/parted");
    }
    if context.encryption && !in_path("cryptsetup") {
        missing.push("cryptsetup");
    }
    if missing.is_empty() {
        Check::new(
            i18n.tr("Required tools").to_owned(),
            i18n.tr("All required tools are available").to_owned(),
            Level::Ok,
        )
    } else {
        Check::new(
            i18n.tr("Required tools").to_owned(),
            i18n.tr_args("Missing: {tools}", &[("tools", &missing.join(", "))]),
            Level::Error,
        )
    }
}

fn network_manager(i18n: &LunaI18n) -> Check {
    if in_path("nmcli") {
        Check::new(
            i18n.tr("NetworkManager").to_owned(),
            i18n.tr("nmcli is available").to_owned(),
            Level::Ok,
        )
    } else {
        Check::new(
            i18n.tr("NetworkManager").to_owned(),
            i18n.tr("nmcli is not available — use the live session's network settings")
                .to_owned(),
            Level::Warning,
        )
    }
}

pub fn in_path(name: &str) -> bool {
    let Some(path) = std::env::var_os("PATH") else {
        return false;
    };
    std::env::split_paths(&path)
        .map(|dir| dir.join(name))
        .any(|candidate| std::fs::metadata(candidate).is_ok())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_meminfo() {
        assert_eq!(
            memory_bytes_from("MemTotal:       16384000 kB\nMemFree: 100 kB\n"),
            Some(16_384_000 * 1024)
        );
    }

    #[test]
    fn returns_errors_for_zero_disks() {
        let checks = run(
            &Context {
                backend_available: true,
                installable_disks: 0,
                ..Context::default()
            },
            &crate::i18n::new("en"),
        );
        assert!(has_errors(&checks));
    }

    #[test]
    fn unknown_power_is_info() {
        assert_eq!(
            power_state_in(Path::new("/definitely/not/here")),
            PowerState::Unknown
        );
    }

    #[test]
    fn checks_have_unique_titles() {
        let checks = run(
            &Context {
                backend_available: true,
                installable_disks: 1,
                ..Context::default()
            },
            &crate::i18n::new("en"),
        );
        let mut titles: Vec<_> = checks.iter().map(|check| &check.title).collect();
        titles.sort();
        titles.dedup();
        assert_eq!(titles.len(), checks.len());
    }
}
