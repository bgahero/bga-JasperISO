use eframe::egui::{self, Color32, RichText, Stroke};

use super::theme::{
    self, ACCENT, ACCENT_HOVER, ACCENT_TINT, BORDER, CARD_ELEVATED, DANGER, META, MUTED, TEXT,
};

pub fn full_card(ui: &mut egui::Ui, add_contents: impl FnOnce(&mut egui::Ui)) {
    let width = ui.available_width();
    theme::card().show(ui, |ui| {
        ui.set_min_width((width - 34.0).max(120.0));
        add_contents(ui);
    });
}

pub fn page_header(ui: &mut egui::Ui, title: &str, subtitle: &str) {
    ui.label(RichText::new(title).size(26.0).color(TEXT).strong());
    ui.add_space(2.0);
    ui.label(RichText::new(subtitle).color(MUTED));
    ui.add_space(12.0);
}

pub fn pill_tab(ui: &mut egui::Ui, selected: bool, label: &str) -> bool {
    let fill = if selected { ACCENT_TINT } else { CARD_ELEVATED };
    let text = if selected { ACCENT_HOVER } else { TEXT };
    let stroke = if selected { ACCENT } else { BORDER };
    ui.add(
        egui::Button::new(RichText::new(label).color(text).strong())
            .fill(fill)
            .stroke(Stroke::new(1.0_f32, stroke))
            .corner_radius(999.0)
            .min_size(egui::vec2(156.0, 34.0)),
    )
    .clicked()
}

pub fn metric_card(ui: &mut egui::Ui, title: &str, value: &str, subtitle: &str) {
    theme::card().show(ui, |ui| {
        ui.set_min_width(ui.available_width());
        ui.label(RichText::new(title).color(MUTED).small().strong());
        ui.add_space(4.0);
        ui.label(RichText::new(value).size(22.0).color(TEXT).strong());
        ui.label(RichText::new(subtitle).color(META).small());
    });
}

pub fn status_banner(ui: &mut egui::Ui, status: &str, error: bool) {
    let (fill, stroke, color) = if error {
        (
            Color32::from_rgba_unmultiplied(0xF0, 0x80, 0x80, 28),
            DANGER,
            Color32::from_rgb(0xFE, 0xCA, 0xCA),
        )
    } else {
        (
            Color32::from_rgba_unmultiplied(0x5C, 0xE6, 0x67, 22),
            BORDER,
            TEXT,
        )
    };
    let width = ui.available_width();
    egui::Frame::new()
        .fill(fill)
        .stroke(Stroke::new(1.0_f32, stroke))
        .corner_radius(10.0)
        .inner_margin(egui::Margin::symmetric(12, 8))
        .show(ui, |ui| {
            ui.set_min_width((width - 26.0).max(120.0));
            ui.label(RichText::new(status).color(color));
        });
}

pub fn nav_pill_row(ui: &mut egui::Ui, selected: usize, labels: &[&str]) -> Option<usize> {
    let mut clicked = None;
    ui.horizontal(|ui| {
        for (index, label) in labels.iter().enumerate() {
            if pill_tab(ui, selected == index, label) {
                clicked = Some(index);
            }
        }
    });
    clicked
}
