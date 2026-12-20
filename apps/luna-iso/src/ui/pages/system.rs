use egui::{Color32, RichText};

use crate::app::{LunaIsoApp, Page};
use crate::ui::widgets;

pub fn show(app: &mut LunaIsoApp, ui: &mut egui::Ui) {
    ui.heading("System");
    ui.label("Wykryty system, narzędzia budowania i stan projektu. Poniżej szybki dostęp do kolejnych kroków.");
    ui.add_space(6.0);

    ui.horizontal(|ui| {
        if ui.button("Ponów wykrywanie").clicked() {
            let ctx = ui.ctx().clone();
            app.redetect(&ctx);
        }
        if app.detection_state.is_loading() {
            ui.spinner();
            ui.label("Analizuję system Linux...");
        }
        if let Some(error) = app.detection_state.error() {
            ui.colored_label(Color32::from_rgb(240, 110, 110), error);
        }
    });
    ui.add_space(8.0);

    let Some(system) = app.system.clone() else {
        widgets::hint(
            ui,
            "Brak danych o systemie — poczekaj na zakończenie wykrywania.",
        );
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
            "Wykryty system",
            &system.os.display_name(),
            &system.hardware.kernel,
        );
        widgets::stat_card(ui, "Menedżer pakietów", &pm, "backend PAG/autodetekcja");
        widgets::stat_card(
            ui,
            "Wybrane pakiety",
            &app.selected_count().to_string(),
            &format!(
                "z {} zainstalowanych",
                app.catalog
                    .as_ref()
                    .map(|c| c.installed_count())
                    .unwrap_or(0)
            ),
        );
        widgets::stat_card(
            ui,
            "Szacowany ISO",
            &crate::utils::format_size(app.estimated_iso_bytes()),
            &format!(
                "paczki: {}",
                crate::utils::format_size(app.estimated_package_bytes())
            ),
        );
    });

    ui.add_space(8.0);
    ui.horizontal_wrapped(|ui| {
        for (page, label) in [
            (Page::Packages, "1. Wybierz pakiety"),
            (Page::Build, "2. Live + Build"),
            (Page::Profiles, "Profile"),
            (Page::Settings, "Ustawienia"),
        ] {
            if ui.button(label).clicked() {
                app.page = page;
            }
        }
    });

    ui.add_space(8.0);
    ui.columns(2, |cols| {
        widgets::section_title(&mut cols[0], "Dystrybucja i sprzęt");
        widgets::card(&mut cols[0], |ui| {
            egui::Grid::new("sys_basic")
                .num_columns(2)
                .spacing([18.0, 4.0])
                .show(ui, |ui| {
                    widgets::key_value(ui, "Dystrybucja", &system.os.display_name());
                    widgets::key_value(ui, "ID", &system.os.id);
                    widgets::key_value(ui, "Wersja", &system.os.version);
                    widgets::key_value(ui, "Architektura", &system.hardware.arch);
                    widgets::key_value(ui, "Kernel", &system.hardware.kernel);
                    widgets::key_value(ui, "Hostname", &system.hardware.hostname);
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
                        "Init system",
                        system.init_system.as_deref().unwrap_or("—"),
                    );
                    widgets::key_value(
                        ui,
                        "Bootloader",
                        system.bootloader.as_deref().unwrap_or("—"),
                    );
                    widgets::key_value(ui, "UEFI", if system.efi { "tak" } else { "nie" });
                    widgets::key_value(
                        ui,
                        "Sesja Live",
                        if system.is_live { "tak" } else { "nie" },
                    );
                });
        });

        widgets::section_title(&mut cols[1], "Gotowość projektu");
        widgets::card(&mut cols[1], |ui| {
            let checks: Vec<(bool, String)> = vec![
                (true, "System wykryty".into()),
                (app.catalog.is_some(), "Katalog pakietów załadowany".into()),
                (
                    system.package_manager.is_some(),
                    "Menedżer pakietów PAG rozpoznany".into(),
                ),
                (
                    !app.profile.live.live_user.trim().is_empty(),
                    "Użytkownik Live skonfigurowany".into(),
                ),
                (
                    !app.profile.iso.filename.trim().is_empty(),
                    "Nazwa i lokalizacja ISO ustawione".into(),
                ),
                (
                    app.current_profile_issues().iter().all(|i| !i.blocking),
                    "Brak blokujących błędów profilu".into(),
                ),
                (
                    missing_tools.is_empty(),
                    if missing_tools.is_empty() {
                        "Wymagane narzędzia dostępne".into()
                    } else {
                        format!("Brak narzędzi: {}", missing_tools.join(", "))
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
    widgets::section_title(ui, "Repozytoria PAG");
    widgets::card(ui, |ui| {
        if system.repositories.is_empty() {
            widgets::hint(ui, "Brak wykrytych repozytoriów.");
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
            ui.label(format!(
                "Pakiety: {} zainstalowanych, {} dostępnych, {} krytycznych; osierocone: {}",
                catalog.installed_count(),
                catalog.available_count(),
                catalog.analyzed.iter().filter(|a| a.critical).count(),
                catalog.orphan_packages.len()
            ));
        }
    });

    ui.add_space(8.0);
    widgets::section_title(ui, "Narzędzia budowania ISO");
    widgets::card(ui, |ui| {
        egui::Grid::new("sys_tools")
            .num_columns(4)
            .striped(true)
            .show(ui, |ui| {
                ui.label(RichText::new("Narzędzie").strong());
                ui.label(RichText::new("Status").strong());
                ui.label(RichText::new("Wymagane").strong());
                ui.label(RichText::new("Przeznaczenie").strong());
                ui.end_row();
                for tool in &system.tools {
                    ui.label(RichText::new(&tool.name).monospace());
                    widgets::status_badge(ui, tool.available, "dostępne", "brak");
                    ui.label(if tool.required { "tak" } else { "opcjonalne" });
                    ui.label(RichText::new(&tool.purpose).size(11.0));
                    ui.end_row();
                }
            });
    });

    ui.add_space(8.0);
    widgets::section_title(ui, "Dyski i jądra");
    widgets::card(ui, |ui| {
        for disk in &system.disk_usage {
            ui.horizontal(|ui| {
                ui.label(RichText::new(&disk.mount).monospace().strong());
                ui.add(
                    egui::ProgressBar::new(disk.percent_used() / 100.0)
                        .desired_width(220.0)
                        .show_percentage(),
                );
                ui.label(format!(
                    "{} / {} (wolne {})",
                    crate::utils::format_size(disk.used_bytes),
                    crate::utils::format_size(disk.total_bytes),
                    crate::utils::format_size(disk.available_bytes)
                ));
            });
        }
        if system.kernels.is_empty() {
            widgets::hint(ui, "Nie znaleziono jąder w /boot.");
        } else {
            for kernel in &system.kernels {
                ui.label(format!(
                    "{} — {} (initramfs: {})",
                    kernel.version,
                    kernel.vmlinuz.display(),
                    kernel
                        .initramfs
                        .as_ref()
                        .map(|p| p.display().to_string())
                        .unwrap_or_else(|| "brak".into())
                ));
            }
        }
        if !system.desktop_sessions.is_empty() {
            ui.add_space(4.0);
            ui.label(RichText::new("Sesje graficzne:").strong());
            for session in &system.desktop_sessions {
                ui.label(format!(
                    "{} [{}] — {} (env: {})",
                    session.name, session.kind, session.exec, session.environment
                ));
            }
        }
    });
}
