//! RootFS Builder (MVP): plan pakietów, instalacja do izolowanego rootfs,
//! konfiguracja Live i walidacja.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::core::{LogLevel, LunaError, Result, Runner};
use crate::live;
use crate::packages::model::{PackageCatalog, PackageRecord};
use crate::packages::{self, PackageManagerBackend, ResolutionPlan};
use crate::profiles::{BuildMode, Profile};
use crate::security::{assert_safe_rootfs, rootfs_path, sensitive_reason};
use crate::snapshot::{self, SnapshotPlan};
use crate::utils::{dir_size, validate_relative_path};

#[derive(Debug, Clone)]
pub struct RootfsLayout {
    pub work_dir: PathBuf,
    pub rootfs: PathBuf,
    pub iso_dir: PathBuf,
    pub cache_dir: PathBuf,
    pub tmp_dir: PathBuf,
}

impl RootfsLayout {
    pub fn new(work_dir: impl Into<PathBuf>) -> Self {
        let work_dir = work_dir.into();
        Self {
            rootfs: work_dir.join("rootfs"),
            iso_dir: work_dir.join("iso"),
            cache_dir: work_dir.join("cache"),
            tmp_dir: work_dir.join("tmp"),
            work_dir,
        }
    }

    pub fn create_dirs(&self) -> Result<()> {
        std::fs::create_dir_all(&self.rootfs)?;
        std::fs::create_dir_all(&self.iso_dir)?;
        std::fs::create_dir_all(&self.cache_dir)?;
        std::fs::create_dir_all(&self.tmp_dir)?;
        Ok(())
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct PackagePlan {
    pub requested: Vec<String>,
    pub to_install: Vec<String>,
    pub excluded_from_snapshot: Vec<String>,
    pub notes: Vec<String>,
    pub missing: Vec<String>,
    pub conflicts: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ValidationCheck {
    pub name: String,
    pub ok: bool,
    pub detail: String,
    pub warning_only: bool,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ValidationReport {
    pub checks: Vec<ValidationCheck>,
}

impl ValidationReport {
    pub fn ok(&self) -> bool {
        self.checks.iter().all(|c| c.ok || c.warning_only)
    }

    pub fn failures(&self) -> Vec<&ValidationCheck> {
        self.checks
            .iter()
            .filter(|c| !c.ok && !c.warning_only)
            .collect()
    }

    pub fn add(&mut self, name: &str, ok: bool, detail: impl Into<String>) {
        self.checks.push(ValidationCheck {
            name: name.to_owned(),
            ok,
            detail: detail.into(),
            warning_only: false,
        });
    }

    pub fn add_warning(&mut self, name: &str, ok: bool, detail: impl Into<String>) {
        self.checks.push(ValidationCheck {
            name: name.to_owned(),
            ok,
            detail: detail.into(),
            warning_only: true,
        });
    }
}

pub struct RootfsRequest<'a> {
    pub profile: &'a Profile,
    pub catalog: &'a PackageCatalog,
    pub backend: &'a dyn PackageManagerBackend,
    pub layout: &'a RootfsLayout,
    pub runner: &'a Runner,
}

#[derive(Debug, Clone, Default)]
pub struct RootfsBuildResult {
    pub package_plan: PackagePlan,
    pub installed: Vec<String>,
    pub validation: ValidationReport,
    pub notes: Vec<String>,
    pub snapshot_used: bool,
}

/// Rdzenie krytyczne pomijane w minimalnym ISO instalacyjnym: metapakiet
/// pulpitu i powłoka Luna. Reszta krytycznego stacku (kompozytor, greeter,
/// instalator, baza) zostaje, żeby live dało się uruchomić.
fn minimal_critical_skipped(name: &str) -> bool {
    matches!(name, "luna-desktop" | "luna")
}

/// Czy pakiet jest krytyczny tylko przez pominięty rdzeń pulpitu.
pub fn minimal_skipped_critical(analyzed: &crate::packages::AnalyzedPackage) -> bool {
    let reason = analyzed.critical_reason.as_deref();
    let root = reason
        .and_then(|reason| reason.strip_prefix("Required by critical package "))
        .unwrap_or(analyzed.record.name.as_str());
    minimal_critical_skipped(root)
}

/// Wyznacza ostateczny zbiór pakietów do rootfs i plan instalacji.
pub fn plan_packages(profile: &Profile, catalog: &PackageCatalog) -> (PackagePlan, ResolutionPlan) {
    let mut selected: BTreeSet<String> = profile.packages.selected.iter().cloned().collect();
    let minimal_iso = profile.live.enabled
        && profile.live.variant == crate::profiles::LiveVariant::MinimalInstaller;
    let installed: BTreeSet<String> = catalog
        .records
        .iter()
        .filter(|r| r.installed)
        .map(|r| r.name.clone())
        .collect();
    if selected.is_empty() {
        if minimal_iso {
            for pkg in live::variant_required_packages(profile.live.variant) {
                if catalog.find_record(pkg).is_some() {
                    selected.insert(pkg.to_owned());
                }
            }
        } else {
            selected = installed.clone();
        }
    }
    for excluded in &profile.packages.excluded {
        if crate::packages::scanner::critical_root_reason(excluded).is_none()
            || (minimal_iso && minimal_critical_skipped(excluded))
        {
            selected.remove(excluded);
        }
    }
    for analyzed in &catalog.analyzed {
        if minimal_iso && minimal_skipped_critical(analyzed) {
            selected.remove(&analyzed.record.name);
            continue;
        }
        if analyzed.critical {
            if analyzed.record.installed
                || (profile.base.mode == BuildMode::Rebuild && analyzed.record.available)
            {
                selected.insert(analyzed.record.name.clone());
            }
        }
    }
    let mut notes = Vec::new();
    if profile.live.enabled {
        for pkg in live::variant_required_packages(profile.live.variant) {
            if catalog.find_record(pkg).is_some() {
                selected.insert(pkg.to_owned());
            }
        }
    }

    let requested: Vec<String> = selected.iter().cloned().collect();
    let resolution = if profile.packages.auto_resolve {
        packages::resolve(&catalog.records, &requested)
    } else {
        let records: Vec<PackageRecord> = requested
            .iter()
            .filter_map(|name| catalog.find_record(name).cloned())
            .collect();
        ResolutionPlan {
            requested: requested.clone(),
            ordered: requested.clone(),
            packages: records,
            ..Default::default()
        }
    };

    let mut to_install: Vec<String> = Vec::new();
    for record in &resolution.packages {
        match profile.base.mode {
            BuildMode::Rebuild => to_install.push(record.name.clone()),
            BuildMode::Snapshot => {
                if !record.installed {
                    to_install.push(record.name.clone());
                }
            }
        }
    }

    let resolved_names: BTreeSet<String> =
        resolution.packages.iter().map(|r| r.name.clone()).collect();
    let mut excluded_from_snapshot: Vec<String> = Vec::new();
    if profile.base.mode == BuildMode::Snapshot {
        for name in &installed {
            let skipped_critical = minimal_iso && minimal_critical_skipped(name);
            if !resolved_names.contains(name)
                && (crate::packages::scanner::critical_root_reason(name).is_none()
                    || skipped_critical)
            {
                excluded_from_snapshot.push(name.clone());
            }
        }
        excluded_from_snapshot.sort();
    }

    let missing: Vec<String> = resolution
        .missing
        .iter()
        .map(|m| format!("{} wymaga {}", m.package, m.dependency))
        .chain(
            resolution
                .unknown_requested
                .iter()
                .map(|n| format!("nieznany pakiet {n}")),
        )
        .collect();
    let conflicts: Vec<String> = resolution
        .conflicts
        .iter()
        .map(|c| format!("{} <-> {}: {}", c.package, c.conflicts_with, c.reason))
        .collect();

    if profile.base.mode == BuildMode::Rebuild {
        for record in &resolution.packages {
            if !record.available {
                notes.push(format!(
                    "paczka {} jest tylko lokalna (brak w repozytorium) — niedostępna w trybie Rebuild",
                    record.name
                ));
            }
        }
    }

    let plan = PackagePlan {
        requested,
        to_install,
        excluded_from_snapshot,
        notes,
        missing,
        conflicts,
    };
    (plan, resolution)
}

fn create_minimal_skeleton(rootfs: &Path) -> Result<()> {
    for dir in [
        "etc",
        "usr/bin",
        "usr/sbin",
        "usr/lib",
        "usr/share",
        "usr/local/bin",
        "var/lib",
        "var/cache",
        "var/log",
        "var/tmp",
        "tmp",
        "home",
        "root",
        "boot",
        "proc",
        "sys",
        "dev",
        "run",
        "opt",
        "srv",
        "mnt",
        "media",
        "etc/skel",
    ] {
        std::fs::create_dir_all(rootfs.join(dir))?;
    }
    let links: &[(&str, &str)] = &[
        ("bin", "usr/bin"),
        ("sbin", "usr/sbin"),
        ("lib", "usr/lib"),
        ("lib64", "usr/lib"),
    ];
    for (link, target) in links {
        let link_path = rootfs.join(link);
        if !link_path.exists() {
            std::os::unix::fs::symlink(target, &link_path)?;
        }
    }
    Ok(())
}

fn remove_file_safely(rootfs: &Path, host_path: &str, runner: &Runner, removed: &mut usize) {
    let trimmed = host_path.trim_start_matches('/');
    if trimmed.is_empty() {
        return;
    }
    let rel = Path::new(trimmed);
    if validate_relative_path(rel).is_err() {
        return;
    }
    let Ok(target) = rootfs_path(rootfs, rel) else {
        return;
    };
    let Ok(meta) = std::fs::symlink_metadata(&target) else {
        return;
    };
    if meta.is_dir() && !meta.file_type().is_symlink() {
        return;
    }
    if runner.dry_run() {
        runner.log(
            LogLevel::Info,
            format!("[dry-run] usunięcie pliku pakietu {}", rel.display()),
        );
        *removed += 1;
        return;
    }
    if std::fs::remove_file(&target).is_ok() {
        *removed += 1;
    }
}

fn write_pag_state(
    rootfs: &Path,
    profile: &Profile,
    catalog: &PackageCatalog,
    plan: &PackagePlan,
    resolution: &ResolutionPlan,
    runner: &Runner,
) -> Result<()> {
    if catalog.backend_id != "pag" {
        return Ok(());
    }
    let installed_path = rootfs.join("var/lib/pag/installed.json");
    let world_path = rootfs.join("var/lib/pag/world");
    let repos_conf = rootfs.join("etc/pag/repos.conf");
    let trusted_path = rootfs.join("etc/pag/trusted.json");

    let mut installed_map: serde_json::Map<String, serde_json::Value> =
        match std::fs::read_to_string(&installed_path) {
            Ok(content) if !content.trim().is_empty() => {
                serde_json::from_str::<serde_json::Map<String, serde_json::Value>>(&content)
                    .unwrap_or_default()
            }
            _ => serde_json::Map::new(),
        };

    if profile.base.mode == BuildMode::Snapshot {
        for excluded in &plan.excluded_from_snapshot {
            installed_map.remove(excluded);
        }
    }

    let final_names: BTreeSet<String> = match profile.base.mode {
        BuildMode::Rebuild => resolution.packages.iter().map(|r| r.name.clone()).collect(),
        BuildMode::Snapshot => {
            let mut names: BTreeSet<String> = catalog
                .records
                .iter()
                .filter(|r| r.installed)
                .map(|r| r.name.clone())
                .collect();
            for excluded in &plan.excluded_from_snapshot {
                names.remove(excluded);
            }
            for package in &resolution.packages {
                names.insert(package.name.clone());
            }
            names
        }
    };

    let now = chrono::Utc::now().to_rfc3339();
    for record in &resolution.packages {
        if !final_names.contains(&record.name) {
            continue;
        }
        let entry = serde_json::json!({
            "version": record.version,
            "release": record.release.clone().unwrap_or_else(|| "1".into()),
            "description": record.description,
            "dependencies": record.dependencies,
            "size_bytes": record.size_bytes,
            "sha256": record.sha256,
            "installed_at": now,
            "repo": record.repository,
            "provides": record.provides,
        });
        installed_map.insert(record.name.clone(), entry);
    }

    if runner.dry_run() {
        runner.log(
            LogLevel::Info,
            format!(
                "[dry-run] zapis bazy PAG ({} pakietów) w {}",
                installed_map.len(),
                installed_path.display()
            ),
        );
    } else {
        if let Some(parent) = installed_path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        std::fs::write(
            &installed_path,
            serde_json::to_string_pretty(&installed_map)?,
        )?;
        let world_content = plan.requested.join("\n") + "\n";
        std::fs::write(&world_path, world_content)?;

        std::fs::create_dir_all(rootfs.join("etc/pag/repos"))?;
        let mut repo_lines = String::new();
        let mut trusted = serde_json::Map::new();
        for repo in &profile.base.repositories {
            if !repo.enabled {
                continue;
            }
            repo_lines.push_str(&repo.url);
            repo_lines.push('\n');
            if let Some(fingerprint) = &repo.trusted_fingerprint {
                trusted.insert(
                    repo.url.clone(),
                    serde_json::Value::String(fingerprint.clone()),
                );
            }
        }
        std::fs::write(&repos_conf, repo_lines)?;
        if !trusted.is_empty() {
            std::fs::write(
                &trusted_path,
                serde_json::to_string_pretty(&serde_json::Value::Object(trusted))?,
            )?;
        }
    }
    Ok(())
}

fn copy_extra_files(profile: &Profile, rootfs: &Path, runner: &Runner) -> Result<Vec<String>> {
    let mut copied = Vec::new();
    for extra in &profile.extra_files {
        let source = &extra.source;
        if !source.exists() {
            if extra.optional {
                continue;
            }
            return Err(LunaError::Validation(format!(
                "dodatkowy plik nie istnieje: {}",
                source.display()
            )));
        }
        if !source.is_absolute() {
            return Err(LunaError::Security(format!(
                "źródło dodatkowego pliku musi być absolutne: {}",
                source.display()
            )));
        }
        let destination_rel = Path::new(&extra.destination);
        validate_relative_path(destination_rel)?;
        let target_base = rootfs_path(rootfs, destination_rel)?;
        let entries: Vec<PathBuf> = if source.is_dir() {
            walkdir::WalkDir::new(source)
                .follow_links(false)
                .into_iter()
                .filter_map(std::result::Result::ok)
                .map(|e| e.into_path())
                .collect()
        } else {
            vec![source.clone()]
        };
        for entry in entries {
            let rel = if source.is_dir() {
                match entry.strip_prefix(source) {
                    Ok(r) if !r.as_os_str().is_empty() => r,
                    _ => continue,
                }
            } else {
                Path::new("")
            };
            let target_rel = destination_rel.join(rel);
            validate_relative_path(&target_rel)?;
            let target = if source.is_dir() {
                rootfs_path(rootfs, &target_rel)?
            } else {
                target_base.clone()
            };
            let meta = std::fs::symlink_metadata(&entry)?;
            if meta.file_type().is_symlink() {
                return Err(LunaError::Security(format!(
                    "dodatkowy plik {} jest symlinkiem — niedozwolone",
                    entry.display()
                )));
            }
            if meta.is_dir() {
                if !runner.dry_run() {
                    std::fs::create_dir_all(&target)?;
                }
            } else if meta.is_file() {
                if runner.dry_run() {
                    runner.log(
                        LogLevel::Info,
                        format!(
                            "[dry-run] dodatkowy plik {} -> {}",
                            entry.display(),
                            target.display()
                        ),
                    );
                } else {
                    if let Some(parent) = target.parent() {
                        std::fs::create_dir_all(parent)?;
                    }
                    std::fs::copy(&entry, &target)?;
                }
                copied.push(target_rel.display().to_string());
            }
        }
    }
    Ok(copied)
}

pub fn validate_rootfs(
    rootfs: &Path,
    profile: &Profile,
    backend_id: &str,
    runner: &Runner,
) -> ValidationReport {
    let mut report = ValidationReport::default();
    if runner.dry_run() && !rootfs.exists() {
        report.add(
            "dry-run",
            true,
            "[dry-run] rootfs nie istnieje — walidacja pominięta",
        );
        return report;
    }
    report.add(
        "rootfs-location",
        assert_safe_rootfs(rootfs).is_ok() || !rootfs.exists(),
        rootfs.display().to_string(),
    );
    let os_release_path = rootfs.join("etc/os-release");
    let os_release = std::fs::read_to_string(&os_release_path).unwrap_or_default();
    report.add(
        "os-release",
        !os_release.is_empty() && os_release.contains(&format!("ID={}", profile.identity.id)),
        if os_release.is_empty() {
            "brak /etc/os-release".to_owned()
        } else {
            "tożsamość dystrybucji zapisana".to_owned()
        },
    );
    let init = [
        "sbin/init",
        "usr/sbin/init",
        "usr/lib/systemd/systemd",
        "lib/systemd/systemd",
        "bin/busybox",
        "usr/bin/busybox",
    ]
    .iter()
    .any(|p| rootfs.join(p).exists());
    report.add(
        "init",
        init,
        if init {
            "init systemu obecny".to_owned()
        } else {
            "brak init systemu w rootfs".to_owned()
        },
    );

    let has_kernel = std::fs::read_dir(rootfs.join("boot"))
        .map(|entries| {
            entries.filter_map(std::result::Result::ok).any(|e| {
                let name = e.file_name().to_string_lossy().into_owned();
                name.starts_with("vmlinuz")
            })
        })
        .unwrap_or(false);
    report.add(
        "kernel",
        has_kernel,
        if has_kernel {
            "jądro w /boot".to_owned()
        } else {
            "brak jądra vmlinuz-* w /boot".to_owned()
        },
    );

    let has_initramfs = std::fs::read_dir(rootfs.join("boot"))
        .map(|entries| {
            entries.filter_map(std::result::Result::ok).any(|e| {
                let name = e.file_name().to_string_lossy().into_owned();
                name.starts_with("initramfs") || name.starts_with("initrd")
            })
        })
        .unwrap_or(false);
    report.add_warning(
        "initramfs",
        has_initramfs,
        if has_initramfs {
            "initramfs obecny".to_owned()
        } else {
            "brak initramfs w /boot (zostanie zbudowany przez dracut)".to_owned()
        },
    );

    if backend_id == "pag" {
        let pag_ok = rootfs.join("usr/bin/pag").exists() || rootfs.join("bin/pag").exists();
        report.add(
            "package-manager",
            pag_ok,
            if pag_ok {
                "/usr/bin/pag obecny".to_owned()
            } else {
                "brak /usr/bin/pag w rootfs".to_owned()
            },
        );
    }

    if profile.live.enabled {
        let marker = rootfs.join("etc/luna/live").exists();
        report.add(
            "live-marker",
            marker,
            if marker {
                "/etc/luna/live obecny".to_owned()
            } else {
                "brak markera /etc/luna/live".to_owned()
            },
        );
        let passwd = std::fs::read_to_string(rootfs.join("etc/passwd")).unwrap_or_default();
        let user_exists = passwd
            .lines()
            .any(|l| l.split(':').next() == Some(profile.live.live_user.as_str()));
        report.add(
            "live-user",
            user_exists,
            format!("użytkownik live {}", profile.live.live_user),
        );
    }

    let shadow = std::fs::read_to_string(rootfs.join("etc/shadow")).unwrap_or_default();
    if let Some(root_line) = shadow.lines().find(|l| l.starts_with("root:")) {
        let hash = root_line.split(':').nth(1).unwrap_or("");
        let locked = hash.starts_with('!') || hash.starts_with('*') || hash.is_empty();
        report.add_warning(
            "root-password",
            locked,
            if locked {
                "konto root zablokowane".to_owned()
            } else {
                "konto root ma ustawione hasło w /etc/shadow".to_owned()
            },
        );
    }

    let isolation = snapshot::validate_rootfs_isolation(rootfs);
    report.add(
        "isolation",
        isolation.is_ok(),
        isolation
            .err()
            .map(|e| e.to_string())
            .unwrap_or_else(|| "/proc, /sys, /dev, /run puste".to_owned()),
    );

    let mut secret_found: Option<String> = None;
    for base in ["etc/skel", "home"] {
        let dir = rootfs.join(base);
        if !dir.exists() {
            continue;
        }
        for entry in walkdir::WalkDir::new(&dir)
            .follow_links(false)
            .into_iter()
            .filter_map(std::result::Result::ok)
        {
            if let Ok(rel) = entry.path().strip_prefix(&dir) {
                if sensitive_reason(rel).is_some() {
                    secret_found = Some(entry.path().display().to_string());
                    break;
                }
            }
        }
        if secret_found.is_some() {
            break;
        }
    }
    report.add(
        "no-secrets",
        secret_found.is_none(),
        secret_found
            .map(|p| format!("wykryto potencjalny sekret w rootfs: {p}"))
            .unwrap_or_else(|| "brak wykrytych sekretów w skel/home".to_owned()),
    );

    report.add(
        "rootfs-size",
        true,
        format!(
            "rozmiar rootfs: {}",
            crate::utils::format_size(dir_size(rootfs))
        ),
    );
    report
}

pub fn build_rootfs(request: RootfsRequest<'_>) -> Result<RootfsBuildResult> {
    let RootfsRequest {
        profile,
        catalog,
        backend,
        layout,
        runner,
    } = request;
    let rootfs = &layout.rootfs;
    let mut notes = Vec::new();

    if !runner.dry_run() {
        layout.create_dirs()?;
        assert_safe_rootfs(rootfs)?;
    } else {
        runner.log(
            LogLevel::Info,
            format!("[dry-run] rootfs zostanie utworzony w {}", rootfs.display()),
        );
    }

    let (package_plan, resolution) = plan_packages(profile, catalog);
    notes.extend(package_plan.notes.clone());
    if !package_plan.missing.is_empty() || !package_plan.conflicts.is_empty() {
        let mut message = String::new();
        if !package_plan.missing.is_empty() {
            message.push_str(&format!(
                "brakujące zależności/pakiety: {}; ",
                package_plan.missing.join(", ")
            ));
        }
        if !package_plan.conflicts.is_empty() {
            message.push_str(&format!(
                "konflikty: {}; ",
                package_plan.conflicts.join(", ")
            ));
        }
        return Err(LunaError::Validation(message));
    }

    let snapshot_used = profile.base.mode == BuildMode::Snapshot;
    if snapshot_used {
        runner.step(
            "Snapshot systemu",
            "Kopiowanie systemu źródłowego z wykluczeniami",
        );
        let snapshot_plan = SnapshotPlan::for_system(&profile.base.source_root)?;
        if !runner.dry_run() {
            std::fs::create_dir_all(rootfs)?;
        }
        snapshot::copy_snapshot(&snapshot_plan, rootfs, runner)?;
        snapshot::sanitize_accounts(&profile.base.source_root, rootfs, runner)?;
        let mut removed_files = 0usize;
        if runner.dry_run() {
            if !package_plan.excluded_from_snapshot.is_empty() {
                runner.log(
                    LogLevel::Info,
                    format!(
                        "[dry-run] usunięcie plików {} wykluczonych pakietów z rootfs",
                        package_plan.excluded_from_snapshot.len()
                    ),
                );
            }
        } else {
            for excluded in &package_plan.excluded_from_snapshot {
                match backend.package_files(excluded) {
                    Ok(files) => {
                        for file in files {
                            remove_file_safely(rootfs, &file, runner, &mut removed_files);
                        }
                    }
                    Err(_) => notes.push(format!(
                        "nie można usunąć plików wykluczonego pakietu {excluded} (backend nie udostępnia listy plików)"
                    )),
                }
            }
        }
        let _ = removed_files;
    } else if !runner.dry_run() {
        create_minimal_skeleton(rootfs)?;
    } else {
        runner.log(
            LogLevel::Info,
            "[dry-run] utworzenie szkieletu katalogów rootfs",
        );
    }

    let total = package_plan.to_install.len().max(1);
    for (index, name) in package_plan.to_install.iter().enumerate() {
        let record = catalog
            .find_record(name)
            .ok_or_else(|| LunaError::NotFound(format!("pakiet {name} zniknął z katalogu")))?;
        if profile.base.mode == BuildMode::Rebuild && !record.available {
            return Err(LunaError::Validation(format!(
                "pakiet {name} nie jest dostępny w repozytorium (tryb Rebuild)"
            )));
        }
        runner.log(
            LogLevel::Info,
            format!("Pobieranie pakietu {name} ({})", record.version_full()),
        );
        let archive = backend.download_to(record, &layout.cache_dir, runner)?;
        if !runner.dry_run() {
            if !archive.is_file() {
                return Err(LunaError::NotFound(format!(
                    "brak pobranej paczki {}",
                    archive.display()
                )));
            }
            backend.verify_archive(&archive, record.sha256.as_deref())?;
        }
        runner.log(
            LogLevel::Info,
            format!("Rozpakowanie pakietu {name} do rootfs"),
        );
        backend.extract_to_rootfs(&archive, rootfs, runner)?;
        let percent = 15 + ((index + 1) as f32 / total as f32 * 25.0) as u8;
        runner.progress(percent, format!("Zainstalowano pakiet {name} do rootfs"));
    }

    write_pag_state(rootfs, profile, catalog, &package_plan, &resolution, runner)?;

    let extra_copied = copy_extra_files(profile, rootfs, runner)?;
    if !extra_copied.is_empty() {
        notes.push(format!("Dodatkowe pliki: {}", extra_copied.len()));
    }

    let live_report = live::apply_live_config(rootfs, profile, runner)?;
    notes.extend(live_report.warnings);

    let validation = validate_rootfs(rootfs, profile, backend.id(), runner);
    runner.emit(crate::core::BuildEvent::Validation(
        validation
            .checks
            .iter()
            .map(|c| (c.name.clone(), c.ok, c.detail.clone()))
            .collect(),
    ));

    let installed: Vec<String> = resolution.packages.iter().map(|r| r.name.clone()).collect();
    Ok(RootfsBuildResult {
        package_plan,
        installed,
        validation,
        notes,
        snapshot_used,
    })
}

pub fn providers_map(catalog: &PackageCatalog) -> BTreeMap<String, Vec<String>> {
    let mut map: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for record in &catalog.records {
        for provide in record.provider_names() {
            map.entry(provide.to_owned())
                .or_default()
                .push(record.name.clone());
        }
    }
    map
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::packages::model::BackendCapabilities;

    fn catalog(records: Vec<PackageRecord>) -> PackageCatalog {
        let analyzed = crate::packages::scanner::analyze(records.clone());
        PackageCatalog {
            backend_id: "pag".into(),
            backend_name: "PAG".into(),
            capabilities: BackendCapabilities::default(),
            records,
            analyzed,
            orphan_packages: Vec::new(),
            groups: Vec::new(),
            world: Vec::new(),
        }
    }

    fn record(name: &str, installed: bool, available: bool, deps: &[&str]) -> PackageRecord {
        PackageRecord {
            name: name.into(),
            version: "1.0".into(),
            installed,
            available,
            dependencies: deps.iter().map(|s| s.to_string()).collect(),
            size_bytes: 100,
            ..Default::default()
        }
    }

    #[test]
    fn plan_keeps_critical_and_skips_excluded() {
        let mut profile = Profile::default();
        profile.packages.selected = vec!["app".into()];
        profile.packages.excluded = vec!["optional-app".into()];
        let cat = catalog(vec![
            record("systemd", true, true, &[]),
            record("app", true, true, &["systemd"]),
            record("optional-app", true, true, &[]),
        ]);
        let (plan, resolution) = plan_packages(&profile, &cat);
        assert!(plan.requested.contains(&"systemd".to_string()));
        assert!(plan.requested.contains(&"app".to_string()));
        assert!(resolution.ordered.contains(&"systemd".to_string()));
    }

    #[test]
    fn plan_minimal_iso_uses_base_packages_only() {
        let mut profile = Profile::default();
        profile.live.enabled = true;
        profile.live.variant = crate::profiles::LiveVariant::MinimalInstaller;
        let cat = catalog(vec![
            record("systemd", true, true, &[]),
            record("luna-installer", true, true, &[]),
            record("networkmanager", true, true, &[]),
            record("luna-desktop", true, true, &["luna-files"]),
            record("luna-files", true, true, &[]),
        ]);
        let (plan, _) = plan_packages(&profile, &cat);
        assert!(plan.requested.contains(&"luna-installer".to_string()));
        assert!(!plan.requested.contains(&"luna-desktop".to_string()));
        assert!(!plan.requested.contains(&"luna-files".to_string()));
    }

    #[test]
    fn plan_reports_missing_dependencies() {
        let mut profile = Profile::default();
        profile.packages.selected = vec!["app".into()];
        let cat = catalog(vec![record("app", false, true, &["ghost"])]);
        let (plan, _) = plan_packages(&profile, &cat);
        assert!(plan.missing.iter().any(|m| m.contains("ghost")));
    }

    #[test]
    fn validates_rootfs_fixture() {
        let rootfs = tempfile::tempdir_in("/var/tmp").unwrap();
        let profile = Profile::default();
        let runner = Runner::new(false, None, None);
        let report = validate_rootfs(rootfs.path(), &profile, "pag", &runner);
        assert!(
            report
                .checks
                .iter()
                .any(|c| c.name == "os-release" && !c.ok)
        );
    }

    #[test]
    fn skeleton_is_created() {
        let dir = tempfile::tempdir_in("/var/tmp").unwrap();
        create_minimal_skeleton(dir.path()).unwrap();
        assert!(dir.path().join("usr/bin").is_dir());
        assert!(dir.path().join("bin").is_symlink());
    }
}
