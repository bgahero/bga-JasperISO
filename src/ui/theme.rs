use eframe::egui::{
    self, Color32, CornerRadius, FontFamily, FontId, Frame, Margin, RichText, Shadow, Stroke,
    TextStyle, Visuals,
};

pub const CANVAS: Color32 = Color32::from_rgb(0x18, 0x1F, 0x26);
pub const PANEL: Color32 = Color32::from_rgb(0x1D, 0x25, 0x2E);
pub const CARD: Color32 = Color32::from_rgb(0x23, 0x2D, 0x37);
pub const CARD_ELEVATED: Color32 = Color32::from_rgb(0x2A, 0x36, 0x42);
pub const BORDER: Color32 = Color32::from_rgb(0x3D, 0x4C, 0x5C);
pub const BORDER_BRIGHT: Color32 = Color32::from_rgb(0x4E, 0x5E, 0x6E);
pub const ACCENT: Color32 = Color32::from_rgb(0x5C, 0xE6, 0x67);
pub const ACCENT_PRIMARY: Color32 = Color32::from_rgb(0x46, 0xD1, 0x56);
pub const ACCENT_HOVER: Color32 = Color32::from_rgb(0x78, 0xFF, 0x82);
pub const ACCENT_TINT: Color32 = Color32::from_rgb(0x22, 0x54, 0x2D);
pub const TEXT: Color32 = Color32::from_rgb(0xF0, 0xF4, 0xF8);
pub const MUTED: Color32 = Color32::from_rgb(0x9A, 0xA8, 0xB6);
pub const META: Color32 = Color32::from_rgb(0x6C, 0x7C, 0x8C);
pub const DANGER: Color32 = Color32::from_rgb(0xF0, 0x80, 0x80);
pub const ON_ACCENT: Color32 = Color32::from_rgb(0x10, 0x1C, 0x14);

pub fn apply(ctx: &egui::Context) {
    let mut visuals = Visuals::dark();
    visuals.dark_mode = true;
    visuals.panel_fill = CANVAS;
    visuals.window_fill = CARD;
    visuals.window_stroke = Stroke::new(1.0_f32, BORDER);
    visuals.window_corner_radius = CornerRadius::same(14);
    visuals.menu_corner_radius = CornerRadius::same(10);
    visuals.extreme_bg_color = Color32::from_rgb(0x12, 0x18, 0x1E);
    visuals.faint_bg_color = CARD_ELEVATED;
    visuals.override_text_color = Some(TEXT);
    visuals.hyperlink_color = ACCENT;
    visuals.error_fg_color = DANGER;
    visuals.selection.bg_fill = Color32::from_rgba_unmultiplied(0x46, 0xD1, 0x56, 70);
    visuals.selection.stroke = Stroke::new(1.0_f32, ACCENT);
    visuals.button_frame = true;
    visuals.interact_cursor = Some(egui::CursorIcon::PointingHand);
    visuals.slider_trailing_fill = true;
    visuals.window_shadow = Shadow {
        offset: [0, 8],
        blur: 24,
        spread: 0,
        color: Color32::from_black_alpha(90),
    };
    visuals.popup_shadow = Shadow {
        offset: [0, 6],
        blur: 18,
        spread: 0,
        color: Color32::from_black_alpha(110),
    };

    visuals.widgets.noninteractive.bg_fill = CARD;
    visuals.widgets.noninteractive.weak_bg_fill = CARD;
    visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0_f32, BORDER);
    visuals.widgets.noninteractive.fg_stroke = Stroke::new(1.0_f32, TEXT);
    visuals.widgets.noninteractive.corner_radius = CornerRadius::same(10);

    visuals.widgets.inactive.bg_fill = CARD_ELEVATED;
    visuals.widgets.inactive.weak_bg_fill = CARD_ELEVATED;
    visuals.widgets.inactive.bg_stroke = Stroke::new(1.0_f32, BORDER);
    visuals.widgets.inactive.fg_stroke = Stroke::new(1.0_f32, TEXT);
    visuals.widgets.inactive.corner_radius = CornerRadius::same(10);

    visuals.widgets.hovered.bg_fill = Color32::from_rgb(0x31, 0x40, 0x4C);
    visuals.widgets.hovered.weak_bg_fill = Color32::from_rgb(0x31, 0x40, 0x4C);
    visuals.widgets.hovered.bg_stroke = Stroke::new(1.0_f32, ACCENT_HOVER);
    visuals.widgets.hovered.fg_stroke = Stroke::new(1.5_f32, ACCENT_HOVER);
    visuals.widgets.hovered.corner_radius = CornerRadius::same(10);
    visuals.widgets.hovered.expansion = 0.0;

    visuals.widgets.active.bg_fill = ACCENT_PRIMARY;
    visuals.widgets.active.weak_bg_fill = ACCENT_PRIMARY;
    visuals.widgets.active.bg_stroke = Stroke::new(1.0_f32, ACCENT);
    visuals.widgets.active.fg_stroke = Stroke::new(1.5_f32, ON_ACCENT);
    visuals.widgets.active.corner_radius = CornerRadius::same(10);

    visuals.widgets.open.bg_fill = CARD_ELEVATED;
    visuals.widgets.open.weak_bg_fill = CARD_ELEVATED;
    visuals.widgets.open.bg_stroke = Stroke::new(1.0_f32, ACCENT);
    visuals.widgets.open.fg_stroke = Stroke::new(1.0_f32, TEXT);
    visuals.widgets.open.corner_radius = CornerRadius::same(10);

    ctx.set_visuals(visuals);

    let mut style = (*ctx.style()).clone();
    style.spacing.item_spacing = egui::vec2(12.0, 10.0);
    style.spacing.button_padding = egui::vec2(14.0, 8.0);
    style.spacing.window_margin = Margin::same(14);
    style.spacing.indent = 18.0;
    style.spacing.interact_size = egui::vec2(44.0, 32.0);
    style.text_styles.insert(
        TextStyle::Heading,
        FontId::new(24.0, FontFamily::Proportional),
    );
    style.text_styles.insert(TextStyle::Body, FontId::new(15.0, FontFamily::Proportional));
    style
        .text_styles
        .insert(TextStyle::Button, FontId::new(14.5, FontFamily::Proportional));
    style
        .text_styles
        .insert(TextStyle::Small, FontId::new(12.0, FontFamily::Proportional));
    ctx.set_style(style);
}

pub fn card() -> Frame {
    Frame::new()
        .fill(CARD)
        .stroke(Stroke::new(1.0_f32, BORDER))
        .corner_radius(14.0)
        .inner_margin(Margin::same(16))
        .shadow(Shadow {
            offset: [0, 4],
            blur: 16,
            spread: 0,
            color: Color32::from_black_alpha(50),
        })
}

pub fn elevated_card() -> Frame {
    Frame::new()
        .fill(CARD_ELEVATED)
        .stroke(Stroke::new(1.0_f32, BORDER))
        .corner_radius(12.0)
        .inner_margin(Margin::same(14))
}

pub fn topbar_frame() -> Frame {
    Frame::new()
        .fill(PANEL)
        .stroke(Stroke::new(1.0_f32, BORDER))
        .inner_margin(Margin::symmetric(16, 12))
}

pub fn nav_frame() -> Frame {
    Frame::new()
        .fill(CANVAS)
        .stroke(Stroke::new(1.0_f32, BORDER))
        .inner_margin(Margin::symmetric(16, 10))
}

pub fn canvas_frame() -> Frame {
    Frame::new()
        .fill(CANVAS)
        .inner_margin(Margin::symmetric(16, 14))
}

pub fn badge(ui: &mut egui::Ui, label: &str, fill: Color32, text: Color32) {
    Frame::new()
        .fill(fill)
        .stroke(Stroke::new(1.0_f32, BORDER_BRIGHT))
        .corner_radius(999.0)
        .inner_margin(Margin::symmetric(8, 3))
        .show(ui, |ui| {
            ui.label(RichText::new(label).color(text).small().strong());
        });
}

pub fn accent_badge(ui: &mut egui::Ui, label: &str) {
    badge(ui, label, ACCENT_TINT, ACCENT_HOVER);
}

pub fn primary_button(ui: &mut egui::Ui, label: &str) -> egui::Response {
    ui.add(
        egui::Button::new(RichText::new(label).color(ON_ACCENT).strong())
            .fill(ACCENT_PRIMARY)
            .stroke(Stroke::new(1.0_f32, ACCENT))
            .corner_radius(10.0)
            .min_size(egui::vec2(108.0, 36.0)),
    )
}

pub fn secondary_button(ui: &mut egui::Ui, label: &str) -> egui::Response {
    ui.add(
        egui::Button::new(RichText::new(label).color(TEXT))
            .fill(CARD_ELEVATED)
            .stroke(Stroke::new(1.0_f32, BORDER))
            .corner_radius(10.0)
            .min_size(egui::vec2(96.0, 34.0)),
    )
}

pub fn progress_bar(ui: &mut egui::Ui, fraction: f32) {
    ui.add(
        egui::ProgressBar::new(fraction.clamp(0.0, 1.0))
            .desired_height(8.0)
            .fill(ACCENT_PRIMARY)
            .corner_radius(999.0),
    );
}
