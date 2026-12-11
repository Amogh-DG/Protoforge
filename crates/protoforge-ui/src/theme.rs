use egui::{Color32, FontFamily, Rounding, Stroke, Style, Visuals};

pub const BG: Color32 = Color32::from_rgb(0x0C, 0x0D, 0x0B);
pub const PANEL: Color32 = Color32::from_rgb(0x13, 0x14, 0x11);
pub const PANEL_ALT: Color32 = Color32::from_rgb(0x18, 0x19, 0x15);
pub const HAIRLINE: Color32 = Color32::from_rgb(0x23, 0x24, 0x1F);
pub const TEXT: Color32 = Color32::from_rgb(0xD6, 0xD2, 0xC4);
pub const DIM: Color32 = Color32::from_rgb(0x8F, 0x8C, 0x80);

pub const EMBER: Color32 = Color32::from_rgb(0xFF, 0x7A, 0x2F);
pub const EMBER_DIM: Color32 = Color32::from_rgb(0x2E, 0x1A, 0x0E);
pub const BLUE: Color32 = Color32::from_rgb(0x86, 0xB7, 0xD4);
pub const GREEN: Color32 = Color32::from_rgb(0x9B, 0xCF, 0x86);
pub const YELLOW: Color32 = Color32::from_rgb(0xE8, 0xC5, 0x47);
pub const RED: Color32 = Color32::from_rgb(0xE5, 0x48, 0x4D);
pub const LILAC: Color32 = Color32::from_rgb(0xB4, 0x8E, 0xAD);

/// Applies the ProtoForge dark engineering aesthetic (0px corners, 1px hairlines, monospace).
pub fn apply_protoforge_theme(ctx: &egui::Context) {
    let mut style = Style::default();
    let mut visuals = Visuals::dark();

    visuals.panel_fill = BG;
    visuals.window_fill = PANEL;
    visuals.extreme_bg_color = BG;
    visuals.faint_bg_color = PANEL_ALT;
    visuals.widgets.noninteractive.bg_fill = PANEL;
    visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0_f32, HAIRLINE);
    visuals.widgets.noninteractive.fg_stroke = Stroke::new(1.0_f32, TEXT);
    visuals.widgets.noninteractive.rounding = Rounding::ZERO;

    visuals.widgets.inactive.bg_fill = PANEL_ALT;
    visuals.widgets.inactive.bg_stroke = Stroke::new(1.0_f32, HAIRLINE);
    visuals.widgets.inactive.fg_stroke = Stroke::new(1.0_f32, TEXT);
    visuals.widgets.inactive.rounding = Rounding::ZERO;

    visuals.widgets.hovered.bg_fill = Color32::from_rgb(0x22, 0x23, 0x1E);
    visuals.widgets.hovered.bg_stroke = Stroke::new(1.0_f32, EMBER);
    visuals.widgets.hovered.fg_stroke = Stroke::new(1.0_f32, TEXT);
    visuals.widgets.hovered.rounding = Rounding::ZERO;

    visuals.widgets.active.bg_fill = EMBER_DIM;
    visuals.widgets.active.bg_stroke = Stroke::new(1.0_f32, EMBER);
    visuals.widgets.active.fg_stroke = Stroke::new(1.0_f32, EMBER);
    visuals.widgets.active.rounding = Rounding::ZERO;

    visuals.selection.bg_fill = EMBER_DIM;
    visuals.selection.stroke = Stroke::new(1.0_f32, EMBER);
    visuals.widgets.active.fg_stroke = Stroke::new(1.0_f32, EMBER);
    visuals.window_rounding = Rounding::ZERO;
    visuals.window_stroke = Stroke::new(1.0_f32, HAIRLINE);

    style.visuals = visuals;
    style.spacing.item_spacing = egui::vec2(6.0, 5.0);
    style.spacing.button_padding = egui::vec2(8.0, 4.0);
    for font_id in style.text_styles.values_mut() {
        font_id.family = FontFamily::Monospace;
    }

    ctx.set_style(style);
}

/// Draws a 1px hairline framed panel with optional ember corner ticks.
pub fn draw_panel_frame(
    ui: &mut egui::Ui,
    focused: bool,
    add_contents: impl FnOnce(&mut egui::Ui),
) {
    let frame = egui::Frame::none()
        .fill(PANEL)
        .stroke(Stroke::new(1.0_f32, if focused { EMBER } else { HAIRLINE }))
        .inner_margin(egui::Margin::same(10.0));
    let resp = frame.show(ui, add_contents);
    if focused {
        let r = resp.response.rect;
        let p = ui.painter();
        let tick = 6.0;
        let s = Stroke::new(1.5_f32, EMBER);
        // Top-left & bottom-right ember corner ticks
        p.line_segment([r.left_top(), r.left_top() + egui::vec2(tick, 0.0)], s);
        p.line_segment([r.left_top(), r.left_top() + egui::vec2(0.0, tick)], s);
        p.line_segment(
            [r.right_bottom(), r.right_bottom() - egui::vec2(tick, 0.0)],
            s,
        );
        p.line_segment(
            [r.right_bottom(), r.right_bottom() - egui::vec2(0.0, tick)],
            s,
        );
    }
}
