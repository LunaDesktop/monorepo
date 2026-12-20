//! Główna powłoka GUI (egui/eframe): 5 ekranów MVP.

pub mod pages;
pub mod theme;
pub mod widgets;

use egui::{Align2, Color32, RichText};

use crate::app::{LunaIsoApp, Page};

pub fn show(app: &mut LunaIsoApp, ctx: &egui::Context) {
    theme::apply(ctx, app.settings.theme);

    egui::TopBottomPanel::top("luna_top").show(ctx, |ui| {
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            ui.label(RichText::new("Luna ISO").size(20.0).strong());
            ui.label(
                RichText::new("Distribution Builder — MVP")
                    .size(12.0)
                    .color(Color32::from_gray(145)),
            );
            ui.add_space(12.0);
            if app.detection_state.is_loading() {
                ui.spinner();
                ui.label("wykrywanie systemu...");
            }
            if let Some(error) = app.detection_state.error() {
                ui.colored_label(
                    Color32::from_rgb(240, 110, 110),
                    format!("błąd detekcji: {error}"),
                );
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let next_theme = match app.settings.theme {
                    crate::app::ThemeMode::Dark => crate::app::ThemeMode::Light,
                    crate::app::ThemeMode::Light => crate::app::ThemeMode::System,
                    crate::app::ThemeMode::System => crate::app::ThemeMode::Dark,
                };
                if ui
                    .button(format!("Motyw: {}", app.settings.theme.label()))
                    .clicked()
                {
                    app.settings.theme = next_theme;
                    let _ = app.settings.save();
                }
                if app.profile.build.dry_run {
                    widgets::badge(ui, "DRY RUN", Color32::from_rgb(240, 180, 70));
                }
                ui.label(RichText::new(&app.profile_name).monospace());
                ui.label(RichText::new("Profil:").color(Color32::from_gray(145)));
            });
        });
        ui.add_space(4.0);
    });

    egui::SidePanel::left("luna_nav")
        .resizable(false)
        .exact_width(220.0)
        .show(ctx, |ui| {
            ui.add_space(8.0);
            for page in Page::all() {
                let selected = app.page == *page;
                if ui
                    .add_sized(
                        [204.0, 30.0],
                        egui::SelectableLabel::new(selected, page.short()),
                    )
                    .clicked()
                {
                    app.page = *page;
                }
            }
            ui.add_space(10.0);
            ui.separator();
            ui.add_space(6.0);
            widgets::card(ui, |ui| {
                ui.label(RichText::new("Projekt").strong());
                ui.label(format!("Pakiety: {}", app.selected_count()));
                ui.label(format!(
                    "Paczki: {}",
                    crate::utils::format_size(app.estimated_package_bytes())
                ));
                ui.label(format!(
                    "ISO ~ {}",
                    crate::utils::format_size(app.estimated_iso_bytes())
                ));
                ui.label(format!(
                    "Tryb: {}",
                    if app.profile.base.mode == crate::profiles::BuildMode::Rebuild {
                        "Rebuild"
                    } else {
                        "Snapshot"
                    }
                ));
            });
            ui.with_layout(egui::Layout::bottom_up(egui::Align::Min), |ui| {
                ui.add_space(6.0);
                ui.label(
                    RichText::new(format!("luna-iso {}", env!("CARGO_PKG_VERSION")))
                        .size(11.0)
                        .color(Color32::from_gray(130)),
                );
                ui.label(
                    RichText::new("Rust 2024 · egui · PAG")
                        .size(10.0)
                        .color(Color32::from_gray(120)),
                );
            });
        });

    egui::TopBottomPanel::bottom("luna_bottom").show(ctx, |ui| {
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            let index = app.page.index();
            let pages = Page::all();
            if ui
                .add_enabled(index > 0, egui::Button::new("◀ Wstecz"))
                .clicked()
            {
                app.page = pages[index - 1];
            }
            ui.label(format!("Krok {} / {}", index + 1, pages.len()));
            if ui
                .add_enabled(index + 1 < pages.len(), egui::Button::new("Dalej ▶"))
                .clicked()
            {
                app.page = pages[index + 1];
            }
            ui.separator();
            if app.build_running {
                ui.label(
                    RichText::new(format!(
                        "Budowa: {}% — {}",
                        app.build_progress, app.build_step
                    ))
                    .color(Color32::from_rgb(240, 180, 70)),
                );
            } else {
                ui.label(
                    RichText::new(format!("Strona: {}", app.page.title()))
                        .color(Color32::from_gray(145)),
                );
            }
        });
        ui.add_space(4.0);
    });

    egui::CentralPanel::default().show(ctx, |ui| {
        egui::ScrollArea::vertical()
            .auto_shrink([false, false])
            .show(ui, |ui| {
                match app.page {
                    Page::System => pages::system::show(app, ui),
                    Page::Packages => pages::packages::show(app, ui),
                    Page::Build => pages::build::show(app, ui),
                    Page::Profiles => pages::profiles::show(app, ui),
                    Page::Settings => pages::settings::show(app, ui),
                }
                ui.add_space(24.0);
            });
    });

    if let Some(message) = app.toast_active().map(str::to_owned) {
        egui::Area::new(egui::Id::new("luna_toast"))
            .anchor(Align2::RIGHT_TOP, [-18.0, 58.0])
            .show(ctx, |ui| {
                let visuals = ui.visuals().clone();
                egui::Frame::none()
                    .fill(visuals.window_fill)
                    .stroke(visuals.widgets.noninteractive.bg_stroke)
                    .rounding(egui::Rounding::same(8.0))
                    .inner_margin(egui::Margin::same(12.0))
                    .show(ui, |ui| {
                        ui.label(RichText::new(message).color(visuals.text_color()));
                    });
            });
    }
}
