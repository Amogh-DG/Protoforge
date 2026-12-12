//! ProtoForge "Bench" design system, native egui.
//!
//! Direction: a logic-analyser / audio-rack hybrid. Cold ink-graphite surfaces, one warm signal
//! accent for *interaction* (amber), a separate palette for *data* (cyan/green/gold/red/violet),
//! a DIN-style sans (Bahnschrift) for labels and JetBrains Mono for every number.
//! Surfaces are separated by tone and 1px light edges, not by outlines on every box.

use egui::*;
use std::sync::Arc;

// ── Surfaces (cold ink) ────────────────────────────────────────────────────────────────────────
pub const BG: Color32 = Color32::from_rgb(0x07, 0x09, 0x0D);
pub const SURF: Color32 = Color32::from_rgb(0x0D, 0x11, 0x17);
pub const HEAD: Color32 = Color32::from_rgb(0x11, 0x16, 0x1E);
pub const RAISE: Color32 = Color32::from_rgb(0x15, 0x1B, 0x25);
pub const HOVER: Color32 = Color32::from_rgb(0x1C, 0x24, 0x31);
pub const LINE: Color32 = Color32::from_rgb(0x1B, 0x22, 0x2D);
pub const LINE2: Color32 = Color32::from_rgb(0x2B, 0x35, 0x45);

// ── Text ───────────────────────────────────────────────────────────────────────────────────────
pub const TEXT: Color32 = Color32::from_rgb(0xDC, 0xE1, 0xEA);
pub const HI: Color32 = Color32::from_rgb(0xF6, 0xF8, 0xFB);
pub const DIM: Color32 = Color32::from_rgb(0x8C, 0x97, 0xAA);
pub const MUTE: Color32 = Color32::from_rgb(0x5E, 0x6A, 0x7E);

// ── Interaction accent (signal amber) ──────────────────────────────────────────────────────────
pub const AMBER: Color32 = Color32::from_rgb(0xFF, 0x8A, 0x3D);

// ── Data colours: each is also distinguished by shape/label, never colour alone ────────────────
pub const DATA: Color32 = Color32::from_rgb(0x4F, 0xC3, 0xF0);
pub const ACK: Color32 = Color32::from_rgb(0x5B, 0xE3, 0x8F);
pub const RETX: Color32 = Color32::from_rgb(0xF2, 0xC7, 0x4B);
pub const LOST: Color32 = Color32::from_rgb(0xFF, 0x5D, 0x6C);
pub const CRC: Color32 = Color32::from_rgb(0xC3, 0x8B, 0xFF);

// 4 / 8 / 12 / 16 / 24 spacing scale
pub const S2: f32 = 8.0;
pub const S3: f32 = 12.0;
pub const S4: f32 = 16.0;
pub const S6: f32 = 24.0;

pub fn a(c: Color32, alpha: u8) -> Color32 {
    Color32::from_rgba_unmultiplied(c.r(), c.g(), c.b(), alpha)
}
pub fn sans(s: f32) -> FontId {
    FontId::proportional(s)
}
pub fn mono(s: f32) -> FontId {
    FontId::monospace(s)
}
pub fn rr(r: f32) -> Rounding {
    Rounding::same(r)
}

pub fn install(ctx: &Context) {
    let mut fd = FontDefinitions::default();
    fd.font_data.insert(
        "jb".into(),
        Arc::new(FontData::from_static(include_bytes!("../assets/fonts/JetBrainsMono-Regular.ttf"))),
    );
    fd.font_data.insert(
        "jbm".into(),
        Arc::new(FontData::from_static(include_bytes!("../assets/fonts/JetBrainsMono-Medium.ttf"))),
    );
    fd.families.get_mut(&FontFamily::Monospace).unwrap().insert(0, "jbm".into());
    let ui_font = ["C:/Windows/Fonts/bahnschrift.ttf", "C:/Windows/Fonts/segoeui.ttf"]
        .iter()
        .find_map(|p| std::fs::read(p).ok());
    match ui_font {
        Some(b) => {
            fd.font_data.insert("ui".into(), Arc::new(FontData::from_owned(b)));
            fd.families.get_mut(&FontFamily::Proportional).unwrap().insert(0, "ui".into());
        }
        None => fd.families.get_mut(&FontFamily::Proportional).unwrap().insert(0, "jb".into()),
    }
    ctx.set_fonts(fd);
    let mut v = Visuals::dark();
    v.panel_fill = BG;
    v.window_fill = SURF;
    v.override_text_color = Some(TEXT);
    ctx.set_visuals(v);
}

// ── Text helpers ───────────────────────────────────────────────────────────────────────────────
pub fn cap_w(p: &Painter, s: &str, size: f32, sp: f32) -> f32 {
    let f = sans(size);
    let n = s.chars().count();
    s.chars().map(|c| p.fonts(|x| x.glyph_width(&f, c))).sum::<f32>() + sp * n.saturating_sub(1) as f32
}

/// Letter-spaced small caps label (egui has no tracking, so draw per glyph).
pub fn caps(p: &Painter, pos: Pos2, al: Align2, s: &str, size: f32, c: Color32, sp: f32) -> f32 {
    let f = sans(size);
    let ws: Vec<f32> = s.chars().map(|ch| p.fonts(|x| x.glyph_width(&f, ch))).collect();
    let w: f32 = ws.iter().sum::<f32>() + sp * s.chars().count().saturating_sub(1) as f32;
    let mut x = match al.x() {
        Align::Min => pos.x,
        Align::Center => pos.x - w / 2.0,
        Align::Max => pos.x - w,
    };
    let anchor = match al.y() {
        Align::Min => Align2::LEFT_TOP,
        Align::Center => Align2::LEFT_CENTER,
        Align::Max => Align2::LEFT_BOTTOM,
    };
    for (ch, cw) in s.chars().zip(ws) {
        p.text(pos2(x, pos.y), anchor, ch.to_string(), f.clone(), c);
        x += cw + sp;
    }
    w
}

pub fn txt(p: &Painter, pos: Pos2, al: Align2, s: impl ToString, size: f32, c: Color32) -> Rect {
    p.text(pos, al, s.to_string(), sans(size), c)
}
pub fn num(p: &Painter, pos: Pos2, al: Align2, s: impl ToString, size: f32, c: Color32) -> Rect {
    p.text(pos, al, s.to_string(), mono(size), c)
}

// ── Surfaces ───────────────────────────────────────────────────────────────────────────────────
/// Flat tonal panel with a 1px top light-edge. No outline.
pub fn panel(p: &Painter, r: Rect) {
    p.rect_filled(r, rr(5.0), SURF);
    p.line_segment([r.left_top() + vec2(6.0, 0.5), r.right_top() + vec2(-6.0, 0.5)], Stroke::new(1.0_f32, Color32::from_white_alpha(9)));
}

/// Rack module: header band + body. `led` shows a status lamp at the right of the header.
pub fn module(p: &Painter, r: Rect, title: &str, led: Option<Color32>) -> Rect {
    panel(p, r);
    let h = Rect::from_min_size(r.min, vec2(r.width(), 30.0));
    p.rect_filled(h, Rounding { nw: 5.0, ne: 5.0, sw: 0.0, se: 0.0 }, HEAD);
    caps(p, h.left_center() + vec2(S3, 0.0), Align2::LEFT_CENTER, title, 10.0, DIM, 1.6);
    if let Some(c) = led {
        let cc = h.right_center() - vec2(S3 + 3.0, 0.0);
        p.circle_filled(cc, 6.0, a(c, 36));
        p.circle_filled(cc, 2.8, c);
    }
    Rect::from_min_max(r.min + vec2(0.0, 30.0), r.max)
}

pub fn led(p: &Painter, c: Pos2, col: Color32) {
    p.circle_filled(c, 6.0, a(col, 34));
    p.circle_filled(c, 2.8, col);
}

// ── Controls ───────────────────────────────────────────────────────────────────────────────────
pub fn hit(ui: &mut Ui, r: Rect, id: impl std::hash::Hash) -> Response {
    let resp = ui.interact(r, ui.id().with(id), Sense::click());
    if resp.hovered() {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }
    resp
}

pub fn chip(ui: &mut Ui, pos: Pos2, h: f32, label: &str, on: bool) -> (Response, f32) {
    let p = ui.painter().clone();
    let w = cap_w(&p, label, 9.5, 1.0) + 2.0 * S3;
    let r = Rect::from_min_size(pos, vec2(w, h));
    let resp = hit(ui, r, ("chip", label, pos.y as i32, pos.x as i32));
    let fill = if on {
        a(AMBER, 38)
    } else if resp.hovered() {
        HOVER
    } else {
        RAISE
    };
    p.rect_filled(r, rr(3.0), fill);
    if on {
        p.rect_filled(Rect::from_min_size(r.left_bottom() - vec2(0.0, 2.0), vec2(w, 2.0)), rr(1.0), AMBER);
    }
    caps(&p, r.center() - vec2(0.0, if on { 0.5 } else { 0.0 }), Align2::CENTER_CENTER, label, 9.5, if on { AMBER } else { DIM }, 1.0);
    (resp, w)
}

/// Segmented control; returns the newly clicked index.
pub fn segmented(ui: &mut Ui, r: Rect, items: &[&str], sel: usize, id: &str) -> Option<usize> {
    let p = ui.painter().clone();
    p.rect_filled(r, rr(4.0), RAISE);
    let cw = r.width() / items.len() as f32;
    let mut clicked = None;
    for (i, it) in items.iter().enumerate() {
        let cr = Rect::from_min_size(r.min + vec2(cw * i as f32, 0.0), vec2(cw, r.height())).shrink(2.0);
        let resp = hit(ui, cr, (id, i));
        if i == sel {
            p.rect_filled(cr, rr(3.0), a(AMBER, 40));
            p.rect_filled(Rect::from_min_size(cr.left_bottom() - vec2(0.0, 2.0), vec2(cr.width(), 2.0)), rr(1.0), AMBER);
        } else if resp.hovered() {
            p.rect_filled(cr, rr(3.0), HOVER);
        }
        caps(&p, cr.center(), Align2::CENTER_CENTER, it, 9.5, if i == sel { AMBER } else { DIM }, 0.8);
        if resp.clicked() {
            clicked = Some(i);
        }
    }
    clicked
}

pub fn toggle(ui: &mut Ui, r: Rect, label: &str, hint: &str, on: &mut bool, id: &str) {
    let p = ui.painter().clone();
    let resp = hit(ui, r, ("tg", id));
    if resp.clicked() {
        *on = !*on;
    }
    let sw = Rect::from_min_size(pos2(r.left(), r.center().y - 8.0), vec2(30.0, 16.0));
    p.rect_filled(sw, rr(8.0), if *on { a(AMBER, 60) } else { RAISE });
    let kx = if *on { sw.right() - 8.0 } else { sw.left() + 8.0 };
    p.circle_filled(pos2(kx, sw.center().y), 5.5, if *on { AMBER } else { MUTE });
    txt(&p, pos2(sw.right() + S2 + 2.0, r.center().y), Align2::LEFT_CENTER, label, 12.0, if *on { TEXT } else { DIM });
    txt(&p, pos2(r.right(), r.center().y), Align2::RIGHT_CENTER, hint, 10.5, MUTE);
}

/// Rotary knob, vertical-drag. Returns true while being changed.
pub fn knob(ui: &mut Ui, c: Pos2, rad: f32, v: &mut f32, label: &str, readout: &str, col: Color32) -> bool {
    let p = ui.painter().clone();
    let hitr = Rect::from_center_size(c + vec2(0.0, 8.0), vec2(rad * 2.0 + 24.0, rad * 2.0 + 44.0));
    let resp = ui.interact(hitr, ui.id().with(("knob", label)), Sense::click_and_drag());
    let mut changed = false;
    if resp.dragged() {
        let d = resp.drag_delta();
        *v = (*v - d.y / 160.0 + d.x / 320.0).clamp(0.0, 1.0);
        changed = true;
    }
    if resp.hovered() || resp.dragged() {
        ui.ctx().set_cursor_icon(CursorIcon::ResizeVertical);
    }
    let a0 = std::f32::consts::PI * 0.75;
    let sweep = std::f32::consts::PI * 1.5;
    let arc = |from: f32, to: f32, rad: f32| -> Vec<Pos2> {
        let n = (((to - from).abs() * rad) / 2.0).ceil().max(2.0) as usize;
        (0..=n).map(|i| from + (to - from) * i as f32 / n as f32).map(|t| c + vec2(t.cos(), t.sin()) * rad).collect()
    };
    let hot = resp.hovered() || resp.dragged();
    p.circle_filled(c, rad - 4.0, if hot { HOVER } else { RAISE });
    p.add(Shape::line(arc(a0, a0 + sweep, rad - 1.5), Stroke::new(3.0_f32, LINE2)));
    if *v > 0.002 {
        p.add(Shape::line(arc(a0, a0 + sweep * *v, rad - 1.5), Stroke::new(3.0_f32, col)));
    }
    let ang = a0 + sweep * *v;
    let dir = vec2(ang.cos(), ang.sin());
    p.line_segment([c + dir * (rad * 0.28), c + dir * (rad - 8.0)], Stroke::new(2.0_f32, HI));
    num(&p, c + vec2(0.0, rad + 13.0), Align2::CENTER_CENTER, readout, 11.5, if hot { HI } else { TEXT });
    caps(&p, c + vec2(0.0, rad + 28.0), Align2::CENTER_CENTER, label, 8.5, DIM, 1.2);
    changed
}

pub fn button(ui: &mut Ui, r: Rect, label: &str, primary: bool, enabled: bool) -> Response {
    let p = ui.painter().clone();
    let resp = if enabled { hit(ui, r, ("btn", label)) } else { ui.interact(r, ui.id().with(("btn", label)), Sense::hover()) };
    let (fill, fg) = if !enabled {
        (RAISE, MUTE)
    } else if primary {
        (if resp.hovered() { a(AMBER, 70) } else { a(AMBER, 46) }, AMBER)
    } else {
        (if resp.hovered() { HOVER } else { RAISE }, TEXT)
    };
    p.rect_filled(r, rr(4.0), fill);
    if primary && enabled {
        p.rect_stroke(r, rr(4.0), Stroke::new(1.0_f32, a(AMBER, 120)));
    }
    caps(&p, r.center(), Align2::CENTER_CENTER, label, 10.0, fg, 1.4);
    resp
}

// ── Charts ─────────────────────────────────────────────────────────────────────────────────────
#[derive(Clone, Copy)]
pub struct Axes {
    pub r: Rect,
    pub x0: f64,
    pub x1: f64,
    pub y0: f64,
    pub y1: f64,
}
impl Axes {
    pub fn px(&self, x: f64) -> f32 {
        self.r.left() + ((x - self.x0) / (self.x1 - self.x0)) as f32 * self.r.width()
    }
    pub fn py(&self, y: f64) -> f32 {
        self.r.bottom() - ((y - self.y0) / (self.y1 - self.y0)) as f32 * self.r.height()
    }
    pub fn tx(&self, px: f32) -> f64 {
        self.x0 + ((px - self.r.left()) / self.r.width()) as f64 * (self.x1 - self.x0)
    }
    pub fn pt(&self, x: f64, y: f64) -> Pos2 {
        pos2(self.px(x), self.py(y))
    }
}

/// Faint horizontal gridlines + value labels in the left gutter.
pub fn ygrid(p: &Painter, ax: &Axes, ticks: &[f64], fmt: &dyn Fn(f64) -> String) {
    for &t in ticks {
        let y = ax.py(t);
        p.line_segment([pos2(ax.r.left(), y), pos2(ax.r.right(), y)], Stroke::new(1.0_f32, if t == ax.y0 { LINE2 } else { LINE }));
        num(p, pos2(ax.r.left() - 8.0, y), Align2::RIGHT_CENTER, fmt(t), 9.5, MUTE);
    }
}
pub fn xgrid(p: &Painter, ax: &Axes, ticks: &[f64], fmt: &dyn Fn(f64) -> String, labels: bool) {
    for &t in ticks {
        let x = ax.px(t);
        p.line_segment([pos2(x, ax.r.top()), pos2(x, ax.r.bottom())], Stroke::new(1.0_f32, LINE));
        if labels {
            num(p, pos2(x, ax.r.bottom() + 11.0), Align2::CENTER_CENTER, fmt(t), 9.5, MUTE);
        }
    }
}

pub fn polyline(p: &Painter, ax: &Axes, pts: &[(f64, f64)], c: Color32, w: f32) {
    if pts.len() < 2 {
        return;
    }
    let pp = p.with_clip_rect(ax.r.expand2(vec2(0.0, 2.0)));
    pp.add(Shape::line(pts.iter().map(|&(x, y)| ax.pt(x, y)).collect(), Stroke::new(w, c)));
}

/// Gradient-filled area under a curve (vertex-coloured mesh, GPU friendly).
pub fn area(p: &Painter, ax: &Axes, pts: &[(f64, f64)], c: Color32, top_alpha: u8) {
    if pts.len() < 2 {
        return;
    }
    let mut m = epaint::Mesh::default();
    let base = ax.r.bottom();
    for &(x, y) in pts {
        let px = ax.px(x);
        let py = ax.py(y).min(base);
        let frac = ((base - py) / ax.r.height()).clamp(0.0, 1.0);
        let top = a(c, (top_alpha as f32 * (0.35 + 0.65 * frac)) as u8);
        m.colored_vertex(pos2(px, py), top);
        m.colored_vertex(pos2(px, base), a(c, 0));
    }
    for i in 0..pts.len() as u32 - 1 {
        let k = i * 2;
        m.add_triangle(k, k + 1, k + 2);
        m.add_triangle(k + 1, k + 3, k + 2);
    }
    p.with_clip_rect(ax.r).add(Shape::mesh(m));
}

pub fn step_pts(pts: &[(f64, f64)]) -> Vec<(f64, f64)> {
    let mut o = Vec::with_capacity(pts.len() * 2);
    for (i, &(x, y)) in pts.iter().enumerate() {
        if i > 0 {
            o.push((x, pts[i - 1].1));
        }
        o.push((x, y));
    }
    o
}

pub fn sparkline(p: &Painter, r: Rect, vals: &[f64], c: Color32, ymax: f64) {
    if vals.len() < 2 {
        return;
    }
    let ax = Axes { r, x0: 0.0, x1: (vals.len() - 1) as f64, y0: 0.0, y1: ymax };
    let pts: Vec<(f64, f64)> = vals.iter().enumerate().map(|(i, &v)| (i as f64, v)).collect();
    area(p, &ax, &pts, c, 70);
    polyline(p, &ax, &pts, c, 1.4);
    let l = pts[pts.len() - 1];
    p.circle_filled(ax.pt(l.0, l.1), 2.6, c);
}

/// Hover card. `rows`: (swatch, label, value).
pub fn tip(p: &Painter, at: Pos2, bounds: Rect, title: &str, rows: &[(Color32, String, String)]) {
    let w = 188.0;
    let h = 30.0 + rows.len() as f32 * 18.0;
    let mut x = at.x + 14.0;
    if x + w > bounds.right() {
        x = at.x - 14.0 - w;
    }
    let y = (at.y - h / 2.0).clamp(bounds.top() + 4.0, bounds.bottom() - h - 4.0);
    let r = Rect::from_min_size(pos2(x, y), vec2(w, h));
    p.rect_filled(r.translate(vec2(0.0, 3.0)).expand(2.0), rr(8.0), Color32::from_black_alpha(90));
    p.rect_filled(r, rr(5.0), Color32::from_rgb(0x1A, 0x21, 0x2C));
    p.rect_stroke(r, rr(5.0), Stroke::new(1.0_f32, LINE2));
    num(p, r.left_top() + vec2(S3, 15.0), Align2::LEFT_CENTER, title, 10.5, HI);
    for (i, (c, l, v)) in rows.iter().enumerate() {
        let yy = r.top() + 38.0 + i as f32 * 18.0;
        p.rect_filled(Rect::from_center_size(pos2(r.left() + S3 + 3.0, yy), vec2(6.0, 6.0)), rr(1.0), *c);
        txt(p, pos2(r.left() + S3 + 14.0, yy), Align2::LEFT_CENTER, l, 11.0, DIM);
        num(p, pos2(r.right() - S3, yy), Align2::RIGHT_CENTER, v, 11.0, TEXT);
    }
}
