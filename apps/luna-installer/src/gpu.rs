//! Wykrywanie karty graficznej NVIDIA i obecności jej sterownika.
//!
//! Odczyt jest lokalny i tani: urządzenia PCI z `/sys/bus/pci/devices`
//! (vendor `0x10de`, klasa kontrolera graficznego `0x03xxxx`) oraz znaczniki
//! sterownika w systemie (moduły, `nvidia-smi`, `libGLX_nvidia`, `/proc/driver/nvidia`).

use std::path::Path;

/// Stan grafiki wykryty na komputerze.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Graphics {
    /// Znaleziono kartę NVIDIA (PCI display controller).
    pub nvidia: bool,
    /// Sterownik NVIDIA jest już obecny w systemie/live image.
    pub nvidia_driver_installed: bool,
}

impl Graphics {
    /// Wykrywa grafikę na bieżącym systemie.
    pub fn detect() -> Self {
        Self::detect_with(Path::new("/sys/bus/pci/devices"), Path::new("/"))
    }

    /// Wariant testowalny: wskazane drzewo PCI i katalog główny systemu.
    pub fn detect_with(pci_devices: &Path, root: &Path) -> Self {
        let nvidia = has_nvidia_gpu(pci_devices);
        let driver = nvidia && nvidia_driver_present(root);
        Self {
            nvidia,
            nvidia_driver_installed: driver,
        }
    }

    /// Karta NVIDIA jest obecna, ale sterownika jeszcze nie ma.
    pub fn nvidia_needs_driver(&self) -> bool {
        self.nvidia && !self.nvidia_driver_installed
    }
}

fn read_trim(path: &Path) -> Option<String> {
    std::fs::read_to_string(path)
        .ok()
        .map(|value| value.trim().to_owned())
        .filter(|value| !value.is_empty())
}

fn has_nvidia_gpu(devices: &Path) -> bool {
    let Ok(entries) = std::fs::read_dir(devices) else {
        return false;
    };
    for entry in entries.flatten() {
        let dir = entry.path();
        let Some(vendor) = read_trim(&dir.join("vendor")) else {
            continue;
        };
        if !vendor.eq_ignore_ascii_case("0x10de") {
            continue;
        }
        // Klasa PCI: 0x03xxxx = kontroler graficzny (VGA/3D). Brak pliku
        // traktujemy ostrożnie jako kartę graficzną, żeby nie przegapić GPU.
        let class = read_trim(&dir.join("class")).unwrap_or_default();
        if class.is_empty() || class.to_ascii_lowercase().starts_with("0x03") {
            return true;
        }
    }
    false
}

fn nvidia_driver_present(root: &Path) -> bool {
    for relative in [
        "proc/driver/nvidia/version",
        "sys/module/nvidia",
        "usr/bin/nvidia-smi",
        "usr/lib/libGLX_nvidia.so.0",
        "usr/lib64/libGLX_nvidia.so.0",
    ] {
        if root.join(relative).exists() {
            return true;
        }
    }
    has_nvidia_module(&root.join("usr/lib/modules"))
}

fn has_nvidia_module(dir: &Path) -> bool {
    fn walk(dir: &Path, depth: usize) -> bool {
        if depth > 7 {
            return false;
        }
        let Ok(entries) = std::fs::read_dir(dir) else {
            return false;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            let name = entry.file_name().to_string_lossy().to_ascii_lowercase();
            if path.is_dir() {
                if walk(&path, depth + 1) {
                    return true;
                }
            } else if name.starts_with("nvidia")
                && (name.ends_with(".ko") || name.ends_with(".ko.zst") || name.ends_with(".ko.xz"))
            {
                return true;
            }
        }
        false
    }
    walk(dir, 0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn temp_root(name: &str) -> PathBuf {
        let dir =
            std::env::temp_dir().join(format!("luna-installer-gpu-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn pci_device(root: &Path, name: &str, vendor: &str, class: &str) {
        let dir = root.join(name);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("vendor"), format!("{vendor}\n")).unwrap();
        std::fs::write(dir.join("class"), format!("{class}\n")).unwrap();
    }

    #[test]
    fn detects_nvidia_gpu_in_sysfs() {
        let root = temp_root("detect");
        let devices = root.join("pci");
        pci_device(&devices, "0000:01:00.0", "0x10de", "0x030000");
        pci_device(&devices, "0000:00:02.0", "0x8086", "0x030000");
        let graphics = Graphics::detect_with(&devices, &root);
        assert!(graphics.nvidia);
        assert!(!graphics.nvidia_driver_installed);
        assert!(graphics.nvidia_needs_driver());
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn ignores_nvidia_audio_device() {
        let root = temp_root("audio");
        let devices = root.join("pci");
        pci_device(&devices, "0000:01:00.1", "0x10de", "0x040300");
        let graphics = Graphics::detect_with(&devices, &root);
        assert!(!graphics.nvidia);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn detects_installed_driver_markers() {
        let root = temp_root("driver");
        let devices = root.join("pci");
        pci_device(&devices, "0000:01:00.0", "0x10de", "0x030000");
        std::fs::create_dir_all(root.join("proc/driver/nvidia")).unwrap();
        std::fs::write(root.join("proc/driver/nvidia/version"), "NVRM\n").unwrap();
        let graphics = Graphics::detect_with(&devices, &root);
        assert!(graphics.nvidia);
        assert!(graphics.nvidia_driver_installed);
        assert!(!graphics.nvidia_needs_driver());
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn detects_installed_nvidia_kernel_module() {
        let root = temp_root("module");
        let devices = root.join("pci");
        pci_device(&devices, "0000:01:00.0", "0x10de", "0x030200");
        let module_dir = root.join("usr/lib/modules/6.18.0/kernel/drivers/video");
        std::fs::create_dir_all(&module_dir).unwrap();
        std::fs::write(module_dir.join("nvidia.ko.zst"), b"x").unwrap();
        let graphics = Graphics::detect_with(&devices, &root);
        assert!(graphics.nvidia_driver_installed);
        let _ = std::fs::remove_dir_all(&root);
    }
}
