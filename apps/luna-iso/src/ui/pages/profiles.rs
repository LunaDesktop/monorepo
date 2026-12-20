use egui::{Color32, RichText};

use crate::app::LunaIsoApp;
use crate::ui::widgets;

pub fn show(app: &mut LunaIsoApp, ui: &mut egui::Ui) {
    ui.heading("Profile");
    ui.label("Profile projektu Luna-ISO (TOML/YAML): zapis, wczytywanie, eksport, import.");
    ui.add_space(8.0);

    let ctx = ui.ctx().clone();

    widgets::section_title(ui, "Bieżący profil");
    widgets::card(ui, |ui| {
        ui.horizontal_wrapped(|ui| {
            ui.label("Nazwa profilu");
            ui.add(egui::TextEdit::singleline(&mut app.profile_name_input).desired_width(220.0));
            ui.checkbox(&mut app.profile_format_yaml, "YAML (zamiast TOML)");
            let yaml = app.profile_format_yaml;
            if ui.button("Zapisz").clicked() {
                let name = app.profile_name_input.trim().to_owned();
                if name.is_empty() {
                    app.toast("Podaj nazwę profilu", Some(&ctx));
                } else {
                    app.save_profile_named(&name, yaml, &ctx);
                }
            }
            if ui.button("Nowy profil").clicked() {
                app.new_profile(&ctx);
            }
            if ui.button("Odśwież listę").clicked() {
                app.refresh_profiles();
            }
            if ui.button("Zapisz kopię").clicked() {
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
            "Profil zawiera: tożsamość dystrybucji, tryb i źródło bazy, repozytoria, wybrane/wykluczone pakiety, Live, bootloader GRUB, kompresję, wyjście ISO i pliki dodatkowe. Hasła nie są zapisywane.",
        );
        ui.label(
            RichText::new(format!(
                "Katalog profili: {}",
                app.profile_store.dir().display()
            ))
            .monospace()
            .size(11.0),
        );
    });

    ui.add_space(8.0);
    widgets::section_title(ui, "Zapisane profile");
    widgets::card(ui, |ui| {
        if app.profiles.is_empty() {
            widgets::hint(ui, "Brak zapisanych profili.");
        } else {
            let entries = app.profiles.clone();
            egui::Grid::new("profiles_grid")
                .striped(true)
                .num_columns(3)
                .spacing([12.0, 4.0])
                .show(ui, |ui| {
                    ui.label(RichText::new("Nazwa").strong());
                    ui.label(RichText::new("Plik").strong());
                    ui.label(RichText::new("Akcje").strong());
                    ui.end_row();
                    for entry in entries {
                        ui.label(RichText::new(&entry.name).strong());
                        ui.label(
                            RichText::new(entry.path.display().to_string())
                                .monospace()
                                .size(11.0),
                        );
                        ui.horizontal(|ui| {
                            if ui.button("Wczytaj").clicked() {
                                app.load_profile_entry(&entry.path, &ctx);
                            }
                            if ui.button("Usuń").clicked() {
                                app.delete_profile_named(&entry.name, &ctx);
                            }
                        });
                        ui.end_row();
                    }
                });
        }
    });

    ui.add_space(8.0);
    widgets::section_title(ui, "Eksport / Import");
    widgets::card(ui, |ui| {
        ui.horizontal_wrapped(|ui| {
            ui.label("Eksport bieżącego profilu do:");
            ui.add(
                egui::TextEdit::singleline(&mut app.export_path)
                    .hint_text("/ścieżka/profil.toml lub .yaml")
                    .desired_width(320.0),
            );
            if ui.button("Eksportuj").clicked() {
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
            ui.label("Importuj profil z:");
            ui.add(
                egui::TextEdit::singleline(&mut app.import_path)
                    .hint_text("/ścieżka/profil.toml lub .yaml")
                    .desired_width(320.0),
            );
            ui.label("jako");
            ui.add(egui::TextEdit::singleline(&mut app.profile_name_input).desired_width(150.0));
            if ui.button("Importuj").clicked() {
                let name = app.profile_name_input.trim().to_owned();
                let path = app.import_path.trim().to_owned();
                let yaml = app.profile_format_yaml;
                if name.is_empty() || path.is_empty() {
                    app.toast("Podaj ścieżkę importu i nazwę profilu", Some(&ctx));
                } else {
                    app.import_profile_from(&path, &name, yaml, &ctx);
                }
            }
        });
    });

    ui.add_space(8.0);
    widgets::section_title(ui, "Szczegóły profilu");
    widgets::card(ui, |ui| {
        ui.label(format!("Schema: v{}", app.profile.schema_version));
        ui.label(format!(
            "Pakiety: {} wybranych, {} wykluczonych",
            app.profile.packages.selected.len(),
            app.profile.packages.excluded.len()
        ));
        ui.label(format!(
            "Repozytoria: {}",
            app.profile.base.repositories.len()
        ));
        ui.label(format!(
            "Dodatkowe pliki: {}",
            app.profile.extra_files.len()
        ));
        if app.profile.live.password_configured() {
            ui.colored_label(
                Color32::from_rgb(240, 180, 70),
                "Ustawiono hasło Live (nie jest zapisywane w profilu).",
            );
        }
    });
}
