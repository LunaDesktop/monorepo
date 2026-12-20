use egui::{Color32, RichText};

use crate::app::LunaIsoApp;
use crate::bootloader;
use crate::profiles::{BuildMode, LiveVariant, SquashfsCompression};
use crate::ui::widgets;

pub fn show(app: &mut LunaIsoApp, ui: &mut egui::Ui) {
    ui.heading("Live + Build");
    ui.label("Konfiguracja Live ISO, bootloadera GRUB, wyjścia i uruchomienie budowy.");
    ui.add_space(8.0);

    let kernels: Vec<String> = app
        .system
        .as_ref()
        .map(|s| s.kernels.iter().map(|k| k.version.clone()).collect())
        .unwrap_or_default();

    // --- Podsumowanie ---
    widgets::section_title(ui, "Projekt");
    widgets::card(ui, |ui| {
        egui::Grid::new("build_summary")
            .num_columns(2)
            .spacing([18.0, 4.0])
            .show(ui, |ui| {
                widgets::key_value(
                    ui,
                    "Profil",
                    &format!("{} ({})", app.profile.identity.name, app.profile_name),
                );
                widgets::key_value(ui, "Tryb budowy", app.profile.base.mode.label());
                widgets::key_value(
                    ui,
                    "Pakiety",
                    &format!("{} wybranych", app.selected_count()),
                );
                widgets::key_value(
                    ui,
                    "Szacowany ISO",
                    &crate::utils::format_size(app.estimated_iso_bytes()),
                );
                widgets::key_value(ui, "Wariant Live", app.profile.live.variant.label());
                widgets::key_value(ui, "Bootloader", "GRUB (BIOS + UEFI)");
                widgets::key_value(
                    ui,
                    "Wynik",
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
    widgets::section_title(ui, "System bazowy");
    widgets::card(ui, |ui| {
        ui.horizontal_wrapped(|ui| {
            for mode in [BuildMode::Rebuild, BuildMode::Snapshot] {
                ui.selectable_value(&mut app.profile.base.mode, mode, mode.label());
            }
        });
        let mut source_root = app.profile.base.source_root.display().to_string();
        if ui
            .horizontal(|ui| {
                ui.label("Źródło Snapshot:");
                ui.add(egui::TextEdit::singleline(&mut source_root).desired_width(260.0))
                    .changed()
            })
            .inner
        {
            app.profile.base.source_root = std::path::PathBuf::from(source_root.trim());
        }
        widgets::hint(
            ui,
            "Rebuild = czysty rootfs z pakietów repozytorium. Snapshot = kopia bieżącego systemu z wykluczeniami (/proc, /sys, /dev, /run, /home, sekrety, montowania).",
        );
    });

    // --- Live ---
    ui.add_space(6.0);
    widgets::section_title(ui, "Live ISO");
    widgets::card(ui, |ui| {
        ui.checkbox(
            &mut app.profile.live.enabled,
            RichText::new("Włącz tryb Live").strong(),
        );
        ui.horizontal_wrapped(|ui| {
            for variant in LiveVariant::all() {
                ui.selectable_value(&mut app.profile.live.variant, *variant, variant.label());
            }
        });
        if !app.profile.live.enabled {
            widgets::hint(ui, "Tryb Live wyłączony — ISO nie zostanie zbudowane.");
            return;
        }
        ui.add_space(4.0);
        egui::Grid::new("live_grid")
            .num_columns(2)
            .spacing([18.0, 8.0])
            .show(ui, |ui| {
                ui.label("Jądro");
                egui::ComboBox::from_id_salt("live_kernel")
                    .selected_text(
                        app.profile
                            .live
                            .kernel
                            .clone()
                            .unwrap_or_else(|| "Auto (najnowsze w /boot)".into()),
                    )
                    .show_ui(ui, |ui| {
                        ui.selectable_value(
                            &mut app.profile.live.kernel,
                            None,
                            "Auto (najnowsze w /boot)",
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
                ui.label("Przebuduj initramfs (dracut)");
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
                    "overlay z etykiety persistence",
                );
                ui.end_row();
                ui.label("Wykrywanie sprzętu");
                ui.checkbox(
                    &mut app.profile.live.hardware_detect,
                    "Automatyczne wykrywanie sprzętu",
                );
                ui.end_row();
                ui.label("Usługi");
                ui.checkbox(
                    &mut app.profile.live.autostart_services,
                    "Automatyczne uruchamianie usług",
                );
                ui.end_row();
                ui.label("Użytkownik Live");
                ui.text_edit_singleline(&mut app.profile.live.live_user);
                ui.end_row();
                ui.label("Imię i nazwisko");
                ui.text_edit_singleline(&mut app.profile.live.live_user_full_name);
                ui.end_row();
                ui.label("Hasło Live");
                ui.add(
                    egui::TextEdit::singleline(&mut app.profile.live.live_password)
                        .password(true)
                        .hint_text("puste = konto zablokowane (autologin)"),
                );
                ui.end_row();
                ui.label("Autologin");
                ui.checkbox(&mut app.profile.live.autologin, "Automatyczne logowanie");
                ui.end_row();
                ui.label("Rozdzielczość");
                ui.text_edit_singleline(&mut app.profile.live.resolution);
                ui.end_row();
                ui.label("Hostname");
                ui.text_edit_singleline(&mut app.profile.live.hostname);
                ui.end_row();
                ui.label("Strefa czasowa");
                ui.add(
                    egui::TextEdit::singleline(&mut app.profile.live.timezone)
                        .hint_text("np. Europe/Warsaw"),
                );
                ui.end_row();
                ui.label("Locale");
                ui.add(
                    egui::TextEdit::singleline(&mut app.profile.live.locale)
                        .hint_text("np. pl_PL.UTF-8"),
                );
                ui.end_row();
                ui.label("Klawiatura");
                ui.horizontal(|ui| {
                    ui.add(
                        egui::TextEdit::singleline(&mut app.profile.live.keyboard_layout)
                            .desired_width(80.0)
                            .hint_text("pl"),
                    );
                    ui.label("wariant");
                    ui.add(
                        egui::TextEdit::singleline(&mut app.profile.live.keyboard_variant)
                            .desired_width(80.0),
                    );
                });
                ui.end_row();
                ui.label("Logo (ścieżka)");
                ui.text_edit_singleline(&mut app.profile.live.logo);
                ui.end_row();
                ui.label("Tapeta (ścieżka)");
                ui.text_edit_singleline(&mut app.profile.live.wallpaper);
                ui.end_row();
                ui.label("Dodatkowe parametry jądra");
                ui.add(
                    egui::TextEdit::singleline(&mut app.profile.live.extra_kernel_cmdline)
                        .hint_text("np. quiet splash"),
                );
                ui.end_row();
            });
    });

    // --- Bootloader ---
    ui.add_space(6.0);
    widgets::section_title(ui, "Bootloader (GRUB)");
    widgets::card(ui, |ui| {
        let (available, detail) = bootloader::bootloader_availability();
        ui.horizontal(|ui| {
            widgets::status_badge(ui, available, "dostępny", "niedostępny");
            ui.label(RichText::new(detail).size(12.0));
        });
        egui::Grid::new("boot_grid")
            .num_columns(2)
            .spacing([18.0, 8.0])
            .show(ui, |ui| {
                ui.label("UEFI");
                ui.checkbox(&mut app.profile.bootloader.uefi, "Obsługa UEFI");
                ui.end_row();
                ui.label("Legacy BIOS");
                ui.checkbox(
                    &mut app.profile.bootloader.legacy_bios,
                    "Obsługa Legacy BIOS",
                );
                ui.end_row();
                ui.label("Timeout menu");
                ui.add(
                    egui::DragValue::new(&mut app.profile.bootloader.timeout_secs)
                        .range(0..=120)
                        .suffix(" s"),
                );
                ui.end_row();
                ui.label("Domyślny wpis");
                ui.add(
                    egui::TextEdit::singleline(&mut app.profile.bootloader.default_entry)
                        .hint_text("Live / safe graphics"),
                );
                ui.end_row();
                ui.label("Parametry jądra");
                ui.add(
                    egui::TextEdit::singleline(&mut app.profile.bootloader.kernel_cmdline)
                        .hint_text("np. quiet loglevel=3"),
                );
                ui.end_row();
                ui.label("Wpis safe graphics");
                ui.checkbox(
                    &mut app.profile.bootloader.safe_graphics_entry,
                    "Dodaj wpis z nomodeset",
                );
                ui.end_row();
            });
        let label = app.profile.iso.volume_label.clone();
        let cfg = bootloader::generate_grub_cfg(&app.profile, &label);
        egui::CollapsingHeader::new("Podgląd grub.cfg").show(ui, |ui| {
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
    widgets::section_title(ui, "Obraz ISO");
    widgets::card(ui, |ui| {
        egui::Grid::new("build_output_grid")
            .num_columns(2)
            .spacing([18.0, 8.0])
            .show(ui, |ui| {
                ui.label("Nazwa pliku ISO");
                ui.text_edit_singleline(&mut app.profile.iso.filename);
                ui.end_row();
                let mut output_dir = app.profile.iso.output_dir.display().to_string();
                ui.label("Katalog zapisu");
                if ui
                    .add(egui::TextEdit::singleline(&mut output_dir).desired_width(380.0))
                    .changed()
                {
                    app.profile.iso.output_dir = std::path::PathBuf::from(output_dir.trim());
                }
                ui.end_row();
                ui.label("Etykieta woluminu");
                ui.text_edit_singleline(&mut app.profile.iso.volume_label);
                ui.end_row();
                ui.label("Architektura");
                ui.text_edit_singleline(&mut app.profile.iso.architecture);
                ui.end_row();
                ui.label("Kompresja SquashFS");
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
                    ui.label("poziom");
                    ui.add(
                        egui::DragValue::new(&mut app.profile.iso.compression_level).range(0..=22),
                    );
                    ui.label("blok");
                    ui.add(
                        egui::DragValue::new(&mut app.profile.iso.block_size_kb)
                            .range(1..=16384)
                            .suffix(" KiB"),
                    );
                });
                ui.end_row();
                ui.label("Katalog roboczy");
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
                            .hint_text("/var/tmp (domyślnie)")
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
            ui.checkbox(&mut app.profile.build.dry_run, "Dry Run (nic nie wykonuj)");
            ui.checkbox(
                &mut app.profile.build.keep_work_dir,
                "Zachowaj katalog roboczy",
            );
            ui.checkbox(
                &mut app.profile.build.verify_signatures,
                "Weryfikuj podpisy GPG",
            );
            ui.checkbox(&mut app.profile.build.verbose_logging, "Szczegółowy log");
            ui.checkbox(&mut app.profile.iso.write_checksum, "Zapisz SHA-256");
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
                ui.colored_label(
                    color,
                    format!(
                        "{} {}: {}",
                        if issue.blocking { "✗" } else { "⚠" },
                        issue.field,
                        issue.message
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
                egui::Button::new(RichText::new("▶ Rozpocznij budowę").strong()),
            )
            .clicked()
        {
            let ctx = ui.ctx().clone();
            app.start_build(&ctx);
        }
        if app.build_running && ui.button("■ Anuluj budowę").clicked() {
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
        widgets::section_title(ui, "Walidacja rootfs");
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
        widgets::section_title(ui, "Wynik budowy");
        widgets::card(ui, |ui| {
            widgets::status_badge(ui, record.success, "SUKCES", "BŁĄD");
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
                ui.label(format!(
                    "Rozmiar: {} · czas: {:.1} s",
                    crate::utils::format_size(record.size_bytes),
                    record.duration_secs
                ));
            }
        });
    }

    ui.add_space(6.0);
    widgets::section_title(ui, "Log budowania");
    widgets::card(ui, |ui| {
        if app.build_log.is_empty() {
            widgets::hint(ui, "Log pojawi się po rozpoczęciu budowy.");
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
