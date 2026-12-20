use std::collections::BTreeSet;
use std::rc::Rc;

use egui::{Color32, RichText};

use crate::app::{LunaIsoApp, PackageShowFilter, PackageSort};
use crate::packages::PackageCategory;
use crate::ui::widgets;

#[derive(Clone)]
struct PackageRow {
    name: String,
    version: String,
    category: PackageCategory,
    size: u64,
    deps: Vec<String>,
    installed: bool,
    available: bool,
    critical: bool,
    selected: bool,
    orphan: bool,
}

pub fn show(app: &mut LunaIsoApp, ui: &mut egui::Ui) {
    let i18n = Rc::clone(&app.i18n);
    let tr = |key: &str| crate::i18n::tr(&i18n, key);
    let tr_args = |key: &str, args: &[(&str, &str)]| crate::i18n::tr_args(&i18n, key, args);

    ui.heading(tr("Packages"));
    ui.label(tr(
        "Choose packages to include in the image. Critical packages are locked; unchecking a dependency shows a warning.",
    ));
    ui.add_space(6.0);

    if app.catalog.is_none() {
        ui.horizontal(|ui| {
            ui.spinner();
            ui.label(tr("Loading package catalog..."));
        });
        return;
    }

    // Pasek filtrów.
    ui.horizontal_wrapped(|ui| {
        ui.add(
            egui::TextEdit::singleline(&mut app.package_filter.search)
                .hint_text(tr("Search package or description..."))
                .desired_width(240.0),
        );
        let all_categories = tr("All categories");
        let selected_category = app
            .package_filter
            .category
            .map(|c| tr(category_key(c)))
            .unwrap_or_else(|| all_categories.clone());
        egui::ComboBox::from_id_salt("pkg_category")
            .selected_text(selected_category)
            .show_ui(ui, |ui| {
                ui.selectable_value(
                    &mut app.package_filter.category,
                    None,
                    all_categories.clone(),
                );
                for category in PackageCategory::all() {
                    let label = tr(category_key(*category));
                    ui.selectable_value(&mut app.package_filter.category, Some(*category), label);
                }
            });
        let show_label = tr(app.package_filter.show.key());
        egui::ComboBox::from_id_salt("pkg_show")
            .selected_text(show_label)
            .show_ui(ui, |ui| {
                for option in PackageShowFilter::all() {
                    let label = tr(option.key());
                    ui.selectable_value(&mut app.package_filter.show, *option, label);
                }
            });
        let sort_label = tr(app.package_filter.sort.key());
        egui::ComboBox::from_id_salt("pkg_sort")
            .selected_text(sort_label)
            .show_ui(ui, |ui| {
                for option in PackageSort::all() {
                    let label = tr(option.key());
                    ui.selectable_value(&mut app.package_filter.sort, *option, label);
                }
            });
        ui.checkbox(
            &mut app.profile.packages.auto_resolve,
            tr("Resolve dependencies automatically"),
        );
        if ui.button(tr("Restore default selection")).clicked() {
            let ctx = ui.ctx().clone();
            app.reset_default_selection(Some(&ctx));
        }
    });

    let orphan_set: BTreeSet<String> = app
        .catalog
        .as_ref()
        .map(|c| c.orphan_packages.iter().cloned().collect())
        .unwrap_or_default();

    let rows: Vec<PackageRow> = {
        let catalog = app.catalog.as_ref().expect("sprawdzone wyżej");
        let selected = &app.selected_packages;
        let filter = &app.package_filter;
        let needle = filter.search.trim().to_ascii_lowercase();
        let mut rows: Vec<PackageRow> = catalog
            .analyzed
            .iter()
            .filter(|a| {
                let r = &a.record;
                if let Some(category) = filter.category {
                    if a.category != category {
                        return false;
                    }
                }
                match filter.show {
                    PackageShowFilter::All => {}
                    PackageShowFilter::Installed => {
                        if !r.installed {
                            return false;
                        }
                    }
                    PackageShowFilter::Selected => {
                        if !selected.contains(&r.name) {
                            return false;
                        }
                    }
                    PackageShowFilter::NotInstalled => {
                        if r.installed {
                            return false;
                        }
                    }
                    PackageShowFilter::Orphans => {
                        if !orphan_set.contains(&r.name) {
                            return false;
                        }
                    }
                }
                if !needle.is_empty()
                    && !r.name.to_ascii_lowercase().contains(&needle)
                    && !r.description.to_ascii_lowercase().contains(&needle)
                {
                    return false;
                }
                true
            })
            .map(|a| PackageRow {
                name: a.record.name.clone(),
                version: a.record.version_full(),
                category: a.category,
                size: a.record.size_bytes,
                deps: a.record.dependencies.clone(),
                installed: a.record.installed,
                available: a.record.available,
                critical: a.critical,
                selected: selected.contains(&a.record.name),
                orphan: orphan_set.contains(&a.record.name),
            })
            .collect();
        match filter.sort {
            PackageSort::Name => rows.sort_by(|a, b| a.name.cmp(&b.name)),
            PackageSort::SizeDesc => {
                rows.sort_by(|a, b| b.size.cmp(&a.size).then(a.name.cmp(&b.name)))
            }
            PackageSort::SizeAsc => {
                rows.sort_by(|a, b| a.size.cmp(&b.size).then(a.name.cmp(&b.name)))
            }
            PackageSort::Category => {
                rows.sort_by(|a, b| a.category.cmp(&b.category).then(a.name.cmp(&b.name)))
            }
            PackageSort::Version => rows.sort_by(|a, b| a.version.cmp(&b.version)),
        }
        rows
    };

    ui.add_space(4.0);
    ui.label(tr_args(
        "Showing {shown} packages · {selected} selected · critical packages are locked",
        &[
            ("shown", &rows.len().to_string()),
            ("selected", &app.selected_packages.len().to_string()),
        ],
    ));

    // Ostrzeżenie o odznaczeniu pakietu wymaganego przez inne.
    if let Some(impact) = app.package_filter.pending_removal.clone() {
        ui.add_space(4.0);
        egui::Frame::none()
            .fill(Color32::from_rgba_unmultiplied(240, 170, 60, 30))
            .stroke(egui::Stroke::new(1.0_f32, Color32::from_rgb(230, 160, 50)))
            .rounding(egui::Rounding::same(8.0))
            .inner_margin(egui::Margin::same(10.0))
            .show(ui, |ui| {
                ui.label(
                    RichText::new(tr_args(
                        "Warning: unchecking {package} may damage the system!",
                        &[("package", &impact.package)],
                    ))
                    .strong(),
                );
                let message = if impact.dependents.is_empty() {
                    tr_args(
                        "Unchecking {package} does not break dependencies of selected packages.",
                        &[("package", &impact.package)],
                    )
                } else {
                    let dependents = impact.dependents.join(", ");
                    let services = if impact.affected_services.is_empty() {
                        tr("no data")
                    } else {
                        impact.affected_services.join(", ")
                    };
                    tr_args(
                        "Unchecking {package} will break/remove dependencies: {dependents} (services: {services}).",
                        &[
                            ("package", &impact.package),
                            ("dependents", &dependents),
                            ("services", &services),
                        ],
                    )
                };
                ui.label(message);
                if !impact.dependents.is_empty() {
                    ui.label(tr_args(
                        "Dependent selected packages: {list}",
                        &[("list", &impact.dependents.join(", "))],
                    ));
                }
                if !impact.affected_services.is_empty() {
                    ui.label(tr_args(
                        "Services/features that will stop working: {list}",
                        &[("list", &impact.affected_services.join(", "))],
                    ));
                }
                ui.horizontal(|ui| {
                    if ui.button(tr("Uncheck anyway")).clicked() {
                        app.confirm_removal();
                    }
                    if ui.button(tr("Cancel")).clicked() {
                        app.cancel_removal();
                    }
                });
            });
    }

    let mut pending: Vec<(String, bool)> = Vec::new();
    let mut detail_click: Option<String> = None;

    egui::ScrollArea::both()
        .max_height(480.0)
        .auto_shrink([false, false])
        .show(ui, |ui| {
            egui::Grid::new("pkg_table")
                .striped(true)
                .num_columns(8)
                .spacing([10.0, 4.0])
                .show(ui, |ui| {
                    for header in [
                        "Select",
                        "Package name",
                        "Version",
                        "Category",
                        "Size",
                        "Dependencies",
                        "Status",
                        "Importance",
                    ] {
                        ui.label(RichText::new(tr(header)).strong());
                    }
                    ui.end_row();
                    for row in &rows {
                        let mut checked = row.selected;
                        let checkbox =
                            ui.add_enabled(!row.critical, egui::Checkbox::new(&mut checked, ""));
                        if checkbox.changed() {
                            pending.push((row.name.clone(), checked));
                        } else if row.selected != checked {
                            pending.push((row.name.clone(), checked));
                        }
                        if ui
                            .add(
                                egui::Label::new(RichText::new(&row.name).monospace().strong())
                                    .sense(egui::Sense::click()),
                            )
                            .clicked()
                        {
                            detail_click = Some(row.name.clone());
                        }
                        ui.label(&row.version);
                        ui.label(tr(category_key(row.category)));
                        ui.label(crate::utils::format_size(row.size));
                        ui.label(if row.deps.is_empty() {
                            "—".into()
                        } else {
                            row.deps.join(", ")
                        });
                        ui.horizontal(|ui| {
                            if row.installed {
                                widgets::badge(
                                    ui,
                                    &tr("installed"),
                                    Color32::from_rgb(100, 170, 240),
                                );
                            }
                            if row.available {
                                widgets::badge(ui, "repo", Color32::from_rgb(140, 200, 130));
                            }
                            if row.orphan {
                                widgets::badge(ui, &tr("orphan"), Color32::from_rgb(230, 170, 80));
                            }
                            if !row.installed && !row.available {
                                widgets::badge(
                                    ui,
                                    &tr("unavailable"),
                                    Color32::from_rgb(180, 180, 180),
                                );
                            }
                        });
                        if row.critical {
                            widgets::badge(ui, &tr("CRITICAL"), Color32::from_rgb(240, 100, 100));
                        } else {
                            ui.label("—");
                        }
                        ui.end_row();
                    }
                });
        });

    for (name, checked) in pending {
        let ctx = ui.ctx().clone();
        app.request_toggle_package(&name, checked, Some(&ctx));
    }
    if let Some(name) = detail_click {
        app.package_filter.selected_detail = Some(name);
    }

    // Szczegóły pakietu.
    if let Some(name) = app.package_filter.selected_detail.clone() {
        if let Some(catalog) = &app.catalog {
            if let Some(analyzed) = catalog.find(&name) {
                ui.add_space(10.0);
                widgets::section_title(
                    ui,
                    &tr_args("Details: {name}", &[("name", &analyzed.record.name)]),
                );
                widgets::card(ui, |ui| {
                    egui::Grid::new("pkg_detail_grid")
                        .num_columns(2)
                        .spacing([18.0, 4.0])
                        .show(ui, |ui| {
                            widgets::key_value(ui, &tr("Version"), &analyzed.record.version_full());
                            widgets::key_value(
                                ui,
                                &tr("Category"),
                                &tr(category_key(analyzed.category)),
                            );
                            widgets::key_value(
                                ui,
                                &tr("Size"),
                                &crate::utils::format_size(analyzed.record.size_bytes),
                            );
                            widgets::key_value(
                                ui,
                                &tr("Repository"),
                                analyzed.record.repository.as_deref().unwrap_or("—"),
                            );
                            widgets::key_value(
                                ui,
                                &tr("Package file"),
                                analyzed.record.filename.as_deref().unwrap_or("—"),
                            );
                            widgets::key_value(
                                ui,
                                "SHA-256",
                                analyzed.record.sha256.as_deref().unwrap_or("—"),
                            );
                            let installed_value =
                                analyzed.record.installed_at.clone().unwrap_or_else(|| {
                                    tr(if analyzed.record.installed {
                                        "yes"
                                    } else {
                                        "no"
                                    })
                                });
                            widgets::key_value(ui, &tr("Installed status"), &installed_value);
                            widgets::key_value(
                                ui,
                                &tr("Dependencies"),
                                &if analyzed.record.dependencies.is_empty() {
                                    tr("none")
                                } else {
                                    analyzed.record.dependencies.join(", ")
                                },
                            );
                            widgets::key_value(
                                ui,
                                &tr("Required by"),
                                &if analyzed.required_by.is_empty() {
                                    tr("none")
                                } else {
                                    analyzed.required_by.join(", ")
                                },
                            );
                            let why = analyzed
                                .critical_reason
                                .as_deref()
                                .map(|reason| crate::i18n::tr_critical_reason(&i18n, reason))
                                .unwrap_or_else(|| "—".to_owned());
                            widgets::key_value(ui, &tr("Why it matters"), &why);
                        });
                    if !analyzed.record.description.is_empty() {
                        ui.add_space(4.0);
                        ui.label(&analyzed.record.description);
                    }
                });
            }
        }
    }
}

fn category_key(category: PackageCategory) -> &'static str {
    match category {
        PackageCategory::SystemCritical => "System critical",
        PackageCategory::SystemImportant => "System important",
        PackageCategory::DesktopEnvironment => "Desktop environment",
        PackageCategory::Network => "Network",
        PackageCategory::Audio => "Audio",
        PackageCategory::Graphics => "Graphics",
        PackageCategory::Development => "Development",
        PackageCategory::Multimedia => "Multimedia",
        PackageCategory::UserApplication => "User application",
        PackageCategory::Optional => "Optional",
        PackageCategory::Unknown => "Unknown",
    }
}
