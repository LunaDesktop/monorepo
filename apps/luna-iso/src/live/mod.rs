//! Konfiguracja środowiska Live w przygotowywanym rootfs.

use std::os::unix::fs::PermissionsExt;
use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::core::{LogLevel, LunaError, ProcessSpec, Result, Runner};
use crate::profiles::{LiveConfig, LiveVariant, Profile};
use crate::security::rootfs_path;
use crate::utils::validate_simple_name;

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct LiveReport {
    pub written_files: Vec<String>,
    pub live_user: Option<String>,
    pub autologin_command: Option<String>,
    pub warnings: Vec<String>,
}

fn write_file(
    rootfs: &Path,
    relative: &str,
    content: &str,
    mode: Option<u32>,
    runner: &Runner,
    report: &mut LiveReport,
) -> Result<()> {
    let rel_path = Path::new(relative);
    let target = rootfs_path(rootfs, rel_path)?;
    if runner.dry_run() {
        report.written_files.push(format!("[dry-run] {relative}"));
        return Ok(());
    }
    if let Some(parent) = target.parent() {
        std::fs::create_dir_all(parent)?;
    }
    std::fs::write(&target, content.as_bytes())?;
    if let Some(mode) = mode {
        let _ = std::fs::set_permissions(&target, std::fs::Permissions::from_mode(mode));
    }
    report.written_files.push(relative.to_owned());
    Ok(())
}

fn write_symlink(
    rootfs: &Path,
    relative: &str,
    target_link: &str,
    runner: &Runner,
    report: &mut LiveReport,
) -> Result<()> {
    let target = rootfs_path(rootfs, Path::new(relative))?;
    if runner.dry_run() {
        report
            .written_files
            .push(format!("[dry-run] symlink {relative} -> {target_link}"));
        return Ok(());
    }
    if let Some(parent) = target.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let _ = std::fs::remove_file(&target);
    std::os::unix::fs::symlink(target_link, &target)?;
    report.written_files.push(relative.to_owned());
    Ok(())
}

fn valid_timezone(value: &str) -> bool {
    !value.is_empty()
        && !value.contains("..")
        && value
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || "/_+-".contains(c))
}

pub fn os_release_content(profile: &Profile) -> String {
    let id = &profile.identity.id;
    let name = &profile.identity.name;
    let version = &profile.identity.version;
    let version_id = if profile.identity.version_id.is_empty() {
        version
    } else {
        &profile.identity.version_id
    };
    let pretty = if profile.identity.pretty_name.is_empty() {
        format!("{name} {version}")
    } else {
        profile.identity.pretty_name.clone()
    };
    let mut out = format!(
        "NAME=\"{name}\"\nID={id}\nVERSION=\"{version}\"\nVERSION_ID=\"{version_id}\"\nPRETTY_NAME=\"{pretty}\"\n"
    );
    if !profile.identity.homepage.is_empty() {
        out.push_str(&format!("HOME_URL=\"{}\"\n", profile.identity.homepage));
    }
    if !profile.identity.logo.is_empty() {
        out.push_str(&format!("LOGO={}\n", profile.identity.logo));
    }
    out
}

fn session_command(rootfs: &Path, environment: Option<&str>) -> String {
    let candidates: &[(&str, &str)] = match environment {
        Some("xfce") => &[
            ("startxfce4", "startxfce4"),
            ("xfce4-session", "xfce4-session"),
        ],
        Some("kde") => &[
            ("startplasma-wayland", "startplasma-wayland"),
            ("startplasma-x11", "startplasma-x11"),
        ],
        Some("gnome") => &[("gnome-session", "gnome-session")],
        Some("hyprland") => &[("Hyprland", "Hyprland")],
        Some("sway") => &[("sway", "sway")],
        Some("labwc") => &[("labwc", "labwc")],
        _ => &[
            ("luna-session", "luna-session"),
            ("startxfce4", "startxfce4"),
            ("startplasma-wayland", "startplasma-wayland"),
            ("gnome-session", "gnome-session"),
            ("sway", "sway"),
        ],
    };
    for (binary, command) in candidates {
        if rootfs.join("usr/bin").join(binary).exists()
            || rootfs.join("usr/local/bin").join(binary).exists()
        {
            return (*command).to_owned();
        }
    }
    "luna-session".into()
}

fn hash_password(password: &str, runner: &Runner) -> Result<String> {
    let password = password.trim();
    if password.is_empty() {
        return Ok("!".into());
    }
    let spec = ProcessSpec::new("openssl")
        .arg("passwd")
        .arg("-6")
        .arg("-stdin")
        .stdin(format!("{password}\n"));
    let result = runner.run(&spec)?;
    if result.dry_run {
        return Ok("$6$dryrun$placeholder".into());
    }
    let hash = result.stdout.trim().to_owned();
    if !hash.starts_with("$6$") {
        return Err(LunaError::Command(format!(
            "openssl passwd nie zwrócił hasha SHA-512: {hash:?}"
        )));
    }
    Ok(hash)
}

fn next_uid(passwd: &str) -> u32 {
    let mut max_system = 0;
    let mut used = std::collections::BTreeSet::new();
    for line in passwd.lines() {
        let fields: Vec<&str> = line.split(':').collect();
        if fields.len() >= 3 {
            if let Ok(uid) = fields[2].parse::<u32>() {
                used.insert(uid);
                if uid < 1000 {
                    max_system = max_system.max(uid);
                }
            }
        }
    }
    let mut candidate = 1000u32.max(max_system + 1);
    while used.contains(&candidate) {
        candidate += 1;
    }
    candidate
}

fn ensure_account(
    rootfs: &Path,
    user: &str,
    full_name: &str,
    password: &str,
    groups: &[&str],
    runner: &Runner,
    report: &mut LiveReport,
) -> Result<()> {
    validate_simple_name(user, "użytkownik live")?;
    let passwd_path = rootfs_path(rootfs, Path::new("etc/passwd"))?;
    let group_path = rootfs_path(rootfs, Path::new("etc/group"))?;
    let shadow_path = rootfs_path(rootfs, Path::new("etc/shadow"))?;

    let passwd = std::fs::read_to_string(&passwd_path).unwrap_or_default();
    if passwd.lines().any(|l| l.split(':').next() == Some(user)) {
        report.live_user = Some(user.to_owned());
        return Ok(());
    }
    let uid = next_uid(&passwd);
    let gid = uid;
    let hash = hash_password(password, runner)?;
    if runner.dry_run() {
        report.live_user = Some(user.to_owned());
        report
            .written_files
            .push(format!("[dry-run] konto live {user} (uid {uid})"));
        return Ok(());
    }
    std::fs::create_dir_all(rootfs.join("etc"))?;
    let mut passwd = passwd;
    if passwd.is_empty() {
        passwd.push_str("root:x:0:0:root:/root:/bin/bash\n");
    }
    if !passwd.ends_with('\n') {
        passwd.push('\n');
    }
    let full_name = full_name.replace(':', " ");
    passwd.push_str(&format!(
        "{user}:x:{uid}:{gid}:{full_name}:/home/{user}:/bin/bash\n"
    ));
    std::fs::write(&passwd_path, passwd)?;

    let group = std::fs::read_to_string(&group_path).unwrap_or_default();
    let mut group = group;
    if group.is_empty() {
        group.push_str("root:x:0:\n");
    }
    if !group.ends_with('\n') {
        group.push('\n');
    }
    if !group.lines().any(|l| l.split(':').next() == Some(user)) {
        group.push_str(&format!("{user}:x:{gid}:\n"));
    }
    for extra_group in groups {
        let mut found = false;
        let mut updated = String::new();
        for line in group.lines() {
            let mut fields: Vec<String> = line.split(':').map(str::to_owned).collect();
            if fields.len() >= 4 && fields[0] == *extra_group {
                found = true;
                let mut members: Vec<String> = fields[3]
                    .split(',')
                    .filter(|m| !m.is_empty())
                    .map(str::to_owned)
                    .collect();
                if !members.iter().any(|m| m == user) {
                    members.push(user.to_owned());
                }
                fields[3] = members.join(",");
                updated.push_str(&fields.join(":"));
                updated.push('\n');
            } else {
                updated.push_str(line);
                updated.push('\n');
            }
        }
        if found {
            group = updated;
        }
    }
    std::fs::write(&group_path, group)?;

    let shadow = std::fs::read_to_string(&shadow_path).unwrap_or_default();
    let mut shadow = shadow;
    if !shadow.ends_with('\n') && !shadow.is_empty() {
        shadow.push('\n');
    }
    let days = (chrono::Utc::now().timestamp() / 86400).max(0);
    shadow.push_str(&format!("{user}:{hash}:{days}:0:99999:7:::\n"));
    std::fs::write(&shadow_path, shadow)?;
    let _ = std::fs::set_permissions(&shadow_path, std::fs::Permissions::from_mode(0o600));

    // Katalog domowy + skopiowanie /etc/skel (bez sekretów — skanował je rootfs builder).
    let home_rel = format!("home/{user}");
    let home_dir = rootfs_path(rootfs, Path::new(&home_rel))?;
    std::fs::create_dir_all(&home_dir)?;
    let skel = rootfs.join("etc/skel");
    if skel.is_dir() {
        copy_skel(&skel, &home_dir)?;
    }
    // Best-effort: nadaj katalogowi domowemu i zawartości właściciela live.
    // W testach bez roota chown zwróci EPERM i zostanie zignorowany.
    let _ = std::os::unix::fs::chown(&home_dir, Some(uid), Some(gid));
    for entry in walkdir::WalkDir::new(&home_dir)
        .follow_links(false)
        .into_iter()
        .filter_map(std::result::Result::ok)
    {
        let _ = std::os::unix::fs::chown(entry.path(), Some(uid), Some(gid));
    }
    report.live_user = Some(user.to_owned());
    let _ = runner;
    Ok(())
}

fn copy_skel(src: &Path, dst: &Path) -> Result<()> {
    for entry in walkdir::WalkDir::new(src)
        .follow_links(false)
        .into_iter()
        .filter_map(std::result::Result::ok)
    {
        let relative = match entry.path().strip_prefix(src) {
            Ok(rel) if !rel.as_os_str().is_empty() => rel,
            _ => continue,
        };
        let target = dst.join(relative);
        let meta = std::fs::symlink_metadata(entry.path())?;
        if meta.file_type().is_symlink() {
            continue;
        }
        if meta.is_dir() {
            std::fs::create_dir_all(&target)?;
        } else if meta.is_file() {
            if let Some(parent) = target.parent() {
                std::fs::create_dir_all(parent)?;
            }
            std::fs::copy(entry.path(), &target)?;
        }
    }
    Ok(())
}

fn enable_unit(rootfs: &Path, unit: &str, runner: &Runner, report: &mut LiveReport) -> Result<()> {
    let exists = rootfs.join("usr/lib/systemd/system").join(unit).exists()
        || rootfs.join("lib/systemd/system").join(unit).exists()
        || rootfs.join("etc/systemd/system").join(unit).exists();
    if !exists {
        return Ok(());
    }
    let link_rel = format!("etc/systemd/system/multi-user.target.wants/{unit}");
    let link_path = rootfs_path(rootfs, Path::new(&link_rel))?;
    let target = if rootfs.join("usr/lib/systemd/system").join(unit).exists() {
        format!("/usr/lib/systemd/system/{unit}")
    } else {
        format!("/lib/systemd/system/{unit}")
    };
    if runner.dry_run() {
        report
            .written_files
            .push(format!("[dry-run] symlink {link_rel} -> {target}"));
        return Ok(());
    }
    if let Some(parent) = link_path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let _ = std::fs::remove_file(&link_path);
    std::os::unix::fs::symlink(&target, &link_path)?;
    report.written_files.push(link_rel);
    Ok(())
}

/// Wszystkie pakiety, które muszą się znaleźć w ISO dla wybranego wariantu.
pub fn variant_required_packages(variant: LiveVariant) -> Vec<&'static str> {
    let mut packages: Vec<&'static str> = vec![
        "kernel",
        "systemd",
        "glibc",
        "bash",
        "coreutils",
        "util-linux",
        "pag",
        "pagan-initramfs",
        "dracut",
        "squashfs-tools",
        "grub",
        "e2fsprogs",
        "dosfstools",
    ];
    match variant {
        LiveVariant::Rescue => {
            packages.extend([
                "busybox",
                "shadow",
                "nano",
                "less",
                "iproute2",
                "networkmanager",
            ]);
        }
        LiveVariant::LiveWithInstaller => {
            packages.push("luna-installer");
        }
        LiveVariant::MinimalInstaller => {
            // Minimalne ISO: tylko baza + instalator i narzędzia potrzebne do
            // instalacji z repozytorium (partycjonowanie, systemy plików, sieć).
            // Środowisko graficzne i pakiety użytkowe wybiera się w luna-installer.
            packages.extend([
                "luna-installer",
                "networkmanager",
                "iproute2",
                "rsync",
                "parted",
                "gptfdisk",
                "btrfs-progs",
                "xfsprogs",
                "cryptsetup",
                "syslinux",
                "shadow",
            ]);
        }
        LiveVariant::LiveNoInstaller => {}
    }
    packages.sort();
    packages.dedup();
    packages
}

/// Zapisuje konfigurację Live w rootfs.
pub fn apply_live_config(rootfs: &Path, profile: &Profile, runner: &Runner) -> Result<LiveReport> {
    let mut report = LiveReport::default();
    let live: &LiveConfig = &profile.live;

    // 1. Tożsamość systemu zawsze.
    let os_release = os_release_content(profile);
    write_file(
        rootfs,
        "etc/os-release",
        &os_release,
        Some(0o644),
        runner,
        &mut report,
    )?;
    write_file(
        rootfs,
        "usr/lib/os-release",
        &os_release,
        Some(0o644),
        runner,
        &mut report,
    )?;

    let hostname = if live.hostname.trim().is_empty() {
        profile.identity.hostname.trim()
    } else {
        live.hostname.trim()
    };
    validate_simple_name(hostname, "hostname")?;
    write_file(
        rootfs,
        "etc/hostname",
        &format!("{hostname}\n"),
        None,
        runner,
        &mut report,
    )?;

    let locale = if live.locale.trim().is_empty() {
        &profile.identity.locale
    } else {
        &live.locale
    };
    let keyboard = if live.keyboard_layout.trim().is_empty() {
        &profile.identity.keyboard_layout
    } else {
        &live.keyboard_layout
    };
    write_file(
        rootfs,
        "etc/locale.conf",
        &format!("LANG={locale}\n"),
        None,
        runner,
        &mut report,
    )?;
    write_file(
        rootfs,
        "etc/vconsole.conf",
        &format!("KEYMAP={keyboard}\n"),
        None,
        runner,
        &mut report,
    )?;

    let timezone = if live.timezone.trim().is_empty() {
        &profile.identity.timezone
    } else {
        &live.timezone
    };
    if valid_timezone(timezone) {
        write_symlink(
            rootfs,
            "etc/localtime",
            &format!("/usr/share/zoneinfo/{timezone}"),
            runner,
            &mut report,
        )?;
    } else {
        report
            .warnings
            .push(format!("nieprawidłowa strefa czasowa: {timezone}"));
    }

    // fstab: live montuje root z medium; instalator wygeneruje docelowy.
    write_file(
        rootfs,
        "etc/fstab",
        "# Generated by Luna-ISO. Live boot uses dmsquash-live; installer rewrites this file.\n",
        None,
        runner,
        &mut report,
    )?;

    if !live.enabled {
        return Ok(report);
    }

    // 2. Marker live + konfiguracja dracut (dmsquash-live + overlayfs).
    let marker = format!(
        "format=luna-iso/1\nvariant={:?}\nlive_user={}\npersistence={}\nresolution={}\n",
        live.variant, live.live_user, live.persistence, live.resolution
    );
    write_file(rootfs, "etc/luna/live", &marker, None, runner, &mut report)?;

    let mut dracut_conf = String::from(
        "add_dracutmodules+=\" dmsquash-live overlayfs \"\nfilesystems+=\" squashfs overlay \"\n",
    );
    if live.hardware_detect {
        dracut_conf.push_str("add_drivers+=\" overlay squashfs loop isofs \"\n");
    }
    write_file(
        rootfs,
        "etc/dracut.conf.d/50-luna-live.conf",
        &dracut_conf,
        None,
        runner,
        &mut report,
    )?;

    // 3. Użytkownik live.
    if !runner.dry_run() {
        std::fs::create_dir_all(rootfs.join("etc").join("luna"))?;
    }
    ensure_account(
        rootfs,
        &live.live_user,
        &live.live_user_full_name,
        &live.live_password,
        &[
            "wheel",
            "sudo",
            "video",
            "render",
            "input",
            "audio",
            "networkmanager",
            "lp",
            "scanner",
            "bluetooth",
        ],
        runner,
        &mut report,
    )?;

    // 4. Autologin.
    let has_greetd = rootfs.join("etc/greetd").is_dir()
        || rootfs.join("usr/bin/greetd").exists()
        || rootfs.join("usr/sbin/greetd").exists();
    let command = session_command(rootfs, None);
    if live.autologin {
        if has_greetd {
            let config = format!(
                "[terminal]\nvt = 7\n\n[default_session]\ncommand = \"luna-greeter-session\"\nuser = \"greeter\"\n\n[initial_session]\ncommand = \"{command}\"\nuser = \"{}\"\n",
                live.live_user
            );
            write_file(
                rootfs,
                "etc/greetd/config.toml",
                &config,
                None,
                runner,
                &mut report,
            )?;
            report.autologin_command = Some(command.clone());
        } else {
            let config = format!(
                "[Service]\nExecStart=\nExecStart=-/usr/bin/agetty --autologin {} --noclear %I $TERM\n",
                live.live_user
            );
            write_file(
                rootfs,
                "etc/systemd/system/getty@tty1.service.d/autologin.conf",
                &config,
                None,
                runner,
                &mut report,
            )?;
            report.autologin_command = Some(command.clone());
        }
    } else if has_greetd {
        let config = String::from(
            "[terminal]\nvt = 7\n\n[default_session]\ncommand = \"luna-greeter-session\"\nuser = \"greeter\"\n",
        );
        write_file(
            rootfs,
            "etc/greetd/config.toml",
            &config,
            None,
            runner,
            &mut report,
        )?;
    }

    // 5. Usługi.
    if live.autostart_services {
        let _ = enable_unit(rootfs, "NetworkManager.service", runner, &mut report);
        let _ = enable_unit(rootfs, "greetd.service", runner, &mut report);
        let _ = enable_unit(rootfs, "systemd-timesyncd.service", runner, &mut report);
        let _ = enable_unit(rootfs, "bluetooth.service", runner, &mut report);
    }

    // 6. Logo / tapeta.
    if !live.logo.trim().is_empty() {
        let source = Path::new(&live.logo);
        if source.is_file() {
            let dest = rootfs_path(rootfs, Path::new("usr/share/luna-iso/logo"))?;
            if runner.dry_run() {
                report.written_files.push(format!(
                    "[dry-run] logo {} -> {}",
                    source.display(),
                    dest.display()
                ));
            } else {
                if let Some(parent) = dest.parent() {
                    std::fs::create_dir_all(parent)?;
                }
                std::fs::copy(source, &dest)?;
                report.written_files.push("usr/share/luna-iso/logo".into());
            }
        } else {
            report
                .warnings
                .push(format!("logo {} nie istnieje", source.display()));
        }
    }
    if !live.wallpaper.trim().is_empty() {
        let source = Path::new(&live.wallpaper);
        if source.is_file() {
            let dest = rootfs_path(
                rootfs,
                Path::new("usr/share/backgrounds/luna-iso-wallpaper"),
            )?;
            if runner.dry_run() {
                report.written_files.push(format!(
                    "[dry-run] tapeta {} -> {}",
                    source.display(),
                    dest.display()
                ));
            } else {
                if let Some(parent) = dest.parent() {
                    std::fs::create_dir_all(parent)?;
                }
                std::fs::copy(source, &dest)?;
                report
                    .written_files
                    .push("usr/share/backgrounds/luna-iso-wallpaper".into());
            }
        } else {
            report
                .warnings
                .push(format!("tapeta {} nie istnieje", source.display()));
        }
    }

    runner.log(
        LogLevel::Info,
        format!(
            "Live: wariant {:?}, użytkownik {}, autologin {}",
            live.variant, live.live_user, live.autologin
        ),
    );
    Ok(report)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::profiles::{Identity, Profile};

    fn profile() -> Profile {
        let mut profile = Profile::default();
        profile.identity = Identity {
            name: "Test OS".into(),
            id: "testos".into(),
            version: "1.2".into(),
            version_id: "1.2".into(),
            pretty_name: "Test OS 1.2".into(),
            hostname: "test-host".into(),
            locale: "pl_PL.UTF-8".into(),
            timezone: "Europe/Warsaw".into(),
            keyboard_layout: "pl".into(),
            ..Identity::default()
        };
        profile.live.live_user = "lunauser".into();
        profile.live.locale = "pl_PL.UTF-8".into();
        profile.live.timezone = "Europe/Warsaw".into();
        profile.live.keyboard_layout = "pl".into();
        profile.live.hostname = "luna-test".into();
        profile.live.autologin = true;
        profile
    }

    #[test]
    fn writes_identity_and_live_marker() {
        let rootfs = tempfile::tempdir_in("/var/tmp").unwrap();
        let runner = Runner::new(false, None, None);
        let report = apply_live_config(rootfs.path(), &profile(), &runner).unwrap();
        let os_release = std::fs::read_to_string(rootfs.path().join("etc/os-release")).unwrap();
        assert!(os_release.contains("ID=testos"));
        assert!(os_release.contains("PRETTY_NAME=\"Test OS 1.2\""));
        assert!(rootfs.path().join("etc/luna/live").exists());
        assert!(rootfs.path().join("etc/hostname").exists());
        assert_eq!(
            std::fs::read_to_string(rootfs.path().join("etc/hostname"))
                .unwrap()
                .trim(),
            "luna-test"
        );
        assert!(report.live_user.as_deref() == Some("lunauser"));
        let passwd = std::fs::read_to_string(rootfs.path().join("etc/passwd")).unwrap();
        assert!(passwd.contains("lunauser:"));
        let shadow = std::fs::read_to_string(rootfs.path().join("etc/shadow")).unwrap();
        // Brak hasła => zablokowane konto.
        assert!(shadow.contains("lunauser:!:"));
        assert!(
            rootfs
                .path()
                .join("etc/dracut.conf.d/50-luna-live.conf")
                .exists()
        );
    }

    #[test]
    fn minimal_variant_includes_installer_tools() {
        let list = variant_required_packages(LiveVariant::MinimalInstaller);
        assert!(list.contains(&"luna-installer"));
        assert!(list.contains(&"networkmanager"));
        assert!(list.contains(&"parted"));
        assert!(list.contains(&"btrfs-progs"));
        assert!(!list.contains(&"luna-desktop"));
    }

    #[test]
    fn dry_run_writes_nothing() {
        let rootfs = tempfile::tempdir_in("/var/tmp").unwrap();
        let runner = Runner::new(true, None, None);
        let report = apply_live_config(rootfs.path(), &profile(), &runner).unwrap();
        assert!(!rootfs.path().join("etc/os-release").exists());
        assert!(!report.written_files.is_empty());
    }

    #[test]
    fn variant_packages_include_installer_when_requested() {
        let list = variant_required_packages(LiveVariant::LiveWithInstaller);
        assert!(list.contains(&"luna-installer"));
        let rescue = variant_required_packages(LiveVariant::Rescue);
        assert!(rescue.contains(&"busybox"));
    }
}
