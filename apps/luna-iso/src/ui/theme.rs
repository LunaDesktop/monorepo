//! Motywy i styl interfejsu (flat design, ciemny/jasny).

use egui::{Color32, Rounding, Stroke, Visuals};

use crate::app::ThemeMode;

pub fn effective_dark(mode: ThemeMode) -> bool {
    match mode {
        ThemeMode::Dark => true,
        ThemeMode::Light => false,
        ThemeMode::System => {
            // Lekkie wykrywanie preferencji środowiska (bez wywołań powłoki).
            if let Ok(theme) = std::env::var("GTK_THEME") {
                if theme.to_ascii_lowercase().contains("dark") {
                    return true;
                }
            }
            if let Ok(scheme) = std::env::var("COLORSCHEME") {
                if scheme.to_ascii_lowercase().contains("prefer-dark") {
                    return true;
                }
            }
            if std::env::var_os("LUNA_ISO_LIGHT").is_some() {
                return false;
            }
            true
        }
    }
}

pub fn apply(ctx: &egui::Context, mode: ThemeMode) {
    let dark = effective_dark(mode);
    let mut visuals = if dark {
        Visuals::dark()
    } else {
        Visuals::light()
    };

    let accent = Color32::from_rgb(74, 158, 255);
    if dark {
        visuals.panel_fill = Color32::from_rgb(18, 21, 27);
        visuals.window_fill = Color32::from_rgb(24, 28, 36);
        visuals.extreme_bg_color = Color32::from_rgb(12, 14, 19);
        visuals.faint_bg_color = Color32::from_rgb(27, 32, 41);
        visuals.code_bg_color = Color32::from_rgb(14, 17, 23);
        visuals.widgets.noninteractive.bg_fill = Color32::from_rgb(24, 28, 36);
        visuals.widgets.inactive.bg_fill = Color32::from_rgb(34, 40, 52);
        visuals.widgets.inactive.weak_bg_fill = Color32::from_rgb(31, 37, 48);
        visuals.widgets.hovered.bg_fill = Color32::from_rgb(45, 54, 70);
        visuals.widgets.active.bg_fill = Color32::from_rgb(55, 66, 86);
        visuals.override_text_color = Some(Color32::from_rgb(225, 231, 240));
    } else {
        visuals.panel_fill = Color32::from_rgb(244, 246, 250);
        visuals.window_fill = Color32::from_rgb(255, 255, 255);
        visuals.extreme_bg_color = Color32::from_rgb(255, 255, 255);
        visuals.faint_bg_color = Color32::from_rgb(236, 240, 246);
        visuals.widgets.noninteractive.bg_fill = Color32::from_rgb(255, 255, 255);
        visuals.widgets.inactive.bg_fill = Color32::from_rgb(233, 238, 245);
        visuals.widgets.hovered.bg_fill = Color32::from_rgb(220, 229, 242);
        visuals.widgets.active.bg_fill = Color32::from_rgb(208, 221, 240);
    }
    visuals.selection.bg_fill = accent.linear_multiply(0.55);
    visuals.selection.stroke = Stroke::new(1.0_f32, accent);
    visuals.hyperlink_color = accent;

    for widget in [
        &mut visuals.widgets.noninteractive,
        &mut visuals.widgets.inactive,
        &mut visuals.widgets.hovered,
        &mut visuals.widgets.active,
        &mut visuals.widgets.open,
    ] {
        widget.rounding = Rounding::same(6.0);
    }
    visuals.window_rounding = Rounding::same(10.0);
    visuals.menu_rounding = Rounding::same(8.0);

    ctx.set_visuals(visuals);

    let mut style = (*ctx.style()).clone();
    style.spacing.item_spacing = egui::vec2(8.0, 6.0);
    style.spacing.button_padding = egui::vec2(10.0, 6.0);
    style.spacing.indent = 16.0;
    style.spacing.scroll = egui::style::ScrollStyle::solid();
    ctx.set_style(style);
}
