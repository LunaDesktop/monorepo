//! Główna powłoka GUI (egui/eframe): 5 ekranów MVP.

pub mod pages;
pub mod theme;
pub mod widgets;

use std::rc::Rc;

use egui::{Align2, Color32, RichText};

use crate::app::{LunaIsoApp, Page};

pub fn show(app: &mut LunaIsoApp, ctx: &egui::Context) {
    theme::apply(ctx, app.settings.theme);

    let i18n = Rc::clone(&app.i18n);
    let tr = |key: &str| crate::i18n::tr(&i18n, key);
    let tr_args = |key: &str, args: &[(&str, &str)]| crate::i18n::tr_args(&i18n, key, args);

    egui::TopBottomPanel::top("luna_top").show(ctx, |ui| {
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            ui.label(RichText::new("Luna ISO").size(20.0).strong());
            ui.label(
                RichText::new(tr("Distribution Builder — MVP"))
                    .size(12.0)
                    .color(Color32::from_gray(145)),
            );
            ui.add_space(12.0);
            if app.detection_state.is_loading() {
                ui.spinner();
                ui.label(tr("Detecting system..."));
            }
            if let Some(error) = app.detection_state.error() {
                ui.colored_label(
                    Color32::from_rgb(240, 110, 110),
                    tr_args("Detection error: {error}", &[("error", error)]),
                );
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let next_theme = match app.settings.theme {
                    crate::app::ThemeMode::Dark => crate::app::ThemeMode::Light,
                    crate::app::ThemeMode::Light => crate::app::ThemeMode::System,
                    crate::app::ThemeMode::System => crate::app::ThemeMode::Dark,
                };
                let theme_label = tr(app.settings.theme.key());
                let theme_button = tr_args("Theme: {theme}", &[("theme", &theme_label)]);
                if ui.button(theme_button).clicked() {
                    app.settings.theme = next_theme;
                    let _ = app.settings.save();
                }
                if app.profile.build.dry_run {
                    widgets::badge(ui, "DRY RUN", Color32::from_rgb(240, 180, 70));
                }
                ui.label(RichText::new(&app.profile_name).monospace());
                ui.label(RichText::new(tr("Profile:")).color(Color32::from_gray(145)));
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
                let label = format!("{}  {}", page.icon(), tr(page.title_key()));
                if ui
                    .add_sized([204.0, 30.0], egui::SelectableLabel::new(selected, label))
                    .clicked()
                {
                    app.page = *page;
                }
            }
            ui.add_space(10.0);
            ui.separator();
            ui.add_space(6.0);
            widgets::card(ui, |ui| {
                ui.label(RichText::new(tr("Project")).strong());
                ui.label(tr_args(
                    "Packages: {count}",
                    &[("count", &app.selected_count().to_string())],
                ));
                ui.label(tr_args(
                    "Package size: {size}",
                    &[(
                        "size",
                        &crate::utils::format_size(app.estimated_package_bytes()),
                    )],
                ));
                ui.label(tr_args(
                    "ISO ~ {size}",
                    &[(
                        "size",
                        &crate::utils::format_size(app.estimated_iso_bytes()),
                    )],
                ));
                let mode = if app.profile.base.mode == crate::profiles::BuildMode::Rebuild {
                    "Rebuild"
                } else {
                    "Snapshot"
                };
                ui.label(tr_args("Mode: {mode}", &[("mode", mode)]));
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
                .add_enabled(index > 0, egui::Button::new(format!("◀ {}", tr("Back"))))
                .clicked()
            {
                app.page = pages[index - 1];
            }
            ui.label(tr_args(
                "Step {index} / {total}",
                &[
                    ("index", &(index + 1).to_string()),
                    ("total", &pages.len().to_string()),
                ],
            ));
            if ui
                .add_enabled(
                    index + 1 < pages.len(),
                    egui::Button::new(format!("{} ▶", tr("Next"))),
                )
                .clicked()
            {
                app.page = pages[index + 1];
            }
            ui.separator();
            if app.build_running {
                let percent = app.build_progress.to_string();
                let step = app.build_step.clone();
                ui.label(
                    RichText::new(tr_args(
                        "Build: {percent}% — {step}",
                        &[("percent", &percent), ("step", &step)],
                    ))
                    .color(Color32::from_rgb(240, 180, 70)),
                );
            } else {
                let page_title = tr(app.page.title_key());
                ui.label(
                    RichText::new(tr_args("Page: {page}", &[("page", &page_title)]))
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
