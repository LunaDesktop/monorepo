//! Drobne widżety używane na stronach.

use egui::{Color32, Frame, Margin, RichText, Stroke, Ui};

pub fn card(ui: &mut Ui, add_contents: impl FnOnce(&mut Ui)) {
    let visuals = ui.visuals().clone();
    Frame::none()
        .fill(visuals.faint_bg_color)
        .stroke(visuals.widgets.noninteractive.bg_stroke)
        .rounding(egui::Rounding::same(10.0))
        .inner_margin(Margin::same(14.0))
        .show(ui, add_contents);
}

pub fn section_title(ui: &mut Ui, title: &str) {
    ui.add_space(6.0);
    ui.label(RichText::new(title).size(17.0).strong());
    ui.separator();
}

pub fn stat_card(ui: &mut Ui, title: &str, value: &str, subtitle: &str) {
    ui.allocate_ui_with_layout(
        egui::vec2(228.0, 96.0),
        egui::Layout::top_down(egui::Align::Min),
        |ui| {
            card(ui, |ui| {
                ui.set_min_size(egui::vec2(196.0, 64.0));
                ui.label(
                    RichText::new(title)
                        .size(12.0)
                        .color(Color32::from_gray(150)),
                );
                ui.label(RichText::new(value).size(18.0).strong());
                ui.label(
                    RichText::new(subtitle)
                        .size(11.0)
                        .color(Color32::from_gray(145)),
                );
            });
        },
    );
}

pub fn badge(ui: &mut Ui, text: &str, color: Color32) {
    Frame::none()
        .fill(color.linear_multiply(0.22))
        .stroke(Stroke::new(1.0_f32, color.linear_multiply(0.75)))
        .rounding(egui::Rounding::same(5.0))
        .inner_margin(Margin::symmetric(6.0, 2.0))
        .show(ui, |ui| {
            ui.label(RichText::new(text).size(11.0).color(color).strong());
        });
}

pub fn status_badge(ui: &mut Ui, ok: bool, ok_text: &str, fail_text: &str) {
    if ok {
        badge(ui, ok_text, Color32::from_rgb(80, 200, 130));
    } else {
        badge(ui, fail_text, Color32::from_rgb(240, 110, 110));
    }
}

pub fn key_value(ui: &mut Ui, key: &str, value: &str) {
    ui.label(RichText::new(key).color(Color32::from_gray(150)));
    ui.label(value);
    ui.end_row();
}

pub fn hint(ui: &mut Ui, text: &str) {
    ui.label(
        RichText::new(text)
            .size(12.0)
            .color(Color32::from_gray(145)),
    );
}
