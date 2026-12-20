//! Budowanie obrazu ISO: SquashFS, GRUB, xorriso, weryfikacja SHA-256.

use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::time::Duration;

use serde::{Deserialize, Serialize};

use crate::bootloader;
use crate::core::{LogLevel, LunaError, ProcessSpec, Result, Runner, find_trusted};
use crate::profiles::{Profile, SquashfsCompression};
use crate::system::disk_usage;
use crate::utils::{format_size, sha256_file, validate_iso_label, validate_simple_name};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct IsoBuildReport {
    pub iso_path: PathBuf,
    pub sha256: Option<String>,
    pub checksum_path: Option<PathBuf>,
    pub size_bytes: u64,
    pub verified: bool,
    pub dry_run: bool,
    pub files: Vec<String>,
}

#[derive(Debug, Clone)]
pub struct KernelSelection {
    pub version: String,
    pub vmlinuz: PathBuf,
    pub initramfs: Option<PathBuf>,
}

pub fn squashfs_spec(rootfs: &Path, image: &Path, profile: &Profile) -> ProcessSpec {
    let mksquashfs = find_trusted("mksquashfs")
        .map(|p| p.to_string_lossy().into_owned())
        .unwrap_or_else(|| "mksquashfs".to_owned());
    let compression = profile.iso.compression;
    let mut spec = ProcessSpec::new(mksquashfs)
        .arg(rootfs)
        .arg(image)
        .arg("-noappend")
        .arg("-comp")
        .arg(compression.label())
        .arg("-b")
        .arg(format!("{}K", profile.iso.block_size_kb.max(1)))
        .arg("-no-progress");
    if profile.iso.compression_level > 0
        && matches!(
            compression,
            SquashfsCompression::Gzip | SquashfsCompression::Zstd
        )
    {
        spec = spec
            .arg("-Xcompression-level")
            .arg(profile.iso.compression_level.min(22).to_string());
    }
    spec
}

pub fn resolve_kernel(rootfs: &Path, profile: &Profile) -> Result<KernelSelection> {
    let boot = rootfs.join("boot");
    if let Some(selected) = profile
        .live
        .kernel
        .as_ref()
        .map(|s| s.trim())
        .filter(|s| !s.is_empty())
    {
        validate_simple_name(selected, "wersja jądra")?;
        let candidates = [
            boot.join(format!("vmlinuz-{selected}")),
            boot.join("vmlinuz"),
        ];
        let vmlinuz = candidates
            .into_iter()
            .find(|p| p.exists())
            .unwrap_or_else(|| boot.join(format!("vmlinuz-{selected}")));
        if !vmlinuz.exists() && !rootfs.exists() {
            return Ok(KernelSelection {
                version: selected.to_owned(),
                vmlinuz,
                initramfs: profile.live.initramfs.as_ref().map(|i| boot.join(i)),
            });
        }
        if !vmlinuz.exists() {
            return Err(LunaError::NotFound(format!(
                "nie znaleziono jądra {} w rootfs",
                vmlinuz.display()
            )));
        }
        let initramfs = find_initramfs(&boot, selected);
        return Ok(KernelSelection {
            version: selected.to_owned(),
            vmlinuz,
            initramfs,
        });
    }

    let mut versions: Vec<String> = Vec::new();
    if let Ok(entries) = std::fs::read_dir(&boot) {
        for entry in entries.filter_map(std::result::Result::ok) {
            let name = entry.file_name().to_string_lossy().into_owned();
            if let Some(version) = name.strip_prefix("vmlinuz-") {
                if version != "linux" && !versions.contains(&version.to_owned()) {
                    versions.push(version.to_owned());
                }
            }
        }
    }
    versions.sort();
    if let Some(version) = versions.pop() {
        let vmlinuz = boot.join(format!("vmlinuz-{version}"));
        let initramfs = find_initramfs(&boot, &version);
        return Ok(KernelSelection {
            version,
            vmlinuz,
            initramfs,
        });
    }
    if !rootfs.exists() {
        return Ok(KernelSelection {
            version: "auto".into(),
            vmlinuz: boot.join("vmlinuz-auto"),
            initramfs: None,
        });
    }
    Err(LunaError::NotFound(format!(
        "nie znaleziono jądra vmlinuz-* w {}",
        boot.display()
    )))
}

fn find_initramfs(boot: &Path, version: &str) -> Option<PathBuf> {
    [
        boot.join("initramfs-live.img"),
        boot.join(format!("initramfs-{version}.img")),
        boot.join(format!("initrd.img-{version}")),
        boot.join(format!("initramfs-{version}")),
    ]
    .into_iter()
    .find(|p| p.exists())
}

pub fn ensure_initramfs(
    rootfs: &Path,
    profile: &Profile,
    selection: &KernelSelection,
    runner: &Runner,
) -> Result<PathBuf> {
    if let Some(explicit) = profile
        .live
        .initramfs
        .as_ref()
        .map(|s| s.trim())
        .filter(|s| !s.is_empty())
    {
        validate_simple_name(explicit, "initramfs")?;
        let candidates = [rootfs.join("boot").join(explicit), rootfs.join(explicit)];
        if let Some(path) = candidates.iter().find(|p| p.exists()) {
            return Ok(path.clone());
        }
        if runner.dry_run() {
            return Ok(rootfs.join("boot").join(explicit));
        }
        return Err(LunaError::NotFound(format!(
            "nie znaleziono wskazanego initramfs: {explicit}"
        )));
    }

    if !profile.live.rebuild_initramfs {
        if let Some(existing) = &selection.initramfs {
            return Ok(existing.clone());
        }
    }

    let dracut = match find_trusted("dracut") {
        Some(path) => path.to_string_lossy().into_owned(),
        None if runner.dry_run() => "dracut".to_owned(),
        None => return Err(LunaError::MissingTool("dracut".into())),
    };
    let output = rootfs.join("boot").join("initramfs-live.img");
    let mut spec = ProcessSpec::new(dracut)
        .arg("--sysroot")
        .arg(rootfs)
        .arg("--kver")
        .arg(&selection.version)
        .arg("--force")
        .arg("--no-hostonly")
        .arg("--add")
        .arg("dmsquash-live overlayfs")
        .arg("--filesystems")
        .arg("squashfs");
    let confdir = rootfs.join("etc/dracut.conf.d");
    if confdir.is_dir() {
        spec = spec.arg("--add-confdir").arg(&confdir);
    }
    spec = spec
        .arg(&output)
        .arg(&selection.version)
        .timeout(Duration::from_secs(600));
    if !runner.dry_run() {
        if let Some(parent) = output.parent() {
            std::fs::create_dir_all(parent)?;
        }
    }
    runner.run(&spec)?;
    Ok(output)
}

fn copy_file(src: &Path, dst: &Path, runner: &Runner) -> Result<()> {
    if runner.dry_run() {
        runner.log(
            LogLevel::Info,
            format!("[dry-run] kopia {} -> {}", src.display(), dst.display()),
        );
        return Ok(());
    }
    if let Some(parent) = dst.parent() {
        std::fs::create_dir_all(parent)?;
    }
    std::fs::copy(src, dst)?;
    Ok(())
}

fn verify_iso_magic(iso: &Path) -> Result<bool> {
    let mut file = std::fs::File::open(iso)?;
    let mut buffer = [0u8; 5];
    file.seek(SeekFrom::Start(32769))?;
    if file.read_exact(&mut buffer).is_err() {
        return Ok(false);
    }
    Ok(&buffer == b"CD001")
}

pub fn build_iso(
    profile: &Profile,
    rootfs: &Path,
    iso_dir: &Path,
    output_iso: &Path,
    runner: &Runner,
) -> Result<IsoBuildReport> {
    if !profile.live.enabled {
        return Err(LunaError::Validation(
            "budowanie ISO wymaga włączonego trybu Live".into(),
        ));
    }
    let label = validate_iso_label(&profile.iso.volume_label)?;
    let arch = &profile.iso.architecture;
    if arch != "x86_64" && !arch.is_empty() {
        return Err(LunaError::Unsupported(format!(
            "obraz ISO dla architektury {arch} nie jest obsługiwany (obsługiwane: x86_64)"
        )));
    }

    if !runner.dry_run() {
        if !rootfs.is_dir() {
            return Err(LunaError::Validation(format!(
                "rootfs nie istnieje: {}",
                rootfs.display()
            )));
        }
        std::fs::create_dir_all(iso_dir)?;
        std::fs::create_dir_all(iso_dir.join("LiveOS"))?;
        std::fs::create_dir_all(iso_dir.join("boot/grub"))?;
        if let Some(parent) = output_iso.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let rootfs_size = crate::utils::dir_size(rootfs);
        let needed = rootfs_size / 2 + 128 * 1024 * 1024;
        if let Some(output_dir) = output_iso.parent() {
            if let Some(usage) = disk_usage(output_dir) {
                if usage.available_bytes < needed {
                    return Err(LunaError::Validation(format!(
                        "za mało miejsca w {}: dostępne {}, potrzebne ok. {}",
                        output_dir.display(),
                        format_size(usage.available_bytes),
                        format_size(needed)
                    )));
                }
            }
        }
    } else {
        runner.log(
            LogLevel::Info,
            format!("[dry-run] struktura ISO w {}", iso_dir.display()),
        );
    }

    let kernel = resolve_kernel(rootfs, profile)?;
    let initramfs = ensure_initramfs(rootfs, profile, &kernel, runner)?;

    let iso_kernel = iso_dir.join("boot/vmlinuz");
    let iso_initramfs = iso_dir.join("boot/initramfs.img");
    let mut files = Vec::new();
    if runner.dry_run() && !kernel.vmlinuz.exists() {
        runner.log(
            LogLevel::Info,
            format!(
                "[dry-run] kopia jądra {} -> {}",
                kernel.vmlinuz.display(),
                iso_kernel.display()
            ),
        );
    } else {
        copy_file(&kernel.vmlinuz, &iso_kernel, runner)?;
    }
    copy_file(&initramfs, &iso_initramfs, runner)?;
    files.push("boot/vmlinuz".into());
    files.push("boot/initramfs.img".into());
    runner.progress(68, format!("Jądro {} i initramfs gotowe", kernel.version));

    let squashfs = iso_dir.join("LiveOS/squashfs.img");
    if !runner.dry_run() {
        if let Some(parent) = squashfs.parent() {
            std::fs::create_dir_all(parent)?;
        }
    }
    let spec = squashfs_spec(rootfs, &squashfs, profile);
    runner.run(&spec)?;
    files.push("LiveOS/squashfs.img".into());
    runner.progress(80, "rootfs skompresowany do SquashFS");

    let boot_report = bootloader::prepare_bootloader(iso_dir, profile, &label, runner)?;
    files.extend(boot_report.files);
    runner.progress(86, "Bootloader GRUB przygotowany");

    let xorriso = match find_trusted("xorriso") {
        Some(path) => path.to_string_lossy().into_owned(),
        None if runner.dry_run() => "xorriso".to_owned(),
        None => return Err(LunaError::MissingTool("xorriso".into())),
    };
    let uefi = profile.bootloader.uefi && profile.live.use_uefi;
    let legacy = profile.bootloader.legacy_bios || profile.live.use_legacy_bios;
    let args = bootloader::xorriso_args(iso_dir, output_iso, &label, uefi, legacy);
    let spec = ProcessSpec::new(xorriso)
        .args(args)
        .timeout(Duration::from_secs(3600));
    runner.run(&spec)?;
    runner.progress(95, "Obraz ISO wygenerowany przez xorriso");

    let mut sha256 = None;
    let mut checksum_path = None;
    let mut size_bytes = 0u64;
    let mut verified = false;
    if runner.dry_run() {
        runner.log(
            LogLevel::Info,
            format!("[dry-run] weryfikacja i SHA-256 {}", output_iso.display()),
        );
    } else {
        let meta = std::fs::metadata(output_iso)?;
        size_bytes = meta.len();
        if size_bytes == 0 {
            return Err(LunaError::Validation(
                "xorriso utworzył pusty plik ISO".into(),
            ));
        }
        verified = verify_iso_magic(output_iso)?;
        let hash = sha256_file(output_iso)?;
        if profile.iso.write_checksum {
            let sha_path = PathBuf::from(format!("{}.sha256", output_iso.display()));
            let filename = output_iso
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_else(|| "luna.iso".into());
            std::fs::write(&sha_path, format!("{hash}  {filename}\n"))?;
            checksum_path = Some(sha_path);
        }
        sha256 = Some(hash);
        runner.progress(100, "ISO zweryfikowane");
    }

    Ok(IsoBuildReport {
        iso_path: output_iso.to_path_buf(),
        sha256,
        checksum_path,
        size_bytes,
        verified,
        dry_run: runner.dry_run(),
        files,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::profiles::Profile;

    #[test]
    fn squashfs_args_use_profile_compression() {
        let mut profile = Profile::default();
        profile.iso.compression = SquashfsCompression::Zstd;
        profile.iso.compression_level = 6;
        profile.iso.block_size_kb = 1024;
        let spec = squashfs_spec(
            Path::new("/work/rootfs"),
            Path::new("/work/squashfs.img"),
            &profile,
        );
        let display = spec.display();
        assert!(display.contains("-comp zstd"));
        assert!(display.contains("-b 1024K"));
        assert!(display.contains("-Xcompression-level 6"));
        assert!(display.contains("-noappend"));
    }

    #[test]
    fn resolves_kernel_and_initramfs_from_fixture() {
        let rootfs = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(rootfs.path().join("boot")).unwrap();
        std::fs::write(rootfs.path().join("boot/vmlinuz-6.9.1-pagan"), b"kernel").unwrap();
        std::fs::write(
            rootfs.path().join("boot/initramfs-6.9.1-pagan.img"),
            b"initrd",
        )
        .unwrap();
        let profile = Profile::default();
        let selection = resolve_kernel(rootfs.path(), &profile).unwrap();
        assert_eq!(selection.version, "6.9.1-pagan");
        assert!(selection.vmlinuz.ends_with("vmlinuz-6.9.1-pagan"));
        assert!(
            selection
                .initramfs
                .unwrap()
                .ends_with("initramfs-6.9.1-pagan.img")
        );
    }

    #[test]
    fn detects_iso9660_magic() {
        let dir = tempfile::tempdir().unwrap();
        let iso = dir.path().join("fake.iso");
        let mut data = vec![0u8; 40000];
        data[32769..32774].copy_from_slice(b"CD001");
        std::fs::write(&iso, data).unwrap();
        assert!(verify_iso_magic(&iso).unwrap());
    }
}
