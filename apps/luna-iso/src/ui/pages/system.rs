use std::rc::Rc;

use egui::{Color32, RichText};

use crate::app::{LunaIsoApp, Page};
use crate::ui::widgets;

pub fn show(app: &mut LunaIsoApp, ui: &mut egui::Ui) {
    let i18n = Rc::clone(&app.i18n);
    let tr = |key: &str| crate::i18n::tr(&i18n, key);
    let tr_args = |key: &str, args: &[(&str, &str)]| crate::i18n::tr_args(&i18n, key, args);

    ui.heading(tr("System"));
    ui.label(tr(
        "Detected system, build tools and project status. Quick access to next steps below.",
    ));
    ui.add_space(6.0);

    ui.horizontal(|ui| {
        if ui.button(tr("Detect again")).clicked() {
            let ctx = ui.ctx().clone();
            app.redetect(&ctx);
        }
        if app.detection_state.is_loading() {
            ui.spinner();
            ui.label(tr("Analyzing Linux system..."));
        }
        if let Some(error) = app.detection_state.error() {
            ui.colored_label(Color32::from_rgb(240, 110, 110), error);
        }
    });
    ui.add_space(8.0);

    let Some(system) = app.system.clone() else {
        widgets::hint(ui, &tr("No system data — wait for detection to finish."));
        return;
    };

    let missing_tools = system
        .missing_required_tools()
        .into_iter()
        .map(str::to_owned)
        .collect::<Vec<_>>();
    let pm = system
        .package_manager
        .as_ref()
        .map(|p| p.display_name.clone())
        .unwrap_or_else(|| "—".into());

    ui.horizontal_wrapped(|ui| {
        widgets::stat_card(
            ui,
            &tr("Detected system"),
            &system.os.display_name(),
            &system.hardware.kernel,
        );
        widgets::stat_card(
            ui,
            &tr("Package manager"),
            &pm,
            &tr("PAG backend / autodetection"),
        );
        widgets::stat_card(
            ui,
            &tr("Selected packages"),
            &app.selected_count().to_string(),
            &tr_args(
                "of {count} installed",
                &[(
                    "count",
                    &app.catalog
                        .as_ref()
                        .map(|c| c.installed_count())
                        .unwrap_or(0)
                        .to_string(),
                )],
            ),
        );
        widgets::stat_card(
            ui,
            &tr("Estimated ISO"),
            &crate::utils::format_size(app.estimated_iso_bytes()),
            &tr_args(
                "packages: {size}",
                &[(
                    "size",
                    &crate::utils::format_size(app.estimated_package_bytes()),
                )],
            ),
        );
    });

    ui.add_space(8.0);
    ui.horizontal_wrapped(|ui| {
        for (page, key) in [
            (Page::Packages, "1. Choose packages"),
            (Page::Build, "2. Live + Build"),
            (Page::Profiles, "Profiles"),
            (Page::Settings, "Settings"),
        ] {
            if ui.button(tr(key)).clicked() {
                app.page = page;
            }
        }
    });

    ui.add_space(8.0);
    ui.columns(2, |cols| {
        widgets::section_title(&mut cols[0], &tr("Distribution and hardware"));
        widgets::card(&mut cols[0], |ui| {
            egui::Grid::new("sys_basic")
                .num_columns(2)
                .spacing([18.0, 4.0])
                .show(ui, |ui| {
                    widgets::key_value(ui, &tr("Distribution"), &system.os.display_name());
                    widgets::key_value(ui, "ID", &system.os.id);
                    widgets::key_value(ui, &tr("Version"), &system.os.version);
                    widgets::key_value(ui, &tr("Architecture"), &system.hardware.arch);
                    widgets::key_value(ui, &tr("Kernel"), &system.hardware.kernel);
                    widgets::key_value(ui, &tr("Hostname"), &system.hardware.hostname);
                    widgets::key_value(
                        ui,
                        "CPU",
                        system.hardware.cpu_model.as_deref().unwrap_or("—"),
                    );
                    widgets::key_value(
                        ui,
                        "RAM",
                        &crate::utils::format_size(system.hardware.memory_total_bytes),
                    );
                    widgets::key_value(
                        ui,
                        &tr("Init system"),
                        system.init_system.as_deref().unwrap_or("—"),
                    );
                    widgets::key_value(
                        ui,
                        &tr("Bootloader"),
                        system.bootloader.as_deref().unwrap_or("—"),
                    );
                    let yes = tr("yes");
                    let no = tr("no");
                    widgets::key_value(ui, "UEFI", if system.efi { &yes } else { &no });
                    widgets::key_value(
                        ui,
                        &tr("Live session"),
                        if system.is_live { &yes } else { &no },
                    );
                });
        });

        widgets::section_title(&mut cols[1], &tr("Project readiness"));
        widgets::card(&mut cols[1], |ui| {
            let checks: Vec<(bool, String)> = vec![
                (true, tr("System detected")),
                (app.catalog.is_some(), tr("Package catalog loaded")),
                (
                    system.package_manager.is_some(),
                    tr("PAG package manager recognized"),
                ),
                (
                    !app.profile.live.live_user.trim().is_empty(),
                    tr("Live user configured"),
                ),
                (
                    !app.profile.iso.filename.trim().is_empty(),
                    tr("ISO name and location set"),
                ),
                (
                    app.current_profile_issues().iter().all(|i| !i.blocking),
                    tr("No blocking profile errors"),
                ),
                (
                    missing_tools.is_empty(),
                    if missing_tools.is_empty() {
                        tr("Required tools available")
                    } else {
                        tr_args(
                            "Missing tools: {list}",
                            &[("list", &missing_tools.join(", "))],
                        )
                    },
                ),
            ];
            for (ok, text) in checks {
                ui.horizontal(|ui| {
                    let (mark, color) = if ok {
                        ("✓", Color32::from_rgb(80, 200, 130))
                    } else {
                        ("✗", Color32::from_rgb(240, 110, 110))
                    };
                    ui.label(RichText::new(mark).color(color).strong());
                    ui.label(text);
                });
            }
        });
    });

    ui.add_space(8.0);
    widgets::section_title(ui, &tr("PAG repositories"));
    widgets::card(ui, |ui| {
        if system.repositories.is_empty() {
            widgets::hint(ui, &tr("No repositories detected."));
        } else {
            for repo in &system.repositories {
                ui.horizontal(|ui| {
                    widgets::badge(ui, "repo", Color32::from_rgb(100, 170, 240));
                    ui.label(RichText::new(&repo.url).monospace());
                    if let Some(fp) = &repo.trusted_fingerprint {
                        ui.label(RichText::new(fp).size(11.0).monospace());
                    }
                });
            }
        }
        if let Some(catalog) = &app.catalog {
            ui.add_space(4.0);
            ui.label(tr_args(
                "Packages: {installed} installed, {available} available, {critical} critical; orphans: {orphans}",
                &[
                    ("installed", &catalog.installed_count().to_string()),
                    ("available", &catalog.available_count().to_string()),
                    (
                        "critical",
                        &catalog
                            .analyzed
                            .iter()
                            .filter(|a| a.critical)
                            .count()
                            .to_string(),
                    ),
                    ("orphans", &catalog.orphan_packages.len().to_string()),
                ],
            ));
        }
    });

    ui.add_space(8.0);
    widgets::section_title(ui, &tr("ISO build tools"));
    widgets::card(ui, |ui| {
        egui::Grid::new("sys_tools")
            .num_columns(4)
            .striped(true)
            .show(ui, |ui| {
                ui.label(RichText::new(tr("Tool")).strong());
                ui.label(RichText::new(tr("Status")).strong());
                ui.label(RichText::new(tr("Required")).strong());
                ui.label(RichText::new(tr("Purpose")).strong());
                ui.end_row();
                for tool in &system.tools {
                    ui.label(RichText::new(&tool.name).monospace());
                    let (ok, fail) = (tr("available"), tr("missing"));
                    widgets::status_badge(ui, tool.available, &ok, &fail);
                    ui.label(if tool.required {
                        tr("yes")
                    } else {
                        tr("optional")
                    });
                    let purpose = tool_purpose_key(&tool.name)
                        .map(|key| tr(key))
                        .unwrap_or_else(|| tool.purpose.clone());
                    ui.label(RichText::new(purpose).size(11.0));
                    ui.end_row();
                }
            });
    });

    ui.add_space(8.0);
    widgets::section_title(ui, &tr("Disks and kernels"));
    widgets::card(ui, |ui| {
        for disk in &system.disk_usage {
            ui.horizontal(|ui| {
                ui.label(RichText::new(&disk.mount).monospace().strong());
                ui.add(
                    egui::ProgressBar::new(disk.percent_used() / 100.0)
                        .desired_width(220.0)
                        .show_percentage(),
                );
                let used = crate::utils::format_size(disk.used_bytes);
                let total = crate::utils::format_size(disk.total_bytes);
                let free = crate::utils::format_size(disk.available_bytes);
                ui.label(tr_args(
                    "{used} / {total} ({free} free)",
                    &[("used", &used), ("total", &total), ("free", &free)],
                ));
            });
        }
        if system.kernels.is_empty() {
            widgets::hint(ui, &tr("No kernels found in /boot."));
        } else {
            for kernel in &system.kernels {
                let initramfs = kernel
                    .initramfs
                    .as_ref()
                    .map(|p| p.display().to_string())
                    .unwrap_or_else(|| tr("none"));
                ui.label(format!(
                    "{} — {} (initramfs: {})",
                    kernel.version,
                    kernel.vmlinuz.display(),
                    initramfs
                ));
            }
        }
        if !system.desktop_sessions.is_empty() {
            ui.add_space(4.0);
            ui.label(RichText::new(tr("Desktop sessions:")).strong());
            for session in &system.desktop_sessions {
                ui.label(format!(
                    "{} [{}] — {} (env: {})",
                    session.name, session.kind, session.exec, session.environment
                ));
            }
        }
    });
}

fn tool_purpose_key(name: &str) -> Option<&'static str> {
    match name {
        "xorriso" => Some("Generate ISO9660/hybrid image"),
        "mksquashfs" => Some("Compress rootfs to SquashFS"),
        "grub-mkimage" => Some("Generate GRUB boot images (BIOS/UEFI)"),
        "tar" => Some("Unpack PAG packages"),
        "dracut" => Some("Build live initramfs (dmsquash-live)"),
        "curl" => Some("Download packages from HTTPS repository"),
        "rsync" => Some("System snapshot (Snapshot mode)"),
        "openssl" => Some("Hash live user password"),
        "gpg" => Some("Verify repository/package signatures"),
        "pkexec" => Some("Controlled root build launch"),
        "limine" => Some("Alternative Limine bootloader"),
        "grub-mkrescue" => Some("Emergency GRUB ISO generation"),
        "mtools" => Some("FAT tools for UEFI images"),
        "qemu-system-x86_64" => Some("Test ISO boot in QEMU/KVM"),
        _ => None,
    }
}
