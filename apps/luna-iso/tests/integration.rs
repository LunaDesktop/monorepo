//! Testy integracyjne Luna-ISO: detekcja systemu, backend PAG, resolver,
//! rootfs w trybie dry-run oraz pełny silnik budowy na izolowanym fixture.

use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::AtomicBool;
use std::sync::mpsc;

use luna_iso::build::{BuildInput, run_build};
use luna_iso::core::{BuildEvent, Runner};
use luna_iso::packages::backend::PagBackend;
use luna_iso::packages::{PackageManagerBackend, load_catalog, resolve};
use luna_iso::profiles::{BuildMode, LiveVariant, Profile, RepositoryConfig};
use luna_iso::rootfs::{RootfsLayout, RootfsRequest, build_rootfs};
use luna_iso::system::detect_system;

fn write_pag_fixture(root: &Path) {
    std::fs::create_dir_all(root.join("etc/pag")).unwrap();
    std::fs::create_dir_all(root.join("var/lib/pag")).unwrap();
    std::fs::create_dir_all(root.join("var/cache/pag/repos")).unwrap();
    std::fs::create_dir_all(root.join("usr/bin")).unwrap();
    std::fs::write(
        root.join("etc/os-release"),
        "NAME=\"Test Linux\"\nID=testos\nVERSION=\"1.0\"\nVERSION_ID=1.0\nPRETTY_NAME=\"Test Linux 1.0\"\n",
    )
    .unwrap();
    std::fs::write(root.join("usr/bin/pag"), b"#!/bin/sh\nexit 0\n").unwrap();
    std::fs::write(
        root.join("etc/pag/repos.conf"),
        "https://repo.example.invalid/stable\n",
    )
    .unwrap();

    let installed = serde_json::json!({
        "bash": {
            "version": "5.3",
            "release": "1",
            "description": "Bourne Again SHell",
            "dependencies": [],
            "size_bytes": 1000,
            "sha256": "00"
        },
        "systemd": {
            "version": "257",
            "release": 2,
            "description": "system and service manager",
            "dependencies": ["glibc"],
            "size_bytes": 5000,
            "sha256": "01"
        },
        "glibc": {
            "version": "2.40",
            "release": "1",
            "description": "GNU C Library",
            "dependencies": [],
            "size_bytes": 2000,
            "sha256": "02"
        }
    });
    std::fs::write(
        root.join("var/lib/pag/installed.json"),
        serde_json::to_string_pretty(&installed).unwrap(),
    )
    .unwrap();
    std::fs::write(root.join("var/lib/pag/world"), "bash\nsystemd\n").unwrap();

    let index = serde_json::json!({
        "packages": [
            {
                "name": "bash",
                "version": "5.3",
                "release": 1,
                "filename": "bash-5.3-1.pag",
                "size": 1000,
                "sha256": "00",
                "arch": "x86_64",
                "description": "Bourne Again SHell",
                "depends": [],
                "provides": []
            },
            {
                "name": "htop",
                "version": "3.5.3",
                "release": "2",
                "filename": "htop-3.5.3-2.pag",
                "size": 500,
                "sha256": "aa",
                "arch": "x86_64",
                "description": "interactive process viewer",
                "depends": [],
                "provides": []
            }
        ]
    });
    let index_name = PagBackend::repo_cache_filename("https://repo.example.invalid/stable");
    std::fs::write(
        root.join("var/cache/pag/repos").join(index_name),
        serde_json::to_string_pretty(&index).unwrap(),
    )
    .unwrap();
}

fn fixture_profile(root: &Path, output_dir: &Path, work_dir: &Path) -> Profile {
    let mut profile = Profile::default();
    profile.base.mode = BuildMode::Snapshot;
    profile.base.source_root = root.to_path_buf();
    profile.base.package_manager = "pag".into();
    profile.base.repositories = vec![RepositoryConfig {
        name: "stable".into(),
        url: "https://repo.example.invalid/stable".into(),
        enabled: true,
        trusted_fingerprint: None,
    }];
    profile.packages.selected = vec!["bash".into(), "htop".into()];
    profile.packages.auto_resolve = true;
    profile.live.variant = LiveVariant::LiveNoInstaller;
    profile.live.live_user = "live".into();
    profile.live.hostname = "luna-live".into();
    profile.live.locale = "en_US.UTF-8".into();
    profile.live.timezone = "UTC".into();
    profile.live.keyboard_layout = "us".into();
    profile.iso.output_dir = output_dir.to_path_buf();
    profile.iso.filename = "test-luna.iso".into();
    profile.iso.volume_label = "TEST_LUNA".into();
    profile.build.dry_run = true;
    profile.build.work_dir = Some(work_dir.to_path_buf());
    profile.build.keep_work_dir = false;
    profile
}

#[test]
fn detects_distribution_and_pag_repository_from_fixture() {
    let root = tempfile::tempdir().unwrap();
    write_pag_fixture(root.path());
    let facts = detect_system(root.path()).unwrap();
    assert_eq!(facts.os.id, "testos");
    assert_eq!(facts.os.display_name(), "Test Linux 1.0");
    let pm = facts.package_manager.expect("PAG powinien zostać wykryty");
    assert_eq!(pm.backend_id, "pag");
    assert_eq!(facts.repositories.len(), 1);
    assert_eq!(
        facts.repositories[0].url,
        "https://repo.example.invalid/stable"
    );
    assert_eq!(facts.repositories[0].trusted_fingerprint, None);
}

#[test]
fn pag_catalog_resolution_and_orphans_end_to_end() {
    let root = tempfile::tempdir().unwrap();
    write_pag_fixture(root.path());
    let backend = PagBackend::new(root.path());
    assert!(backend.is_available());
    let caps = backend.capabilities();
    assert!(caps.list_installed);
    assert!(caps.list_available);
    assert!(!caps.groups);

    let catalog = load_catalog(&backend).unwrap();
    assert_eq!(catalog.backend_id, "pag");
    assert_eq!(catalog.installed_count(), 3);
    assert_eq!(catalog.available_count(), 2); // bash + htop

    let systemd = catalog.find("systemd").expect("systemd w katalogu");
    assert!(systemd.critical, "systemd musi być krytyczny");
    assert!(systemd.record.release.as_deref() == Some("2"));

    let plan = resolve(&catalog.records, &["systemd".into(), "htop".into()]);
    assert!(plan.missing.is_empty());
    assert!(plan.conflicts.is_empty());
    // glibc musi zostać dodany przed systemd.
    let glibc_pos = plan.ordered.iter().position(|p| p == "glibc").unwrap();
    let systemd_pos = plan.ordered.iter().position(|p| p == "systemd").unwrap();
    assert!(glibc_pos < systemd_pos);
    assert!(plan.ordered.contains(&"htop".to_string()));

    let orphans = backend.orphan_packages().unwrap();
    assert!(
        orphans.is_empty(),
        "wszystkie pakiety są w world/deps: {orphans:?}"
    );
}

#[test]
fn rootfs_dry_run_uses_fixture_without_touching_disk() {
    let root = tempfile::tempdir().unwrap();
    write_pag_fixture(root.path());
    let out = tempfile::tempdir().unwrap();
    let work_parent = tempfile::tempdir().unwrap();
    let work_dir = work_parent.path().join("work");
    let profile = fixture_profile(root.path(), out.path(), &work_dir);

    let backend = PagBackend::new(root.path());
    let catalog = load_catalog(&backend).unwrap();
    let layout = RootfsLayout::new(&work_dir);
    let runner = Runner::new(true, None, None);
    let result = build_rootfs(RootfsRequest {
        profile: &profile,
        catalog: &catalog,
        backend: &backend,
        layout: &layout,
        runner: &runner,
    })
    .unwrap();

    assert!(result.snapshot_used);
    assert!(
        result.package_plan.to_install.contains(&"htop".to_string()),
        "htop nie jest zainstalowany, więc musi być w to_install: {:?}",
        result.package_plan.to_install
    );
    assert!(result.validation.ok());
    assert!(
        !work_dir.exists(),
        "dry-run nie może tworzyć katalogu roboczego"
    );
    assert!(!layout.rootfs.exists());
}

#[test]
fn full_build_engine_dry_run_completes() {
    let root = tempfile::tempdir().unwrap();
    write_pag_fixture(root.path());
    let out = tempfile::tempdir().unwrap();
    let work_parent = tempfile::tempdir().unwrap();
    let work_dir = work_parent.path().join("work");
    let profile = fixture_profile(root.path(), out.path(), &work_dir);
    assert!(profile.validate().iter().all(|i| !i.blocking));

    let (tx, rx) = mpsc::channel();
    let outcome = run_build(BuildInput {
        profile,
        dry_run: true,
        cancel: Arc::new(AtomicBool::new(false)),
        events: Some(tx),
    })
    .unwrap();

    assert!(outcome.record.success);
    assert!(outcome.record.dry_run);
    assert!(
        outcome
            .record
            .output_path
            .as_deref()
            .unwrap_or("")
            .ends_with("test-luna.iso")
    );
    assert!(outcome.iso.is_some());
    assert!(
        !work_dir.exists(),
        "dry-run nie może tworzyć katalogu roboczego"
    );
    assert!(!out.path().join("test-luna.iso").exists());

    let events: Vec<BuildEvent> = rx.try_iter().collect();
    assert!(
        events
            .iter()
            .any(|event| matches!(event, BuildEvent::Completed(_)))
    );
    assert!(
        events
            .iter()
            .any(|event| matches!(event, BuildEvent::Progress { .. }))
    );
}

#[test]
fn real_iso_generation_smoke_with_system_tools() {
    // Test wymaga prawdziwych narzędzi (mksquashfs, grub-mkimage, xorriso).
    for tool in ["mksquashfs", "grub-mkimage", "xorriso"] {
        if luna_iso::core::find_trusted(tool).is_none() {
            return;
        }
    }
    if !Path::new("/usr/lib/grub/x86_64-efi").is_dir() {
        return;
    }

    let dir = tempfile::tempdir().unwrap();
    let rootfs = dir.path().join("rootfs");
    std::fs::create_dir_all(rootfs.join("boot")).unwrap();
    std::fs::write(rootfs.join("boot/vmlinuz-6.0-test"), b"fake-kernel").unwrap();
    std::fs::write(
        rootfs.join("boot/initramfs-6.0-test.img"),
        b"fake-initramfs",
    )
    .unwrap();

    let mut profile = Profile::default();
    profile.identity.name = "Smoke".into();
    profile.identity.version = "1.0".into();
    profile.live.enabled = true;
    profile.live.kernel = Some("6.0-test".into());
    profile.live.initramfs = Some("initramfs-6.0-test.img".into());
    profile.live.rebuild_initramfs = false;
    profile.live.use_uefi = true;
    profile.live.use_legacy_bios = true;
    profile.bootloader.uefi = true;
    profile.bootloader.legacy_bios = true;
    profile.iso.volume_label = "LUNA_SMOKE".into();
    profile.iso.architecture = "x86_64".into();
    profile.iso.filename = "smoke.iso".into();

    let iso_dir = dir.path().join("iso");
    let output = dir.path().join("out/smoke.iso");
    let runner = Runner::new(false, None, None);
    let report = luna_iso::iso::build_iso(&profile, &rootfs, &iso_dir, &output, &runner).unwrap();
    assert!(output.is_file(), "xorriso powinien utworzyć plik ISO");
    assert!(output.metadata().unwrap().len() > 0);
    assert!(report.verified, "obraz ISO musi mieć magic ISO9660");
    assert!(report.sha256.is_some());
    let checksum = output.with_extension("iso.sha256");
    assert!(checksum.is_file());
    assert!(iso_dir.join("LiveOS/squashfs.img").is_file());
    assert!(iso_dir.join("boot/grub/grub.cfg").is_file());
    assert!(iso_dir.join("EFI/BOOT/BOOTX64.EFI").is_file());
    assert!(iso_dir.join("boot/grub/i386-pc/eltorito.img").is_file());
}
