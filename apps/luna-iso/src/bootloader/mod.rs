//! Bootloader GRUB (hybrydowe BIOS + UEFI) — uproszczone MVP.

use std::path::{Path, PathBuf};
use std::time::Duration;

use serde::{Deserialize, Serialize};

use crate::core::{LogLevel, LunaError, ProcessSpec, Result, Runner, find_trusted};
use crate::profiles::Profile;

pub const GRUB_EFI_MODULES: &[&str] = &[
    "part_gpt",
    "part_msdos",
    "fat",
    "iso9660",
    "normal",
    "boot",
    "linux",
    "configfile",
    "loopback",
    "chain",
    "efifwsetup",
    "efi_gop",
    "efi_uga",
    "ls",
    "search",
    "search_label",
    "search_fs_uuid",
    "search_fs_file",
    "gfxterm",
    "gfxmenu",
    "all_video",
    "ext2",
    "ntfs",
    "exfat",
    "test",
    "echo",
    "true",
];

pub const GRUB_BIOS_MODULES: &[&str] = &[
    "biosdisk",
    "part_gpt",
    "part_msdos",
    "fat",
    "iso9660",
    "normal",
    "boot",
    "linux",
    "configfile",
    "search",
    "search_label",
    "search_fs_uuid",
    "search_fs_file",
    "ls",
    "echo",
    "test",
    "true",
    "gfxterm",
    "all_video",
    "ext2",
];

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct BootloaderReport {
    pub files: Vec<String>,
    pub warnings: Vec<String>,
}

pub fn bootloader_availability() -> (bool, String) {
    let mkimage = find_trusted("grub-mkimage").is_some();
    let efi = Path::new("/usr/lib/grub/x86_64-efi").is_dir();
    let bios = Path::new("/usr/lib/grub/i386-pc").is_dir();
    let ok = mkimage && (efi || bios);
    let detail = if ok {
        format!(
            "grub-mkimage dostępny; moduły: {}",
            match (efi, bios) {
                (true, true) => "x86_64-efi + i386-pc",
                (true, false) => "x86_64-efi",
                (false, true) => "i386-pc",
                _ => "brak",
            }
        )
    } else {
        "brak grub-mkimage lub modułów GRUB (/usr/lib/grub)".into()
    };
    (ok, detail)
}

pub fn kernel_cmdline(profile: &Profile, label: &str, safe_graphics: bool) -> String {
    let mut parts = vec![
        format!("root=live:CDLABEL={label}"),
        "rd.live.image".to_owned(),
        "rd.live.dir=LiveOS".to_owned(),
        "rd.live.squashimg=squashfs.img".to_owned(),
        "quiet".to_owned(),
    ];
    if !profile.live.resolution.trim().is_empty() {
        parts.push(format!("video={}", profile.live.resolution.trim()));
    }
    if profile.live.persistence {
        parts.push("rd.live.overlay=LABEL=persistence".to_owned());
    }
    if !profile.live.locale.trim().is_empty() {
        parts.push(format!("locale={}", profile.live.locale.trim()));
    }
    let extra = format!(
        "{} {}",
        profile.bootloader.kernel_cmdline.trim(),
        profile.live.extra_kernel_cmdline.trim()
    );
    for token in extra.split_whitespace() {
        if !token.is_empty() {
            parts.push(token.to_owned());
        }
    }
    if safe_graphics {
        parts.push("nomodeset".to_owned());
    }
    parts.join(" ")
}

fn menu_title(profile: &Profile, safe: bool) -> String {
    let base = format!("{} {}", profile.identity.name, profile.identity.version);
    if safe {
        format!("{base} (safe graphics)")
    } else {
        format!("{base} Live")
    }
}

pub fn generate_grub_cfg(profile: &Profile, label: &str) -> String {
    let live_cmdline = kernel_cmdline(profile, label, false);
    let safe_cmdline = kernel_cmdline(profile, label, true);
    let default = if profile
        .bootloader
        .default_entry
        .to_ascii_lowercase()
        .contains("safe")
    {
        1
    } else {
        0
    };
    let mut cfg = String::new();
    cfg.push_str("# Wygenerowane przez Luna-ISO\n");
    cfg.push_str("insmod part_gpt\ninsmod part_msdos\ninsmod fat\ninsmod iso9660\ninsmod search\ninsmod search_label\ninsmod all_video\ninsmod linux\n");
    cfg.push_str(&format!(
        "set timeout={}\n",
        profile.bootloader.timeout_secs
    ));
    cfg.push_str(&format!("set default={default}\n"));
    cfg.push_str("set color_normal=white/black\nset color_highlight=black/light-gray\n\n");
    cfg.push_str(&format!(
        "menuentry \"{}\" {{\n  linux /boot/vmlinuz {}\n  initrd /boot/initramfs.img\n}}\n",
        menu_title(profile, false),
        live_cmdline
    ));
    if profile.bootloader.safe_graphics_entry {
        cfg.push_str(&format!(
            "menuentry \"{}\" {{\n  linux /boot/vmlinuz {}\n  initrd /boot/initramfs.img\n}}\n",
            menu_title(profile, true),
            safe_cmdline
        ));
    }
    cfg
}

/// Argumenty `xorriso` do utworzenia hybrydowego ISO (BIOS + UEFI).
pub fn xorriso_args(
    iso_dir: &Path,
    output_iso: &Path,
    label: &str,
    uefi: bool,
    legacy_bios: bool,
) -> Vec<String> {
    let mut args: Vec<String> = vec![
        "-as".into(),
        "mkisofs".into(),
        "-r".into(),
        "-J".into(),
        "-joliet-long".into(),
        "-l".into(),
        "-iso-level".into(),
        "3".into(),
        "-V".into(),
        label.to_owned(),
        "-o".into(),
        output_iso.display().to_string(),
    ];
    if legacy_bios {
        args.extend([
            "-isohybrid-mbr".into(),
            "/usr/lib/grub/i386-pc/boot_hybrid.img".into(),
            "-c".into(),
            "boot/grub/i386-pc/boot.catalog".into(),
            "-b".into(),
            "boot/grub/i386-pc/eltorito.img".into(),
            "-no-emul-boot".into(),
            "-boot-load-size".into(),
            "4".into(),
            "-boot-info-table".into(),
            "--grub2-boot-info".into(),
        ]);
    }
    if uefi {
        if legacy_bios {
            args.push("-eltorito-alt-boot".into());
        }
        args.extend([
            "-e".into(),
            "EFI/BOOT/BOOTX64.EFI".into(),
            "-no-emul-boot".into(),
            "-isohybrid-gpt-basdat".into(),
        ]);
    }
    args.push(iso_dir.display().to_string());
    args
}

fn modules_for_dir(dir: &Path, wanted: &[&str]) -> Vec<String> {
    wanted
        .iter()
        .filter(|module| dir.join(format!("{module}.mod")).exists())
        .map(|module| (*module).to_owned())
        .collect()
}

fn ensure_grub_module_dir(platform: &str) -> Result<PathBuf> {
    let dir = PathBuf::from(format!("/usr/lib/grub/{platform}"));
    if dir.is_dir() {
        Ok(dir)
    } else {
        Err(LunaError::MissingTool(format!(
            "moduły GRUB dla {platform} ({})",
            dir.display()
        )))
    }
}

fn run_grub_mkimage(
    output: &Path,
    platform: &str,
    modules: &[String],
    runner: &Runner,
) -> Result<()> {
    let mkimage = match find_trusted("grub-mkimage") {
        Some(path) => path.to_string_lossy().into_owned(),
        None if runner.dry_run() => "grub-mkimage".to_owned(),
        None => return Err(LunaError::MissingTool("grub-mkimage".into())),
    };
    let mut spec = ProcessSpec::new(mkimage)
        .arg("-O")
        .arg(platform)
        .arg("-o")
        .arg(output)
        .arg("-p")
        .arg("/boot/grub")
        .timeout(Duration::from_secs(120));
    for module in modules {
        spec = spec.arg(module);
    }
    runner.run(&spec)?;
    Ok(())
}

pub fn prepare_grub_images(
    iso_dir: &Path,
    uefi: bool,
    legacy_bios: bool,
    runner: &Runner,
) -> Result<Vec<String>> {
    let mut created = Vec::new();
    if legacy_bios {
        let modules = match ensure_grub_module_dir("i386-pc") {
            Ok(dir) => {
                let modules = modules_for_dir(&dir, GRUB_BIOS_MODULES);
                if !modules.iter().any(|m| m == "biosdisk" || m == "iso9660") {
                    return Err(LunaError::MissingTool(
                        "moduły GRUB i386-pc (biosdisk/iso9660)".into(),
                    ));
                }
                modules
            }
            Err(error) if runner.dry_run() => {
                runner.log(
                    LogLevel::Warn,
                    format!("[dry-run] {error}; używam listy modułów planowanych"),
                );
                GRUB_BIOS_MODULES.iter().map(|m| (*m).to_owned()).collect()
            }
            Err(error) => return Err(error),
        };
        let output_rel = "boot/grub/i386-pc/eltorito.img";
        let output = iso_dir.join(output_rel);
        if !runner.dry_run() {
            if let Some(parent) = output.parent() {
                std::fs::create_dir_all(parent)?;
            }
        }
        run_grub_mkimage(&output, "i386-pc-eltorito", &modules, runner)?;
        if !Path::new("/usr/lib/grub/i386-pc/boot_hybrid.img").is_file() && !runner.dry_run() {
            return Err(LunaError::MissingTool(
                "/usr/lib/grub/i386-pc/boot_hybrid.img".into(),
            ));
        }
        created.push(output_rel.to_owned());
    }
    if uefi {
        let modules = match ensure_grub_module_dir("x86_64-efi") {
            Ok(dir) => {
                let modules = modules_for_dir(&dir, GRUB_EFI_MODULES);
                if !modules.iter().any(|m| m == "iso9660" || m == "normal") {
                    return Err(LunaError::MissingTool(
                        "moduły GRUB x86_64-efi (iso9660/normal)".into(),
                    ));
                }
                modules
            }
            Err(error) if runner.dry_run() => {
                runner.log(
                    LogLevel::Warn,
                    format!("[dry-run] {error}; używam listy modułów planowanych"),
                );
                GRUB_EFI_MODULES.iter().map(|m| (*m).to_owned()).collect()
            }
            Err(error) => return Err(error),
        };
        let output_rel = "EFI/BOOT/BOOTX64.EFI";
        let output = iso_dir.join(output_rel);
        if !runner.dry_run() {
            if let Some(parent) = output.parent() {
                std::fs::create_dir_all(parent)?;
            }
        }
        run_grub_mkimage(&output, "x86_64-efi", &modules, runner)?;
        created.push(output_rel.to_owned());
    }
    runner.log(
        LogLevel::Info,
        format!("Bootloader GRUB: obrazy {:?}", created),
    );
    Ok(created)
}

pub fn prepare_bootloader(
    iso_dir: &Path,
    profile: &Profile,
    label: &str,
    runner: &Runner,
) -> Result<BootloaderReport> {
    let mut report = BootloaderReport::default();
    let use_uefi = profile.bootloader.uefi && profile.live.use_uefi;
    let use_bios = profile.bootloader.legacy_bios || profile.live.use_legacy_bios;
    if !use_uefi && !use_bios {
        return Err(LunaError::Validation(
            "bootloader wymaga włączonego UEFI lub Legacy BIOS".into(),
        ));
    }
    let cfg = generate_grub_cfg(profile, label);
    let cfg_rel = "boot/grub/grub.cfg";
    let cfg_path = iso_dir.join(cfg_rel);
    if !runner.dry_run() {
        if let Some(parent) = cfg_path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        std::fs::write(&cfg_path, cfg)?;
    }
    report.files.push(cfg_rel.to_owned());
    let images = prepare_grub_images(iso_dir, use_uefi, use_bios, runner)?;
    report.files.extend(images);
    Ok(report)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::profiles::Profile;

    #[test]
    fn grub_cfg_contains_live_entries() {
        let mut profile = Profile::default();
        profile.identity.name = "TestOS".into();
        profile.identity.version = "2.0".into();
        profile.live.resolution = "1280x720".into();
        profile.live.persistence = true;
        let cfg = generate_grub_cfg(&profile, "TESTOS");
        assert!(cfg.contains("menuentry \"TestOS 2.0 Live\""));
        assert!(cfg.contains("root=live:CDLABEL=TESTOS"));
        assert!(cfg.contains("rd.live.squashimg=squashfs.img"));
        assert!(cfg.contains("nomodeset"));
        assert!(cfg.contains("video=1280x720"));
        assert!(cfg.contains("rd.live.overlay=LABEL=persistence"));
    }

    #[test]
    fn xorriso_args_cover_uefi_and_bios() {
        let args = xorriso_args(
            Path::new("/tmp/iso"),
            Path::new("/tmp/out.iso"),
            "LABEL",
            true,
            true,
        );
        assert!(args.contains(&"-isohybrid-mbr".to_string()));
        assert!(args.contains(&"-e".to_string()));
        assert!(args.contains(&"EFI/BOOT/BOOTX64.EFI".to_string()));
        assert!(args.contains(&"-eltorito-alt-boot".to_string()));
        assert!(args.contains(&"-V".to_string()));
        assert_eq!(args.last().unwrap(), "/tmp/iso");

        let uefi_only = xorriso_args(
            Path::new("/tmp/iso"),
            Path::new("/tmp/out.iso"),
            "L",
            true,
            false,
        );
        assert!(!uefi_only.contains(&"-eltorito-alt-boot".to_string()));
        assert!(uefi_only.contains(&"-e".to_string()));
    }
}
