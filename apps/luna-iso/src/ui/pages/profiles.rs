use std::rc::Rc;

use egui::{Color32, RichText};

use crate::app::LunaIsoApp;
use crate::ui::widgets;

pub fn show(app: &mut LunaIsoApp, ui: &mut egui::Ui) {
    let i18n = Rc::clone(&app.i18n);
    let tr = |key: &str| crate::i18n::tr(&i18n, key);
    let tr_args = |key: &str, args: &[(&str, &str)]| crate::i18n::tr_args(&i18n, key, args);

    ui.heading(tr("Profiles"));
    ui.label(tr(
        "Luna ISO project profiles (TOML/YAML): save, load, export, import.",
    ));
    ui.add_space(8.0);

    let ctx = ui.ctx().clone();

    widgets::section_title(ui, &tr("Current profile"));
    widgets::card(ui, |ui| {
        ui.horizontal_wrapped(|ui| {
            ui.label(tr("Profile name"));
            ui.add(egui::TextEdit::singleline(&mut app.profile_name_input).desired_width(220.0));
            ui.checkbox(&mut app.profile_format_yaml, tr("YAML (instead of TOML)"));
            let yaml = app.profile_format_yaml;
            if ui.button(tr("Save")).clicked() {
                let name = app.profile_name_input.trim().to_owned();
                if name.is_empty() {
                    let message = tr("Enter a profile name");
                    app.toast(message, Some(&ctx));
                } else {
                    app.save_profile_named(&name, yaml, &ctx);
                }
            }
            if ui.button(tr("New profile")).clicked() {
                app.new_profile(&ctx);
            }
            if ui.button(tr("Refresh list")).clicked() {
                app.refresh_profiles();
            }
            if ui.button(tr("Save copy")).clicked() {
                let name = if app.profile_name_input.trim().is_empty() {
                    "copy".to_owned()
                } else {
                    format!("{}-copy", app.profile_name_input.trim())
                };
                app.duplicate_current_profile(&name, yaml, &ctx);
            }
        });
        ui.add_space(4.0);
        widgets::hint(
            ui,
            &tr(
                "Profile contains: distribution identity, base mode and source, repositories, selected/excluded packages, Live, GRUB bootloader, compression, ISO output and extra files. Passwords are not saved.",
            ),
        );
        ui.label(
            RichText::new(tr_args(
                "Profiles directory: {dir}",
                &[("dir", &app.profile_store.dir().display().to_string())],
            ))
            .monospace()
            .size(11.0),
        );
    });

    ui.add_space(8.0);
    widgets::section_title(ui, &tr("Saved profiles"));
    widgets::card(ui, |ui| {
        if app.profiles.is_empty() {
            widgets::hint(ui, &tr("No saved profiles."));
        } else {
            let entries = app.profiles.clone();
            egui::Grid::new("profiles_grid")
                .striped(true)
                .num_columns(3)
                .spacing([12.0, 4.0])
                .show(ui, |ui| {
                    ui.label(RichText::new(tr("Name")).strong());
                    ui.label(RichText::new(tr("File")).strong());
                    ui.label(RichText::new(tr("Actions")).strong());
                    ui.end_row();
                    for entry in entries {
                        ui.label(RichText::new(&entry.name).strong());
                        ui.label(
                            RichText::new(entry.path.display().to_string())
                                .monospace()
                                .size(11.0),
                        );
                        ui.horizontal(|ui| {
                            if ui.button(tr("Load")).clicked() {
                                app.load_profile_entry(&entry.path, &ctx);
                            }
                            if ui.button(tr("Remove")).clicked() {
                                app.delete_profile_named(&entry.name, &ctx);
                            }
                        });
                        ui.end_row();
                    }
                });
        }
    });

    ui.add_space(8.0);
    widgets::section_title(ui, &tr("Export / Import"));
    widgets::card(ui, |ui| {
        ui.horizontal_wrapped(|ui| {
            ui.label(tr("Export current profile to:"));
            ui.add(
                egui::TextEdit::singleline(&mut app.export_path)
                    .hint_text(tr("/path/profile.toml or .yaml"))
                    .desired_width(320.0),
            );
            if ui.button(tr("Export")).clicked() {
                let destination = if app.export_path.trim().is_empty() {
                    app.profile_store
                        .dir()
                        .join(format!("{}.toml", app.profile_name))
                        .display()
                        .to_string()
                } else {
                    app.export_path.trim().to_owned()
                };
                app.export_profile_to(&destination, &ctx);
            }
        });
        ui.add_space(4.0);
        ui.horizontal_wrapped(|ui| {
            ui.label(tr("Import profile from:"));
            ui.add(
                egui::TextEdit::singleline(&mut app.import_path)
                    .hint_text(tr("/path/profile.toml or .yaml"))
                    .desired_width(320.0),
            );
            ui.label(tr("as"));
            ui.add(egui::TextEdit::singleline(&mut app.profile_name_input).desired_width(150.0));
            if ui.button(tr("Import")).clicked() {
                let name = app.profile_name_input.trim().to_owned();
                let path = app.import_path.trim().to_owned();
                let yaml = app.profile_format_yaml;
                if name.is_empty() || path.is_empty() {
                    let message = tr("Enter the import path and profile name");
                    app.toast(message, Some(&ctx));
                } else {
                    app.import_profile_from(&path, &name, yaml, &ctx);
                }
            }
        });
    });

    ui.add_space(8.0);
    widgets::section_title(ui, &tr("Profile details"));
    widgets::card(ui, |ui| {
        ui.label(tr_args(
            "Schema: v{version}",
            &[("version", &app.profile.schema_version.to_string())],
        ));
        ui.label(tr_args(
            "Packages: {selected} selected, {excluded} excluded",
            &[
                ("selected", &app.profile.packages.selected.len().to_string()),
                ("excluded", &app.profile.packages.excluded.len().to_string()),
            ],
        ));
        ui.label(tr_args(
            "Repositories: {count}",
            &[("count", &app.profile.base.repositories.len().to_string())],
        ));
        ui.label(tr_args(
            "Extra files: {count}",
            &[("count", &app.profile.extra_files.len().to_string())],
        ));
        if app.profile.live.password_configured() {
            ui.colored_label(
                Color32::from_rgb(240, 180, 70),
                tr("Live password is set (not saved in the profile)."),
            );
        }
    });
}
