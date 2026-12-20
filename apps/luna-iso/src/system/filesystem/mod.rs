//! Filesystemy: zajętość dysku, punkty montowania, dostępność narzędzi.

use std::ffi::CString;
use std::os::unix::ffi::OsStrExt;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::core::find_trusted;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct DiskUsage {
    pub mount: String,
    pub total_bytes: u64,
    pub used_bytes: u64,
    pub available_bytes: u64,
}

impl DiskUsage {
    pub fn percent_used(&self) -> f32 {
        if self.total_bytes == 0 {
            0.0
        } else {
            (self.used_bytes as f64 / self.total_bytes as f64 * 100.0) as f32
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ToolStatus {
    pub name: String,
    pub required: bool,
    pub available: bool,
    pub path: Option<PathBuf>,
    pub purpose: String,
}

pub fn disk_usage(mount: &Path) -> Option<DiskUsage> {
    let c_path = CString::new(mount.as_os_str().as_bytes()).ok()?;
    let mut stats: libc::statvfs = unsafe { std::mem::zeroed() };
    let rc = unsafe { libc::statvfs(c_path.as_ptr(), &mut stats) };
    if rc != 0 {
        return None;
    }
    let block = stats.f_frsize as u64;
    let total = stats.f_blocks as u64 * block;
    let free = stats.f_bfree as u64 * block;
    let available = stats.f_bavail as u64 * block;
    let used = total.saturating_sub(free);
    Some(DiskUsage {
        mount: mount.display().to_string(),
        total_bytes: total,
        used_bytes: used,
        available_bytes: available,
    })
}

fn unescape_mount(value: &str) -> String {
    value
        .replace("\\040", " ")
        .replace("\\011", "\t")
        .replace("\\012", "\n")
        .replace("\\134", "\\")
}

/// Lista zamontowanych punktów montowania z `/proc/self/mountinfo`
/// (pomija pseudo-filesystemy, które nie mają znaczenia dla rootfs).
pub fn mounted_filesystems() -> Vec<String> {
    let Ok(content) = std::fs::read_to_string("/proc/self/mountinfo") else {
        return Vec::new();
    };
    let mut mounts = Vec::new();
    for line in content.lines() {
        let mut parts = line.split_whitespace();
        let _id = parts.next();
        let _parent = parts.next();
        let _dev = parts.next();
        let _root = parts.next();
        let Some(mount) = parts.nth(0) else { continue };
        let mount = unescape_mount(mount);
        if mount.starts_with("/proc")
            || mount.starts_with("/sys")
            || mount.starts_with("/dev")
            || mount.starts_with("/run")
        {
            continue;
        }
        if !mounts.contains(&mount) {
            mounts.push(mount);
        }
    }
    mounts.sort();
    mounts
}

/// Standardowe narzędzia potrzebne do budowy ISO.
pub fn tool_catalog() -> Vec<(&'static str, bool, &'static str)> {
    vec![
        ("xorriso", true, "generowanie obrazu ISO9660/hybrydowego"),
        ("mksquashfs", true, "kompresja rootfs do SquashFS"),
        (
            "grub-mkimage",
            true,
            "generowanie obrazów startowych GRUB (BIOS/UEFI)",
        ),
        ("tar", true, "rozpakowywanie paczek PAG"),
        ("dracut", true, "budowanie initramfs live (dmsquash-live)"),
        ("curl", false, "pobieranie paczek z repozytorium HTTPS"),
        ("rsync", false, "snapshot systemu (tryb Snapshot)"),
        ("openssl", false, "hash hasła użytkownika live"),
        ("gpg", false, "weryfikacja podpisów repozytoriów/paczek"),
        (
            "pkexec",
            false,
            "kontrolowane uruchomienie budowy jako root",
        ),
        ("limine", false, "alternatywny bootloader Limine"),
        ("grub-mkrescue", false, "awaryjne generowanie ISO GRUB"),
        ("mtools", false, "narzędzia FAT dla obrazów UEFI"),
        (
            "qemu-system-x86_64",
            false,
            "test bootowania ISO w QEMU/KVM",
        ),
    ]
}

pub fn detect_tools() -> Vec<ToolStatus> {
    tool_catalog()
        .into_iter()
        .map(|(name, required, purpose)| {
            let path = find_trusted(name);
            ToolStatus {
                name: name.to_owned(),
                required,
                available: path.is_some(),
                path,
                purpose: purpose.to_owned(),
            }
        })
        .collect()
}

pub fn detect_key_mounts() -> Vec<DiskUsage> {
    let mut usage = Vec::new();
    for mount in ["/", "/home", "/var", "/tmp", "/boot"] {
        if let Some(entry) = disk_usage(Path::new(mount)) {
            if !usage.iter().any(|u: &DiskUsage| u.mount == entry.mount) {
                usage.push(entry);
            }
        }
    }
    usage
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn root_disk_is_visible() {
        let usage = disk_usage(Path::new("/")).unwrap();
        assert!(usage.total_bytes > 0);
        assert!(usage.percent_used() >= 0.0);
    }

    #[test]
    fn tool_catalog_contains_core_tools() {
        let names: Vec<_> = tool_catalog().iter().map(|t| t.0).collect();
        assert!(names.contains(&"xorriso"));
        assert!(names.contains(&"mksquashfs"));
        assert!(names.contains(&"dracut"));
    }
}
