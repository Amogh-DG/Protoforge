//! ProtoForge design tokens: navy-graphite + blue palette, JetBrains Mono, flat 0px visuals.

use egui::{Color32, FontData, FontDefinitions, FontFamily, FontId, Rounding, Stroke, Style, Visuals};

pub const BG: Color32 = Color32::from_rgb(0x0C, 0x0D, 0x0B);
pub const P0: Color32 = Color32::from_rgb(0x0F, 0x10, 0x0E);
pub const PANEL: Color32 = Color32::from_rgb(0x13, 0x14, 0x11);
pub const PANEL_ALT: Color32 = Color32::from_rgb(0x19, 0x1A, 0x16);
pub const P3: Color32 = Color32::from_rgb(0x20, 0x21, 0x1C);
pub const HAIRLINE: Color32 = Color32::from_rgb(0x23, 0x24, 0x1F);
pub const LN2: Color32 = Color32::from_rgb(0x34, 0x35, 0x2D);
pub const TEXT: Color32 = Color32::from_rgb(0xD6, 0xD2, 0xC4);
pub const HI: Color32 = Color32::from_rgb(0xF4, 0xF0, 0xE4);
pub const DIM: Color32 = Color32::from_rgb(0x8F, 0x8C, 0x80);
pub const MUTE: Color32 = Color32::from_rgb(0x4A, 0x4B, 0x42);

pub const EMBER: Color32 = Color32::from_rgb(0xFF, 0x7A, 0x2F);
pub const EMBER_DIM: Color32 = Color32::from_rgb(0x2E, 0x1A, 0x0E);
pub const THUMB: Color32 = Color32::from_rgb(0xFF, 0xC4, 0x9A);
pub const BLUE: Color32 = Color32::from_rgb(0x86, 0xB7, 0xD4);
pub const GREEN: Color32 = Color32::from_rgb(0x9B, 0xCF, 0x86);
pub const YELLOW: Color32 = Color32::from_rgb(0xE8, 0xC5, 0x47);
pub const RED: Color32 = Color32::from_rgb(0xE5, 0x48, 0x4D);
pub const LILAC: Color32 = Color32::from_rgb(0xB5, 0x9C, 0xF5);

/// Global text scale: slightly larger body text for an airier feel.
pub const TS: f32 = 1.1;

#[allow(dead_code)]
/// Spacing scale (px): XS, S, M, L.
#[allow(dead_code)]
pub const SP_XS: f32 = 4.0;
#[allow(dead_code)]
pub const SP_S: f32 = 8.0;
#[allow(dead_code)]
pub const SP_M: f32 = 16.0;
#[allow(dead_code)]
pub const SP_L: f32 = 24.0;

/// Regular 1-em monospace face.
pub fn f(size: f32) -> FontId {
    FontId::new(size * TS, FontFamily::Monospace)
}

/// Bold face.
pub fn fb(size: f32) -> FontId {
    FontId::new(size * TS, FontFamily::Name("bold".into()))
}

/// Medium face (value readouts).
pub fn fm(size: f32) -> FontId {
    FontId::new(size * TS, FontFamily::Name("medium".into()))
}

fn install_fonts(ctx: &egui::Context) {
    let mut fonts = FontDefinitions::default();
    fonts.font_data.insert(
        "jb-regular".into(),
        std::sync::Arc::new(FontData::from_static(include_bytes!("../assets/fonts/JetBrainsMono-Regular.ttf"))),
    );
    fonts.font_data.insert(
        "jb-medium".into(),
        std::sync::Arc::new(FontData::from_static(include_bytes!("../assets/fonts/JetBrainsMono-Medium.ttf"))),
    );
    fonts.font_data.insert(
        "jb-bold".into(),
        std::sync::Arc::new(FontData::from_static(include_bytes!("../assets/fonts/JetBrainsMono-Bold.ttf"))),
    );
    for fam in [FontFamily::Monospace, FontFamily::Proportional] {
        fonts.families.entry(fam).or_default().insert(0, "jb-regular".into());
    }
    fonts
        .families
        .insert(FontFamily::Name("bold".into()), vec!["jb-bold".into(), "jb-regular".into()]);
    fonts
        .families
        .insert(FontFamily::Name("medium".into()), vec!["jb-medium".into(), "jb-regular".into()]);
    ctx.set_fonts(fonts);
}

/// Applies the ProtoForge look: JetBrains Mono, 0px corners, 1px hairlines, ember accents.
pub fn apply_protoforge_theme(ctx: &egui::Context) {
    install_fonts(ctx);
    let mut style = Style::default();
    let mut v = Visuals::dark();

    v.panel_fill = BG;
    v.window_fill = PANEL;
    v.extreme_bg_color = BG;
    v.faint_bg_color = PANEL_ALT;
    v.override_text_color = Some(TEXT);
    v.window_rounding = Rounding::ZERO;
    v.menu_rounding = Rounding::ZERO;
    v.window_stroke = Stroke::new(1.0_f32, HAIRLINE);
    v.window_shadow = egui::epaint::Shadow::NONE;
    v.popup_shadow = egui::epaint::Shadow::NONE;
    v.selection.bg_fill = EMBER_DIM;
    v.selection.stroke = Stroke::new(1.0_f32, EMBER);
    v.text_cursor.stroke = Stroke::new(1.5_f32, EMBER);

    let w = &mut v.widgets;
    w.noninteractive.bg_fill = PANEL;
    w.noninteractive.bg_stroke = Stroke::NONE;
    w.noninteractive.fg_stroke = Stroke::new(1.0_f32, TEXT);
    w.inactive.bg_fill = PANEL_ALT;
    w.inactive.weak_bg_fill = PANEL_ALT;
    w.inactive.bg_stroke = Stroke::NONE;
    w.inactive.fg_stroke = Stroke::new(1.0_f32, TEXT);
    w.hovered.bg_fill = P3;
    w.hovered.weak_bg_fill = P3;
    w.hovered.bg_stroke = Stroke::new(1.0_f32, EMBER);
    w.hovered.fg_stroke = Stroke::new(1.0_f32, HI);
    w.active.bg_fill = EMBER_DIM;
    w.active.weak_bg_fill = EMBER_DIM;
    w.active.bg_stroke = Stroke::new(1.0_f32, EMBER);
    w.active.fg_stroke = Stroke::new(1.0_f32, EMBER);
    for s in [&mut w.noninteractive, &mut w.inactive, &mut w.hovered, &mut w.active, &mut w.open] {
        s.rounding = Rounding::ZERO;
        s.expansion = 0.0;
    }

    style.visuals = v;
    style.spacing.item_spacing = egui::vec2(8.0, 8.0);
    style.spacing.button_padding = egui::vec2(12.0, 6.0);
    style.spacing.scroll = egui::style::ScrollStyle::thin();
    style.text_styles = [
        (egui::TextStyle::Small, f(10.0)),
        (egui::TextStyle::Body, f(12.0)),
        (egui::TextStyle::Monospace, f(12.0)),
        (egui::TextStyle::Button, f(11.0)),
        (egui::TextStyle::Heading, fb(16.0)),
    ]
    .into();
    ctx.set_style(style);
}
