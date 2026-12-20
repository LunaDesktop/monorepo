//! Tryb Snapshot: kopia bieżącego systemu do rootfs z twardymi wykluczeniami,
//! sanityzacją kont i bez kopiowania sekretów/montowanych filesystemów.

use std::path::{Path, PathBuf};

use crate::core::{LogLevel, LunaError, ProcessSpec, Result, Runner, find_trusted};
use crate::security::assert_safe_rootfs;
use crate::utils::validate_relative_path;

/// Wzorce, które MUSZĄ znaleźć się w każdym snapshotcie.
/// (Ścieżki względem katalogu głównego źródła).
pub const MANDATORY_EXCLUDES: &[&str] = &[
    "/proc/*",
    "/sys/*",
    "/dev/*",
    "/run/*",
    "/tmp/*",
    "/var/tmp/*",
    "/mnt/*",
    "/media/*",
    "/lost+found",
    "/home/*",
    "/root/*",
    "/swapfile",
    "/swap/*",
    "/var/cache/*",
    "/var/log/*",
    "/boot/efi/*",
    "/.pag_snapshots/*",
    "/.deployments/*",
    "/.pag_staging/*",
    "/var/lib/pag/files.db*",
    "/var/lib/pag/pag.lock",
    "/var/lib/pag/history.json",
    "/var/lib/pag/snapshots.json",
    "/var/lib/pag/deployments.json",
    "/etc/NetworkManager/system-connections/*",
    "/var/lib/NetworkManager/*",
    "/etc/ssh/ssh_host_*",
    "/var/lib/systemd/random-seed",
    "/etc/machine-id",
    "/var/lib/dbus/machine-id",
    "/etc/shadow",
    "/etc/gshadow",
    "/etc/shadow-",
    "/etc/gshadow-",
    "/etc/passwd-",
    "/etc/group-",
];

/// Wzorce sekretów (dodatkowa ochrona, choć /home jest wykluczone).
pub const SECRET_EXCLUDES: &[&str] = &[
    "*.key",
    "*.pem",
    "*.p12",
    "*.pfx",
    "*.kdbx",
    "id_rsa",
    "id_ed25519",
    "id_ecdsa",
    "known_hosts",
    "authorized_keys",
    "*.sqlite",
    "Cookies",
    "cookies.sqlite",
    "Login Data",
    "logins.json",
    "key4.db",
    "cert9.db",
];

#[derive(Debug, Clone)]
pub struct SnapshotPlan {
    pub source_root: PathBuf,
    pub excludes: Vec<String>,
    pub excluded_mounts: Vec<String>,
}

impl SnapshotPlan {
    /// Buduje plan snapshotu: twarde wykluczenia + wykryte punkty montowania.
    pub fn for_system(source_root: &Path) -> Result<Self> {
        let mut excludes: Vec<String> =
            MANDATORY_EXCLUDES.iter().map(|s| (*s).to_owned()).collect();
        excludes.extend(SECRET_EXCLUDES.iter().map(|s| (*s).to_owned()));

        let excluded_mounts = if source_root == Path::new("/") {
            detect_other_mounts()
        } else {
            Vec::new()
        };
        for mount in &excluded_mounts {
            let pattern = format!("/{}", mount.trim_start_matches('/'));
            if !excludes.contains(&pattern) {
                excludes.push(pattern);
            }
        }
        let plan = Self {
            source_root: source_root.to_path_buf(),
            excludes,
            excluded_mounts,
        };
        plan.validate()?;
        Ok(plan)
    }

    pub fn validate(&self) -> Result<()> {
        if !self.source_root.is_dir() {
            return Err(LunaError::Validation(format!(
                "źródło snapshotu nie istnieje: {}",
                self.source_root.display()
            )));
        }
        for pattern in &self.excludes {
            if pattern == "/" || pattern.is_empty() {
                return Err(LunaError::Security(
                    "wykluczenie '/' jest zabronione w snapshotcie".into(),
                ));
            }
            if pattern.contains('\n') || pattern.contains('\0') {
                return Err(LunaError::Security(
                    "nieprawidłowy wzorzec wykluczenia".into(),
                ));
            }
        }
        for mandatory in MANDATORY_EXCLUDES {
            if !self.excludes.iter().any(|e| e == mandatory) {
                return Err(LunaError::Security(format!(
                    "brak obowiązkowego wykluczenia snapshotu: {mandatory}"
                )));
            }
        }
        Ok(())
    }
}

fn detect_other_mounts() -> Vec<String> {
    let mut mounts = Vec::new();
    let Ok(content) = std::fs::read_to_string("/proc/self/mountinfo") else {
        return mounts;
    };
    for line in content.lines() {
        let mut parts = line.split_whitespace();
        let _id = parts.next();
        let _parent = parts.next();
        let _dev = parts.next();
        let _root = parts.next();
        let Some(mount) = parts.nth(0) else { continue };
        if mount == "/"
            || mount.starts_with("/proc")
            || mount.starts_with("/sys")
            || mount.starts_with("/dev")
            || mount.starts_with("/run")
            || mount.starts_with("/tmp")
            || mount.starts_with("/var/tmp")
        {
            continue;
        }
        let unescaped = mount
            .replace("\\040", " ")
            .replace("\\011", "\t")
            .replace("\\012", "\n")
            .replace("\\134", "\\");
        if !mounts.contains(&unescaped) {
            mounts.push(unescaped);
        }
    }
    mounts.sort();
    mounts
}

/// Kopiuje system źródłowy do rootfs z użyciem rsync (bez powłoki).
pub fn copy_snapshot(plan: &SnapshotPlan, rootfs: &Path, runner: &Runner) -> Result<()> {
    if !runner.dry_run() {
        assert_safe_rootfs(rootfs)?;
    }
    let rsync = find_trusted("rsync").ok_or_else(|| LunaError::MissingTool("rsync".into()))?;
    let source = format!("{}/", plan.source_root.display());
    let target = format!("{}/", rootfs.display());

    let mut spec = ProcessSpec::new(rsync.to_string_lossy().as_ref())
        .arg("-aHAXx")
        .arg("--numeric-ids")
        .arg("--delete")
        .arg("--info=progress2")
        .arg("--no-inc-recursive");
    for exclude in &plan.excludes {
        spec = spec.arg("--exclude").arg(exclude);
    }
    spec = spec.arg(&source).arg(&target);
    runner.log(
        LogLevel::Info,
        format!(
            "Snapshot: {} wykluczeń, źródło {} -> {}",
            plan.excludes.len(),
            plan.source_root.display(),
            rootfs.display()
        ),
    );
    runner.run(&spec)?;
    Ok(())
}

/// Tworzy bezpieczne, pozbawione haseł `/etc/passwd`, `/etc/group` i
/// `/etc/shadow` w rootfs (konta systemowe UID < 1000, zablokowane hasła).
pub fn sanitize_accounts(source_root: &Path, rootfs: &Path, runner: &Runner) -> Result<()> {
    if runner.dry_run() {
        runner.log(
            LogLevel::Info,
            format!(
                "[dry-run] sanityzacja kont w {}",
                rootfs.join("etc").display()
            ),
        );
        return Ok(());
    }
    let passwd = std::fs::read_to_string(source_root.join("etc/passwd")).unwrap_or_default();
    let group = std::fs::read_to_string(source_root.join("etc/group")).unwrap_or_default();
    let etc = rootfs.join("etc");
    std::fs::create_dir_all(&etc)?;

    let mut filtered_passwd = String::new();
    let mut shadow = String::new();
    for line in passwd.lines() {
        let fields: Vec<&str> = line.split(':').collect();
        if fields.len() < 7 {
            continue;
        }
        let uid: u32 = fields[2].parse().unwrap_or(1000);
        if uid >= 1000 {
            continue;
        }
        filtered_passwd.push_str(line);
        filtered_passwd.push('\n');
        shadow.push_str(&format!("{}:!:::::::\n", fields[0]));
    }
    let mut filtered_group = String::new();
    for line in group.lines() {
        let fields: Vec<&str> = line.split(':').collect();
        if fields.len() < 4 {
            continue;
        }
        let gid: u32 = fields[2].parse().unwrap_or(1000);
        if gid >= 1000 {
            // Usuwamy użytkowników UID>=1000 z listy członków grup systemowych.
            filtered_group.push_str(&format!("{}:{}:{}:\n", fields[0], fields[1], fields[2]));
        } else {
            let members: Vec<&str> = fields[3]
                .split(',')
                .filter(|m| {
                    let m = m.trim();
                    if m.is_empty() {
                        return false;
                    }
                    passwd.lines().any(|p| {
                        let pf: Vec<&str> = p.split(':').collect();
                        pf.len() >= 7
                            && pf[0] == m
                            && pf[2].parse::<u32>().map(|u| u < 1000).unwrap_or(false)
                    })
                })
                .collect();
            filtered_group.push_str(&format!(
                "{}:{}:{}:{}\n",
                fields[0],
                fields[1],
                fields[2],
                members.join(",")
            ));
        }
    }
    std::fs::write(etc.join("passwd"), filtered_passwd)?;
    std::fs::write(etc.join("group"), filtered_group)?;
    std::fs::write(etc.join("shadow"), shadow)?;
    std::fs::write(etc.join("gshadow"), "")?;
    let _ = std::fs::set_permissions(
        &etc.join("shadow"),
        std::os::unix::fs::PermissionsExt::from_mode(0o600),
    );
    runner.log(
        LogLevel::Info,
        "Snapshot: konta UID/GID >= 1000 usunięte, hasła zablokowane",
    );
    Ok(())
}

/// Lista plików systemowych, które w snapshotcie są odtwarzane od zera.
pub fn snapshot_replaced_files() -> &'static [&'static str] {
    &[
        "/etc/os-release",
        "/etc/hostname",
        "/etc/locale.conf",
        "/etc/vconsole.conf",
        "/etc/localtime",
        "/etc/passwd",
        "/etc/group",
        "/etc/shadow",
        "/etc/gshadow",
        "/etc/fstab",
        "/etc/luna/live",
    ]
}

/// Waliduje listę wykluczeń snapshotu (do testów i preflight).
pub fn validate_excludes(excludes: &[String]) -> Result<()> {
    for pattern in excludes {
        if pattern.is_empty() || pattern == "/" || pattern == "/*" {
            return Err(LunaError::Security(format!(
                "zbyt szerokie wykluczenie: {pattern:?}"
            )));
        }
        // Wzorce wykluczeń nie są ścieżkami do zapisu; wymagamy tylko braku
        // znaków kontrolnych i prób wyjścia przez `../` (rsync i tak kotwiczy
        // wzorce, ale odrzucamy oczywiste pomyłki).
        if pattern.contains("..") || pattern.contains('\0') || pattern.contains('\n') {
            return Err(LunaError::Security(format!(
                "niebezpieczny wzorzec wykluczenia: {pattern:?}"
            )));
        }
    }
    Ok(())
}

/// Pomocniczo: czy ścieżka względna jest w snapshotcie wykluczona.
pub fn is_excluded(plan: &SnapshotPlan, relative: &str) -> bool {
    let relative = relative.trim_start_matches('/');
    plan.excludes.iter().any(|pattern| {
        let pattern = pattern.trim_start_matches('/');
        if let Some(prefix) = pattern.strip_suffix("/*") {
            relative == prefix || relative.starts_with(&format!("{prefix}/"))
        } else if let Some(prefix) = pattern.strip_suffix('*') {
            relative.starts_with(prefix) || relative.ends_with(prefix.trim_end_matches('/'))
        } else {
            relative == pattern || relative.starts_with(&format!("{pattern}/"))
        }
    })
}

/// Weryfikuje brak montowanych filesystemów i ścieżek hosta w rootfs.
pub fn validate_rootfs_isolation(rootfs: &Path) -> Result<()> {
    for forbidden in ["proc", "sys", "dev", "run"] {
        let dir = rootfs.join(forbidden);
        if dir.is_dir() {
            if let Ok(mut entries) = std::fs::read_dir(&dir) {
                if entries.next().is_some() {
                    return Err(LunaError::Security(format!(
                        "katalog /{forbidden} w rootfs nie jest pusty — montowany filesystem lub dane hosta?"
                    )));
                }
            }
        }
    }
    let _ = validate_relative_path(Path::new("etc"));
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plan_has_mandatory_excludes() {
        let plan = SnapshotPlan::for_system(Path::new("/")).unwrap();
        for mandatory in MANDATORY_EXCLUDES {
            assert!(
                plan.excludes.iter().any(|e| e == mandatory),
                "brak {mandatory}"
            );
        }
        assert!(is_excluded(&plan, "proc/1/status"));
        assert!(is_excluded(&plan, "home/user/.bashrc"));
        assert!(is_excluded(&plan, "var/lib/pag/files.db"));
        assert!(!is_excluded(&plan, "usr/bin/bash"));
        assert!(!is_excluded(&plan, "etc/os-release"));
    }

    #[test]
    fn validate_rejects_dangerous_patterns() {
        assert!(validate_excludes(&["/".into()]).is_err());
        assert!(validate_excludes(&["/../etc".into()]).is_err());
        assert!(validate_excludes(&["/proc/*".into()]).is_ok());
    }

    #[test]
    fn sanitizes_accounts_without_host_hashes() {
        let src = tempfile::tempdir().unwrap();
        let rootfs = tempfile::tempdir_in("/var/tmp").unwrap();
        std::fs::create_dir_all(src.path().join("etc")).unwrap();
        std::fs::write(
            src.path().join("etc/passwd"),
            "root:x:0:0:root:/root:/bin/bash\nsystemd-network:x:998:998::/:/usr/sbin/nologin\nuser:x:1000:1000:User:/home/user:/bin/bash\n",
        )
        .unwrap();
        std::fs::write(
            src.path().join("etc/group"),
            "root:x:0:\nusers:x:1000:user\n",
        )
        .unwrap();
        let runner = Runner::new(false, None, None);
        sanitize_accounts(src.path(), rootfs.path(), &runner).unwrap();
        let passwd = std::fs::read_to_string(rootfs.path().join("etc/passwd")).unwrap();
        assert!(passwd.contains("root:"));
        assert!(passwd.contains("systemd-network"));
        assert!(!passwd.contains("user:"));
        let shadow = std::fs::read_to_string(rootfs.path().join("etc/shadow")).unwrap();
        assert!(!shadow.contains('$'));
        assert!(shadow.lines().all(|l| l.contains(":!:")));
    }

    #[test]
    fn detects_mounted_dirs_in_rootfs() {
        let rootfs = tempfile::tempdir_in("/var/tmp").unwrap();
        assert!(validate_rootfs_isolation(rootfs.path()).is_ok());
        std::fs::create_dir_all(rootfs.path().join("proc/1")).unwrap();
        std::fs::write(rootfs.path().join("proc/1/status"), b"x").unwrap();
        assert!(validate_rootfs_isolation(rootfs.path()).is_err());
    }
}
