use egui::RichText;

use crate::app::{LunaIsoApp, ThemeMode};
use crate::ui::widgets;

pub fn show(app: &mut LunaIsoApp, ui: &mut egui::Ui) {
    ui.heading("Ustawienia");
    ui.label("Interfejs, domyślne zachowanie budowy i ścieżki.");
    ui.add_space(8.0);

    widgets::section_title(ui, "Wygląd");
    widgets::card(ui, |ui| {
        ui.horizontal(|ui| {
            ui.label("Motyw:");
            for mode in ThemeMode::all() {
                ui.selectable_value(&mut app.settings.theme, *mode, mode.label());
            }
        });
    });

    ui.add_space(8.0);
    widgets::section_title(ui, "Budowanie");
    widgets::card(ui, |ui| {
        ui.checkbox(
            &mut app.settings.default_dry_run,
            "Domyślnie uruchamiaj Dry Run dla nowych profili",
        );
        ui.checkbox(
            &mut app.settings.verbose_logging,
            "Szczegółowe logowanie (tracing debug)",
        );
        ui.checkbox(
            &mut app.settings.profile_yaml,
            "Preferuj profile YAML przy zapisie",
        );
        ui.horizontal(|ui| {
            if ui.button("Zapisz ustawienia").clicked() {
                let ctx = ui.ctx().clone();
                app.save_settings(&ctx);
            }
            if ui.button("Przywróć domyślne").clicked() {
                app.settings = crate::app::AppSettings::default();
            }
        });
    });

    ui.add_space(8.0);
    widgets::section_title(ui, "Ścieżki");
    widgets::card(ui, |ui| {
        egui::Grid::new("settings_paths")
            .num_columns(2)
            .spacing([18.0, 4.0])
            .show(ui, |ui| {
                widgets::key_value(
                    ui,
                    "Ustawienia",
                    &crate::app::AppSettings::path().display().to_string(),
                );
                widgets::key_value(
                    ui,
                    "Profile",
                    &app.profile_store.dir().display().to_string(),
                );
                widgets::key_value(
                    ui,
                    "Historia buildów",
                    &crate::build::history_path().display().to_string(),
                );
                widgets::key_value(
                    ui,
                    "Katalog logów",
                    &crate::logging::default_log_dir().display().to_string(),
                );
                widgets::key_value(
                    ui,
                    "Domyślny katalog roboczy",
                    &app.profile
                        .build
                        .work_dir
                        .as_ref()
                        .map(|p| p.display().to_string())
                        .unwrap_or_else(|| "/var/tmp".into()),
                );
            });
    });

    ui.add_space(8.0);
    widgets::section_title(ui, "O aplikacji");
    widgets::card(ui, |ui| {
        ui.label(RichText::new(format!("Luna ISO {} (MVP)", env!("CARGO_PKG_VERSION"))).strong());
        ui.label("Rust edition 2024, egui/eframe, backend PAG, SquashFS + GRUB + xorriso.");
        ui.label("Operacje systemowe są odseparowane od GUI, wykonywane bez powłoki i z ochroną hosta. Budowa rzeczywista używa pkexec z planem JSON 0600.");
        ui.label(RichText::new("Licencja: GPL-3.0-or-later").size(12.0));
    });
}
