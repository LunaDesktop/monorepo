use std::rc::Rc;

use egui::{Color32, RichText};

use crate::app::LunaIsoApp;
use crate::bootloader;
use crate::profiles::{BuildMode, LiveVariant, SquashfsCompression};
use crate::ui::widgets;

pub fn show(app: &mut LunaIsoApp, ui: &mut egui::Ui) {
    let i18n = Rc::clone(&app.i18n);
    let tr = |key: &str| crate::i18n::tr(&i18n, key);
    let tr_args = |key: &str, args: &[(&str, &str)]| crate::i18n::tr_args(&i18n, key, args);

    ui.heading(tr("Live + Build"));
    ui.label(tr(
        "Live ISO, GRUB bootloader and output configuration, and starting the build.",
    ));
    ui.add_space(8.0);

    let kernels: Vec<String> = app
        .system
        .as_ref()
        .map(|s| s.kernels.iter().map(|k| k.version.clone()).collect())
        .unwrap_or_default();

    // --- Podsumowanie ---
    widgets::section_title(ui, &tr("Project"));
    widgets::card(ui, |ui| {
        egui::Grid::new("build_summary")
            .num_columns(2)
            .spacing([18.0, 4.0])
            .show(ui, |ui| {
                widgets::key_value(
                    ui,
                    &tr("Profile"),
                    &format!("{} ({})", app.profile.identity.name, app.profile_name),
                );
                widgets::key_value(ui, &tr("Build mode"), &tr(app.profile.base.mode.key()));
                widgets::key_value(
                    ui,
                    &tr("Packages"),
                    &tr_args(
                        "{count} selected",
                        &[("count", &app.selected_count().to_string())],
                    ),
                );
                widgets::key_value(
                    ui,
                    &tr("Estimated ISO"),
                    &crate::utils::format_size(app.estimated_iso_bytes()),
                );
                widgets::key_value(ui, &tr("Live variant"), &tr(app.profile.live.variant.key()));
                widgets::key_value(ui, &tr("Bootloader"), "GRUB (BIOS + UEFI)");
                widgets::key_value(
                    ui,
                    &tr("Output"),
                    &app.profile
                        .iso
                        .output_dir
                        .join(&app.profile.iso.filename)
                        .display()
                        .to_string(),
                );
            });
    });

    // --- Tryb i źródło ---
    ui.add_space(6.0);
    widgets::section_title(ui, &tr("Base system"));
    widgets::card(ui, |ui| {
        ui.horizontal_wrapped(|ui| {
            for mode in [BuildMode::Rebuild, BuildMode::Snapshot] {
                let label = tr(mode.key());
                ui.selectable_value(&mut app.profile.base.mode, mode, label);
            }
        });
        let mut source_root = app.profile.base.source_root.display().to_string();
        if ui
            .horizontal(|ui| {
                ui.label(tr("Snapshot source:"));
                ui.add(egui::TextEdit::singleline(&mut source_root).desired_width(260.0))
                    .changed()
            })
            .inner
        {
            app.profile.base.source_root = std::path::PathBuf::from(source_root.trim());
        }
        widgets::hint(
            ui,
            &tr(
                "Rebuild means a clean rootfs from repository packages; Snapshot copies the current system with exclusions (/proc, /sys, /dev, /run, /home, secrets, mounts).",
            ),
        );
    });

    // --- Live ---
    ui.add_space(6.0);
    widgets::section_title(ui, &tr("Live ISO"));
    widgets::card(ui, |ui| {
        ui.checkbox(
            &mut app.profile.live.enabled,
            RichText::new(tr("Enable Live mode")).strong(),
        );
        let mut chosen_variant = None;
        ui.horizontal_wrapped(|ui| {
            for variant in LiveVariant::all() {
                let label = tr(variant.key());
                if ui
                    .selectable_label(app.profile.live.variant == *variant, label)
                    .clicked()
                {
                    chosen_variant = Some(*variant);
                }
            }
        });
        if let Some(variant) = chosen_variant {
            app.set_live_variant(variant);
        }
        if !app.profile.live.enabled {
            widgets::hint(ui, &tr("Live mode disabled — the ISO will not be built."));
            return;
        }
        ui.add_space(4.0);
        egui::Grid::new("live_grid")
            .num_columns(2)
            .spacing([18.0, 8.0])
            .show(ui, |ui| {
                ui.label(tr("Kernel"));
                let auto_kernel = tr("Auto (newest in /boot)");
                egui::ComboBox::from_id_salt("live_kernel")
                    .selected_text(
                        app.profile
                            .live
                            .kernel
                            .clone()
                            .unwrap_or_else(|| auto_kernel.clone()),
                    )
                    .show_ui(ui, |ui| {
                        ui.selectable_value(
                            &mut app.profile.live.kernel,
                            None,
                            auto_kernel.clone(),
                        );
                        for version in &kernels {
                            ui.selectable_value(
                                &mut app.profile.live.kernel,
                                Some(version.clone()),
                                version,
                            );
                        }
                    });
                ui.end_row();
                ui.label("Initramfs");
                let mut initramfs = app.profile.live.initramfs.clone().unwrap_or_default();
                if ui
                    .add(
                        egui::TextEdit::singleline(&mut initramfs)
                            .hint_text("auto: initramfs-live.img / initramfs-<ver>.img"),
                    )
                    .changed()
                {
                    app.profile.live.initramfs = if initramfs.trim().is_empty() {
                        None
                    } else {
                        Some(initramfs.trim().to_owned())
                    };
                }
                ui.end_row();
                ui.label(tr("Rebuild initramfs (dracut)"));
                ui.checkbox(
                    &mut app.profile.live.rebuild_initramfs,
                    "dmsquash-live + overlayfs",
                );
                ui.end_row();
                ui.label("UEFI / Legacy BIOS");
                ui.horizontal(|ui| {
                    ui.checkbox(&mut app.profile.live.use_uefi, "UEFI");
                    ui.checkbox(&mut app.profile.live.use_legacy_bios, "Legacy BIOS");
                });
                ui.end_row();
                ui.label("Persistence");
                ui.checkbox(
                    &mut app.profile.live.persistence,
                    tr("overlay from the persistence label"),
                );
                ui.end_row();
                ui.label(tr("Hardware detection"));
                ui.checkbox(
                    &mut app.profile.live.hardware_detect,
                    tr("Automatic hardware detection"),
                );
                ui.end_row();
                ui.label(tr("Services"));
                ui.checkbox(
                    &mut app.profile.live.autostart_services,
                    tr("Automatic service startup"),
                );
                ui.end_row();
                ui.label(tr("Live user"));
                ui.text_edit_singleline(&mut app.profile.live.live_user);
                ui.end_row();
                ui.label(tr("Full name"));
                ui.text_edit_singleline(&mut app.profile.live.live_user_full_name);
                ui.end_row();
                ui.label(tr("Live password"));
                ui.add(
                    egui::TextEdit::singleline(&mut app.profile.live.live_password)
                        .password(true)
                        .hint_text(tr("empty password means account locked (autologin)")),
                );
                ui.end_row();
                ui.label(tr("Autologin"));
                ui.checkbox(&mut app.profile.live.autologin, tr("Automatic login"));
                ui.end_row();
                ui.label(tr("Resolution"));
                ui.text_edit_singleline(&mut app.profile.live.resolution);
                ui.end_row();
                ui.label(tr("Hostname"));
                ui.text_edit_singleline(&mut app.profile.live.hostname);
                ui.end_row();
                ui.label(tr("Time zone"));
                ui.add(
                    egui::TextEdit::singleline(&mut app.profile.live.timezone)
                        .hint_text(tr("e.g. Europe/Warsaw")),
                );
                ui.end_row();
                ui.label("Locale");
                ui.add(
                    egui::TextEdit::singleline(&mut app.profile.live.locale)
                        .hint_text(tr("e.g. pl_PL.UTF-8")),
                );
                ui.end_row();
                ui.label(tr("Keyboard"));
                ui.horizontal(|ui| {
                    ui.add(
                        egui::TextEdit::singleline(&mut app.profile.live.keyboard_layout)
                            .desired_width(80.0)
                            .hint_text("pl"),
                    );
                    ui.label(tr("variant"));
                    ui.add(
                        egui::TextEdit::singleline(&mut app.profile.live.keyboard_variant)
                            .desired_width(80.0),
                    );
                });
                ui.end_row();
                ui.label(tr("Logo (path)"));
                ui.text_edit_singleline(&mut app.profile.live.logo);
                ui.end_row();
                ui.label(tr("Wallpaper (path)"));
                ui.text_edit_singleline(&mut app.profile.live.wallpaper);
                ui.end_row();
                ui.label(tr("Extra kernel parameters"));
                ui.add(
                    egui::TextEdit::singleline(&mut app.profile.live.extra_kernel_cmdline)
                        .hint_text(tr("e.g. quiet splash")),
                );
                ui.end_row();
            });
    });

    // --- Bootloader ---
    ui.add_space(6.0);
    widgets::section_title(ui, &tr("Bootloader (GRUB)"));
    widgets::card(ui, |ui| {
        let (available, detail) = bootloader::bootloader_availability();
        ui.horizontal(|ui| {
            let (ok, fail) = (tr("available"), tr("unavailable"));
            widgets::status_badge(ui, available, &ok, &fail);
            ui.label(RichText::new(detail).size(12.0));
        });
        egui::Grid::new("boot_grid")
            .num_columns(2)
            .spacing([18.0, 8.0])
            .show(ui, |ui| {
                ui.label("UEFI");
                ui.checkbox(&mut app.profile.bootloader.uefi, tr("UEFI support"));
                ui.end_row();
                ui.label("Legacy BIOS");
                ui.checkbox(
                    &mut app.profile.bootloader.legacy_bios,
                    tr("Legacy BIOS support"),
                );
                ui.end_row();
                ui.label(tr("Menu timeout"));
                ui.add(
                    egui::DragValue::new(&mut app.profile.bootloader.timeout_secs)
                        .range(0..=120)
                        .suffix(" s"),
                );
                ui.end_row();
                ui.label(tr("Default entry"));
                ui.add(
                    egui::TextEdit::singleline(&mut app.profile.bootloader.default_entry)
                        .hint_text("Live / safe graphics"),
                );
                ui.end_row();
                ui.label(tr("Kernel parameters"));
                ui.add(
                    egui::TextEdit::singleline(&mut app.profile.bootloader.kernel_cmdline)
                        .hint_text(tr("Example kernel parameters")),
                );
                ui.end_row();
                ui.label(tr("Safe graphics entry"));
                ui.checkbox(
                    &mut app.profile.bootloader.safe_graphics_entry,
                    tr("Add entry with nomodeset"),
                );
                ui.end_row();
            });
        let label = app.profile.iso.volume_label.clone();
        let cfg = bootloader::generate_grub_cfg(&app.profile, &label);
        egui::CollapsingHeader::new(tr("Preview grub.cfg")).show(ui, |ui| {
            egui::Frame::none()
                .fill(ui.visuals().code_bg_color)
                .rounding(egui::Rounding::same(6.0))
                .inner_margin(egui::Margin::same(8.0))
                .show(ui, |ui| {
                    ui.label(RichText::new(cfg).monospace().size(11.5));
                });
        });
    });

    // --- Wyjście ISO ---
    ui.add_space(6.0);
    widgets::section_title(ui, &tr("ISO image"));
    widgets::card(ui, |ui| {
        egui::Grid::new("build_output_grid")
            .num_columns(2)
            .spacing([18.0, 8.0])
            .show(ui, |ui| {
                ui.label(tr("ISO file name"));
                ui.text_edit_singleline(&mut app.profile.iso.filename);
                ui.end_row();
                let mut output_dir = app.profile.iso.output_dir.display().to_string();
                ui.label(tr("Output directory"));
                if ui
                    .add(egui::TextEdit::singleline(&mut output_dir).desired_width(380.0))
                    .changed()
                {
                    app.profile.iso.output_dir = std::path::PathBuf::from(output_dir.trim());
                }
                ui.end_row();
                ui.label(tr("Volume label"));
                ui.text_edit_singleline(&mut app.profile.iso.volume_label);
                ui.end_row();
                ui.label(tr("Architecture"));
                ui.text_edit_singleline(&mut app.profile.iso.architecture);
                ui.end_row();
                ui.label(tr("SquashFS compression"));
                ui.horizontal(|ui| {
                    egui::ComboBox::from_id_salt("iso_compression")
                        .selected_text(app.profile.iso.compression.label())
                        .show_ui(ui, |ui| {
                            for comp in SquashfsCompression::all() {
                                ui.selectable_value(
                                    &mut app.profile.iso.compression,
                                    *comp,
                                    comp.label(),
                                );
                            }
                        });
                    ui.label(tr("level"));
                    ui.add(
                        egui::DragValue::new(&mut app.profile.iso.compression_level).range(0..=22),
                    );
                    ui.label(tr("block"));
                    ui.add(
                        egui::DragValue::new(&mut app.profile.iso.block_size_kb)
                            .range(1..=16384)
                            .suffix(" KiB"),
                    );
                });
                ui.end_row();
                ui.label(tr("Work directory"));
                let mut work = app
                    .profile
                    .build
                    .work_dir
                    .as_ref()
                    .map(|p| p.display().to_string())
                    .unwrap_or_default();
                if ui
                    .add(
                        egui::TextEdit::singleline(&mut work)
                            .hint_text(tr("/var/tmp (default)"))
                            .desired_width(300.0),
                    )
                    .changed()
                {
                    app.profile.build.work_dir = if work.trim().is_empty() {
                        None
                    } else {
                        Some(std::path::PathBuf::from(work.trim()))
                    };
                }
                ui.end_row();
            });
        ui.horizontal_wrapped(|ui| {
            ui.checkbox(
                &mut app.profile.build.dry_run,
                tr("Dry run (do not execute)"),
            );
            ui.checkbox(
                &mut app.profile.build.keep_work_dir,
                tr("Keep work directory"),
            );
            ui.checkbox(
                &mut app.profile.build.verify_signatures,
                tr("Verify GPG signatures"),
            );
            ui.checkbox(&mut app.profile.build.verbose_logging, tr("Verbose log"));
            ui.checkbox(&mut app.profile.iso.write_checksum, tr("Write SHA-256"));
        });
    });

    // --- Błędy profilu ---
    let issues = app.current_profile_issues();
    let blocking: Vec<_> = issues.iter().filter(|i| i.blocking).collect();
    if !issues.is_empty() {
        ui.add_space(6.0);
        widgets::card(ui, |ui| {
            for issue in &issues {
                let color = if issue.blocking {
                    Color32::from_rgb(240, 110, 110)
                } else {
                    Color32::from_rgb(240, 180, 70)
                };
                let message = issue.localized(&i18n.borrow());
                ui.colored_label(
                    color,
                    format!(
                        "{} {}: {}",
                        if issue.blocking { "✗" } else { "⚠" },
                        issue.field,
                        message
                    ),
                );
            }
        });
    }

    // --- Akcje ---
    ui.add_space(8.0);
    ui.horizontal(|ui| {
        let can_start = !app.build_running
            && blocking.is_empty()
            && !app.detection_state.is_loading()
            && app.catalog.is_some();
        if ui
            .add_enabled(
                can_start,
                egui::Button::new(RichText::new(tr("▶ Start build")).strong()),
            )
            .clicked()
        {
            let ctx = ui.ctx().clone();
            app.start_build(&ctx);
        }
        if app.build_running && ui.button(tr("■ Cancel build")).clicked() {
            let ctx = ui.ctx().clone();
            app.cancel_build(&ctx);
        }
        if app.profile.build.dry_run {
            widgets::badge(ui, "DRY RUN", Color32::from_rgb(240, 180, 70));
        }
    });

    ui.add_space(6.0);
    ui.add(
        egui::ProgressBar::new(app.build_progress as f32 / 100.0)
            .desired_width(ui.available_width().min(760.0))
            .show_percentage(),
    );
    if !app.build_step.is_empty() {
        ui.label(RichText::new(format!("{} — {}", app.build_step, app.build_detail)).strong());
    }

    if !app.build_validation.is_empty() {
        ui.add_space(6.0);
        widgets::section_title(ui, &tr("Rootfs validation"));
        widgets::card(ui, |ui| {
            for (name, ok, detail) in &app.build_validation {
                ui.horizontal_wrapped(|ui| {
                    let (mark, color) = if *ok {
                        ("✓", Color32::from_rgb(80, 200, 130))
                    } else {
                        ("✗", Color32::from_rgb(240, 110, 110))
                    };
                    ui.label(RichText::new(mark).color(color).strong());
                    ui.label(RichText::new(name).monospace().strong());
                    ui.label(RichText::new(detail).size(12.0));
                });
            }
        });
    }

    if let Some(record) = &app.last_record {
        ui.add_space(6.0);
        widgets::section_title(ui, &tr("Build result"));
        widgets::card(ui, |ui| {
            let (ok, fail) = (tr("SUCCESS"), tr("ERROR"));
            widgets::status_badge(ui, record.success, &ok, &fail);
            ui.label(&record.message);
            if let Some(path) = &record.output_path {
                ui.label(RichText::new(format!("ISO: {path}")).monospace());
            }
            if let Some(sha) = &record.sha256 {
                ui.label(
                    RichText::new(format!("SHA-256: {sha}"))
                        .monospace()
                        .size(11.0),
                );
            }
            if record.size_bytes > 0 {
                let size = crate::utils::format_size(record.size_bytes);
                let duration = format!("{:.1}", record.duration_secs);
                ui.label(tr_args(
                    "Size: {size} · time: {time} s",
                    &[("size", &size), ("time", &duration)],
                ));
            }
        });
    }

    ui.add_space(6.0);
    widgets::section_title(ui, &tr("Build log"));
    widgets::card(ui, |ui| {
        if app.build_log.is_empty() {
            widgets::hint(ui, &tr("The log will appear when the build starts."));
        } else {
            egui::ScrollArea::vertical()
                .max_height(320.0)
                .stick_to_bottom(true)
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    for line in &app.build_log {
                        let color = match line.level {
                            crate::core::LogLevel::Error => Color32::from_rgb(240, 110, 110),
                            crate::core::LogLevel::Warn => Color32::from_rgb(240, 180, 70),
                            crate::core::LogLevel::Debug => Color32::from_gray(140),
                            crate::core::LogLevel::Info => ui.visuals().text_color(),
                        };
                        ui.label(
                            RichText::new(format!(
                                "{} [{}] {}",
                                line.timestamp,
                                line.level.as_str(),
                                line.message
                            ))
                            .monospace()
                            .size(11.5)
                            .color(color),
                        );
                    }
                });
        }
    });
}
