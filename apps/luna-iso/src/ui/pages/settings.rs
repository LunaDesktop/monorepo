use std::rc::Rc;

use egui::RichText;

use crate::app::{LunaIsoApp, ThemeMode};
use crate::ui::widgets;

pub fn show(app: &mut LunaIsoApp, ui: &mut egui::Ui) {
    let i18n = Rc::clone(&app.i18n);
    let tr = |key: &str| crate::i18n::tr(&i18n, key);
    let tr_args = |key: &str, args: &[(&str, &str)]| crate::i18n::tr_args(&i18n, key, args);

    ui.heading(tr("Settings"));
    ui.label(tr("Interface, default build behavior and paths."));
    ui.add_space(8.0);

    widgets::section_title(ui, &tr("Appearance"));
    widgets::card(ui, |ui| {
        ui.horizontal(|ui| {
            ui.label(tr("Theme:"));
            for mode in ThemeMode::all() {
                let label = tr(mode.key());
                ui.selectable_value(&mut app.settings.theme, *mode, label);
            }
        });
    });

    ui.add_space(8.0);
    widgets::section_title(ui, &tr("Building"));
    widgets::card(ui, |ui| {
        ui.checkbox(
            &mut app.settings.default_dry_run,
            tr("Run dry-run by default for new profiles"),
        );
        ui.checkbox(
            &mut app.settings.verbose_logging,
            tr("Verbose logging (tracing debug)"),
        );
        ui.checkbox(
            &mut app.settings.profile_yaml,
            tr("Prefer YAML profiles when saving"),
        );
        ui.horizontal(|ui| {
            if ui.button(tr("Save settings")).clicked() {
                let ctx = ui.ctx().clone();
                app.save_settings(&ctx);
            }
            if ui.button(tr("Restore defaults")).clicked() {
                app.settings = crate::app::AppSettings::default();
            }
        });
    });

    ui.add_space(8.0);
    widgets::section_title(ui, &tr("Paths"));
    widgets::card(ui, |ui| {
        egui::Grid::new("settings_paths")
            .num_columns(2)
            .spacing([18.0, 4.0])
            .show(ui, |ui| {
                widgets::key_value(
                    ui,
                    &tr("Settings"),
                    &crate::app::AppSettings::path().display().to_string(),
                );
                widgets::key_value(
                    ui,
                    &tr("Profiles"),
                    &app.profile_store.dir().display().to_string(),
                );
                widgets::key_value(
                    ui,
                    &tr("Build history"),
                    &crate::build::history_path().display().to_string(),
                );
                widgets::key_value(
                    ui,
                    &tr("Log directory"),
                    &crate::logging::default_log_dir().display().to_string(),
                );
                widgets::key_value(
                    ui,
                    &tr("Default work directory"),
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
    widgets::section_title(ui, &tr("About"));
    widgets::card(ui, |ui| {
        ui.label(
            RichText::new(tr_args(
                "Luna ISO {version} (MVP)",
                &[("version", env!("CARGO_PKG_VERSION"))],
            ))
            .strong(),
        );
        ui.label(tr(
            "Rust edition 2024, egui/eframe, PAG backend, SquashFS + GRUB + xorriso.",
        ));
        ui.label(tr(
            "System operations are separated from the GUI, executed without a shell and with host protection. Real builds use pkexec with a 0600 JSON plan.",
        ));
        ui.label(RichText::new(tr("License: GPL-3.0-or-later")).size(12.0));
    });
}
