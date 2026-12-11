#![allow(dead_code)]
//! ProtoForge design-system widgets, painted by hand so they match the design boards 1:1:
//! letter-spaced caps labels, hatch dividers, corner-tick panels, segmented controls,
//! ember sliders, chips, and a small chart painter.

use crate::theme::*;
use egui::{
    pos2, vec2, Align2, Color32, CursorIcon, FontId, Margin, Painter, Pos2, Rect, Response, Sense,
    Shape, Stroke, Ui, Vec2,
};

pub fn alpha(c: Color32, a: u8) -> Color32 {
    Color32::from_rgba_unmultiplied(c.r(), c.g(), c.b(), a)
}

fn glyph_w(ui: &Ui, font: &FontId) -> f32 {
    ui.fonts(|f| f.glyph_width(font, 'M'))
}

/// Paints letter-spaced text. `em` is the extra tracking in em units. Returns the width used.
pub fn paint_spaced(
    p: &Painter,
    pos: Pos2,
    anchor: Align2,
    text: &str,
    font: FontId,
    color: Color32,
    em: f32,
) -> f32 {
    let g = p.fonts(|f| f.glyph_width(&font, 'M'));
    let step = g + em * font.size;
    let n = text.chars().count() as f32;
    let total = (n * step - em * font.size).max(0.0);
    let x0 = match anchor.x() {
        egui::Align::Min => pos.x,
        egui::Align::Center => pos.x - total / 2.0,
        egui::Align::Max => pos.x - total,
    };
    let mut x = x0;
    for ch in text.chars() {
        if ch != ' ' {
            p.text(
                pos2(x, pos.y),
                Align2([egui::Align::Min, anchor.y()]),
                ch,
                font.clone(),
                color,
            );
        }
        x += step;
    }
    total
}

/// Width a spaced string will occupy.
pub fn spaced_width(ui: &Ui, text: &str, size: f32, em: f32) -> f32 {
    let g = glyph_w(ui, &f(size));
    (text.chars().count() as f32 * (g + em * size) - em * size).max(0.0)
}

/// Allocates and paints a letter-spaced label.
pub fn spaced(ui: &mut Ui, text: &str, size: f32, color: Color32, em: f32) -> Response {
    let w = spaced_width(ui, text, size, em);
    let (rect, resp) = ui.allocate_exact_size(vec2(w, size * 1.5), Sense::hover());
    paint_spaced(ui.painter(), rect.left_center(), Align2::LEFT_CENTER, text, f(size), color, em);
    resp
}

/// Plain dim label helper at a given size.
pub fn text(ui: &mut Ui, s: impl Into<String>, size: f32, color: Color32) -> Response {
    ui.label(egui::RichText::new(s.into()).font(f(size)).color(color))
}

pub fn hline(p: &Painter, x0: f32, x1: f32, y: f32, c: Color32) {
    p.line_segment([pos2(x0, y), pos2(x1, y)], Stroke::new(1.0_f32, c));
}

pub fn vline(p: &Painter, x: f32, y0: f32, y1: f32, c: Color32) {
    p.line_segment([pos2(x, y0), pos2(x, y1)], Stroke::new(1.0_f32, c));
}

/// Draws ember corner ticks at the top-left and bottom-right of `r`.
pub fn corner_ticks(p: &Painter, r: Rect) {
    let t = 8.0;
    let s = Stroke::new(1.5_f32, alpha(EMBER, 200));
    let tl = r.left_top();
    p.line_segment([tl, tl + vec2(t, 0.0)], s);
    p.line_segment([tl, tl + vec2(0.0, t)], s);
    let br = r.right_bottom();
    p.line_segment([br, br - vec2(t, 0.0)], s);
    p.line_segment([br, br - vec2(0.0, t)], s);
}

/// A hairline-bordered panel with ember corner ticks. Content gets the full panel width.
pub fn panel<R>(ui: &mut Ui, ticks: bool, add: impl FnOnce(&mut Ui) -> R) -> R {
    let frame = egui::Frame::none()
        .fill(PANEL)
        .inner_margin(Margin::ZERO);
    let out = frame.show(ui, |ui| {
        ui.spacing_mut().item_spacing = vec2(0.0, 0.0);
        ui.set_width(ui.available_width());
        add(ui)
    });
    if ticks {
        corner_ticks(ui.painter(), out.response.rect);
    }
    out.inner
}

/// Panel title strip: spaced caps title on the left, dim note on the right, hairline beneath.
pub fn panel_title(ui: &mut Ui, title: &str, right: &str) {
    let w = ui.available_width();
    let (rect, _) = ui.allocate_exact_size(vec2(w, 48.0), Sense::hover());
    let p = ui.painter();
    paint_spaced(p, rect.left_center() + vec2(24.0, 2.0), Align2::LEFT_CENTER, title, fb(12.5), HI, 0.14);
    if !right.is_empty() {
        p.text(rect.right_center() - vec2(24.0, -2.0), Align2::RIGHT_CENTER, right, f(11.0), DIM);
    }
}

/// Side-panel header strip (30px): e.g. `CONFIGURATION    Ctrl B`.
pub fn side_header(ui: &mut Ui, title: &str, right: &str) {
    let w = ui.available_width();
    let (rect, _) = ui.allocate_exact_size(vec2(w, 44.0), Sense::hover());
    let p = ui.painter();
    p.rect_filled(rect, 0.0, P0);
    paint_spaced(p, rect.left_center() + vec2(16.0, 0.0), Align2::LEFT_CENTER, title, fb(11.0), HI, 0.14);
    if !right.is_empty() {
        p.text(rect.right_center() - vec2(16.0, 0.0), Align2::RIGHT_CENTER, right, f(10.0), DIM);
    }
}

/// `◢ TITLE ////////////` section header with a hatch divider.
pub fn section(ui: &mut Ui, title: &str) {
    let w = ui.available_width();
    let (rect, _) = ui.allocate_exact_size(vec2(w, 52.0), Sense::hover());
    let p = ui.painter();
    let cy = rect.center().y + 6.0;
    // ember wedge
    let a = pos2(rect.left() + 16.0, cy + 3.0);
    p.add(Shape::convex_polygon(
        vec![a, a + vec2(7.0, 0.0), a + vec2(7.0, -7.0)],
        EMBER,
        Stroke::NONE,
    ));
    let tw = paint_spaced(p, pos2(rect.left() + 32.0, cy), Align2::LEFT_CENTER, title, fm(10.0), DIM, 0.16);
    // hatch
    let hx0 = rect.left() + 32.0 + tw + 14.0;
    let hx1 = rect.right() - 16.0;
    let hp = p.with_clip_rect(Rect::from_min_max(pos2(hx0, cy - 3.0), pos2(hx1, cy + 3.0)));
    let mut x = hx0 - 6.0;
    while x < hx1 {
        hp.line_segment([pos2(x, cy + 3.0), pos2(x + 6.0, cy - 3.0)], Stroke::new(1.0_f32, LN2));
        x += 4.0;
    }
}

/// Letter-spaced chip (22px). Returns the click response.
pub fn chip(ui: &mut Ui, label: &str, active: bool) -> Response {
    let size = 10.0;
    let w = spaced_width(ui, label, size, 0.1) + 24.0;
    let (rect, resp) = ui.allocate_exact_size(vec2(w, 28.0), Sense::click());
    let p = ui.painter();
    let hov = resp.hovered();
    if active {
        p.rect_filled(rect, 0.0, alpha(EMBER, 40));
    } else if hov {
        p.rect_filled(rect, 0.0, P3);
    } else {
        p.rect_filled(rect, 0.0, PANEL_ALT);
    }
    let col = if active { EMBER } else if hov { TEXT } else { DIM };
    paint_spaced(p, rect.center(), Align2::CENTER_CENTER, label, f(size), col, 0.1);
    resp.on_hover_cursor(CursorIcon::PointingHand)
}

/// Three-way (or n-way) segmented control with two-line labels. Returns clicked index.
pub fn segmented(ui: &mut Ui, items: &[&str], selected: usize) -> Option<usize> {
    let w = ui.available_width();
    let (rect, _) = ui.allocate_exact_size(vec2(w, 56.0), Sense::hover());
    let n = items.len() as f32;
    let cell = (rect.width() - 32.0) / n;
    let mut clicked = None;
    let p = ui.painter().clone();
    let outer = Rect::from_min_size(rect.left_top() + vec2(16.0, 4.0), vec2(cell * n, 48.0));
    p.rect_filled(outer, 0.0, PANEL_ALT);
    for (i, label) in items.iter().enumerate() {
        let r = Rect::from_min_size(outer.left_top() + vec2(cell * i as f32, 0.0), vec2(cell, 48.0));
        let resp = ui.interact(r, ui.id().with(("seg", i)), Sense::click());
        let on = i == selected;
        if on {
            p.rect_filled(r.shrink(3.0), 0.0, alpha(EMBER, 46));
        } else if resp.hovered() {
            p.rect_filled(r, 0.0, P3);
        }
        let col = if on { EMBER } else { DIM };
        let lines: Vec<&str> = label.split('\n').collect();
        let lh = 15.0;
        let y0 = r.center().y - (lines.len() as f32 - 1.0) * lh / 2.0 - 1.0;
        for (k, l) in lines.iter().enumerate() {
            paint_spaced(&p, pos2(r.center().x, y0 + k as f32 * lh), Align2::CENTER_CENTER, l, f(11.0), col, 0.08);
        }
        if resp.clicked() {
            clicked = Some(i);
        }
        resp.on_hover_cursor(CursorIcon::PointingHand);
    }
    clicked
}

/// Ember slider: caps label left, ember value right, hairline track with ember fill + block thumb.
pub fn slider(ui: &mut Ui, label: &str, value_text: &str, v: &mut f64, lo: f64, hi: f64) -> bool {
    let w = ui.available_width();
    let (rect, _) = ui.allocate_exact_size(vec2(w, 64.0), Sense::hover());
    let track = Rect::from_min_max(pos2(rect.left() + 16.0, rect.top() + 34.0), pos2(rect.right() - 16.0, rect.bottom() - 10.0));
    let id = ui.id().with(("slider", label));
    let resp = ui.interact(track.expand2(vec2(4.0, 2.0)), id, Sense::click_and_drag());
    let mut changed = false;
    if resp.dragged() || resp.clicked() {
        if let Some(pt) = resp.interact_pointer_pos() {
            let t = ((pt.x - track.left()) / track.width()).clamp(0.0, 1.0) as f64;
            let nv = lo + t * (hi - lo);
            if (nv - *v).abs() > f64::EPSILON {
                *v = nv;
                changed = true;
            }
        }
    }
    let t = ((*v - lo) / (hi - lo)).clamp(0.0, 1.0) as f32;
    let p = ui.painter();
    paint_spaced(p, pos2(rect.left() + 16.0, rect.top() + 14.0), Align2::LEFT_CENTER, label, f(11.0), DIM, 0.06);
    p.text(pos2(rect.right() - 16.0, rect.top() + 14.0), Align2::RIGHT_CENTER, value_text, fm(11.0), EMBER);
    let cy = track.center().y;
    p.line_segment([pos2(track.left(), cy), pos2(track.right(), cy)], Stroke::new(3.0_f32, LN2));
    let tx = track.left() + t * track.width();
    p.line_segment([pos2(track.left(), cy), pos2(tx, cy)], Stroke::new(3.0_f32, EMBER));
    let th = Rect::from_center_size(pos2(tx, cy), vec2(9.0, 18.0));
    p.rect_filled(th, 0.0, THUMB);
    if resp.hovered() || resp.dragged() {
        ui.output_mut(|o| o.cursor_icon = CursorIcon::PointingHand);
    }
    changed
}

/// Switch row: 26x12 hairline switch, label, dim note on the right.
pub fn toggle(ui: &mut Ui, label: &str, note: &str, on: &mut bool) -> bool {
    let w = ui.available_width();
    let (rect, resp) = ui.allocate_exact_size(vec2(w, 44.0), Sense::click());
    let p = ui.painter();
    if resp.hovered() {
        p.rect_filled(rect, 0.0, alpha(Color32::WHITE, 4));
    }
    let sw = Rect::from_min_size(pos2(rect.left() + 16.0, rect.center().y - 8.0), vec2(36.0, 16.0));
    p.rect_filled(sw, 0.0, if *on { alpha(EMBER, 50) } else { PANEL_ALT });
    let kx = if *on { sw.right() - 12.0 } else { sw.left() + 2.0 };
    let knob = Rect::from_min_size(pos2(kx, sw.top() + 2.0), vec2(10.0, 11.0));
    p.rect_filled(knob, 0.0, if *on { EMBER } else { MUTE });
    p.text(pos2(sw.right() + 16.0, rect.center().y), Align2::LEFT_CENTER, label, f(12.5), HI);
    p.text(pos2(rect.right() - 16.0, rect.center().y), Align2::RIGHT_CENTER, note, f(11.0), DIM);
    let clicked = resp.clicked();
    if clicked {
        *on = !*on;
    }
    clicked
}

/// Key/value row (label dim left, value right).
pub fn kv(ui: &mut Ui, k: &str, v: &str, vcol: Color32, size: f32, pad: f32, h: f32) {
    let w = ui.available_width();
    let (rect, _) = ui.allocate_exact_size(vec2(w, h), Sense::hover());
    let p = ui.painter();
    p.text(pos2(rect.left() + pad, rect.center().y), Align2::LEFT_CENTER, k, f(size), DIM);
    p.text(pos2(rect.right() - pad, rect.center().y), Align2::RIGHT_CENTER, v, f(size), vcol);
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum BtnKind {
    Primary,
    Plain,
    Danger,
}

/// Letter-spaced button. `play` draws a ▶ glyph before the label.
pub fn button(ui: &mut Ui, label: &str, kind: BtnKind, play: bool, enabled: bool) -> Response {
    let size = 12.0;
    let tw = spaced_width(ui, label, size, 0.16);
    let pad = 28.0;
    let icon = if play { 26.0 } else { 0.0 };
    let (rect, resp) = ui.allocate_exact_size(vec2(tw + pad * 2.0 + icon, 46.0), Sense::click());
    let p = ui.painter();
    let (col, bd) = match kind {
        BtnKind::Primary => (EMBER, EMBER),
        BtnKind::Plain => (TEXT, Color32::TRANSPARENT),
        BtnKind::Danger => (RED, RED),
    };
    let (col, bd) = if enabled { (col, bd) } else { (MUTE, Color32::TRANSPARENT) };
    let base = if kind == BtnKind::Plain || !enabled { PANEL_ALT } else { alpha(col, 30) };
    p.rect_filled(rect, 0.0, base);
    if enabled && resp.hovered() {
        p.rect_filled(rect, 0.0, alpha(if kind == BtnKind::Plain { Color32::WHITE } else { col }, 22));
    }
    if bd != Color32::TRANSPARENT {
        p.rect_stroke(rect, 0.0, Stroke::new(1.0_f32, bd));
    }
    let mut x = rect.left() + pad;
    if play {
        let c = pos2(x + 5.0, rect.center().y);
        p.add(Shape::convex_polygon(
            vec![c + vec2(-5.0, -6.0), c + vec2(6.0, 0.0), c + vec2(-5.0, 6.0)],
            col,
            Stroke::NONE,
        ));
        x += icon;
    }
    paint_spaced(p, pos2(x, rect.center().y), Align2::LEFT_CENTER, label, fm(size), col, 0.16);
    if enabled {
        resp.on_hover_cursor(CursorIcon::PointingHand)
    } else {
        resp
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum IconKind {
    Play,
    Pause,
    Reset,
}

/// 36x36 square icon button (ember outline when `primary`).
pub fn icon_button(ui: &mut Ui, kind: IconKind, primary: bool) -> Response {
    let dims = if kind == IconKind::Reset { vec2(36.0, 36.0) } else { vec2(44.0, 36.0) };
    let (rect, resp) = ui.allocate_exact_size(dims, Sense::click());
    let p = ui.painter();
    let col = if primary { EMBER } else { TEXT };
    if resp.hovered() {
        p.rect_filled(rect, 0.0, alpha(if primary { EMBER } else { Color32::WHITE }, 24));
    } else {
        p.rect_filled(rect, 0.0, if primary { alpha(EMBER, 34) } else { PANEL_ALT });
    }
    let c = rect.center();
    match kind {
        IconKind::Play => {
            p.add(Shape::convex_polygon(
                vec![c + vec2(-4.0, -6.0), c + vec2(6.0, 0.0), c + vec2(-4.0, 6.0)],
                col,
                Stroke::NONE,
            ));
        }
        IconKind::Pause => {
            p.rect_filled(Rect::from_center_size(c + vec2(-3.5, 0.0), vec2(3.0, 11.0)), 0.0, col);
            p.rect_filled(Rect::from_center_size(c + vec2(3.5, 0.0), vec2(3.0, 11.0)), 0.0, col);
        }
        IconKind::Reset => {
            let r = 6.0;
            let mut pts = vec![];
            for i in 0..=22 {
                let a = (-60.0f32 + i as f32 * 14.5).to_radians();
                pts.push(c + vec2(a.cos() * r, a.sin() * r));
            }
            p.add(Shape::line(pts.clone(), Stroke::new(1.6_f32, col)));
            let end = pts[0];
            p.add(Shape::convex_polygon(
                vec![end + vec2(-5.0, -4.0), end + vec2(3.0, -6.0), end + vec2(2.0, 3.0)],
                col,
                Stroke::NONE,
            ));
        }
    }
    resp.on_hover_cursor(CursorIcon::PointingHand)
}

/// Mini status dot (square) + label, as in the title bar status.
pub fn status_dot(p: &Painter, pos: Pos2, color: Color32) {
    p.rect_filled(Rect::from_center_size(pos, vec2(8.0, 8.0)), 0.0, color);
}

// ───────────────────────── charts ─────────────────────────

pub struct Series<'a> {
    pub pts: &'a [(f64, f64)],
    pub color: Color32,
    pub width: f32,
    pub dashed: bool,
    pub fill: Option<Color32>,
    pub markers: bool,
    pub step: bool,
}

impl<'a> Series<'a> {
    pub fn line(pts: &'a [(f64, f64)], color: Color32) -> Self {
        Self { pts, color, width: 1.5, dashed: false, fill: None, markers: false, step: false }
    }
    pub fn dashed(mut self) -> Self {
        self.dashed = true;
        self
    }
    pub fn fill(mut self, c: Color32) -> Self {
        self.fill = Some(c);
        self
    }
    pub fn markers(mut self) -> Self {
        self.markers = true;
        self.width = 1.8;
        self
    }
    pub fn step(mut self) -> Self {
        self.step = true;
        self
    }
}

pub struct ChartSpec<'a> {
    pub x: (f64, f64),
    pub y: (f64, f64),
    pub y_ticks: usize,
    pub x_ticks: usize,
    pub vgrid: bool,
    pub x_fmt: &'a dyn Fn(f64) -> String,
    pub y_fmt: &'a dyn Fn(f64) -> String,
    /// Optional vertical playhead at this x.
    pub cursor_x: Option<f64>,
    pub left: f32,
    pub bottom: f32,
}

/// Fills `rect` with a dotted-grid line chart in the ProtoForge style.
pub fn chart(ui: &mut Ui, rect: Rect, series: &[Series], spec: &ChartSpec) {
    let p = ui.painter_at(rect.expand(30.0).intersect(ui.clip_rect()));
    let plot = Rect::from_min_max(
        pos2(rect.left() + spec.left, rect.top() + 6.0),
        pos2(rect.right() - 14.0, rect.bottom() - spec.bottom),
    );
    let (x0, x1) = spec.x;
    let (y0, y1) = spec.y;
    let sx = |x: f64| plot.left() + ((x - x0) / (x1 - x0).max(1e-9)) as f32 * plot.width();
    let sy = |y: f64| plot.bottom() - ((y - y0) / (y1 - y0).max(1e-9)) as f32 * plot.height();

    // horizontal ticks + dotted grid
    for i in 0..=spec.y_ticks {
        let v = y0 + (y1 - y0) * i as f64 / spec.y_ticks as f64;
        let y = sy(v);
        p.text(pos2(plot.left() - 8.0, y), Align2::RIGHT_CENTER, (spec.y_fmt)(v), f(10.0), DIM);
        let shapes = Shape::dashed_line(&[pos2(plot.left(), y), pos2(plot.right(), y)], Stroke::new(1.0_f32, LN2), 2.0, 4.0);
        p.extend(shapes);
    }
    for i in 0..=spec.x_ticks {
        let v = x0 + (x1 - x0) * i as f64 / spec.x_ticks as f64;
        let x = sx(v);
        if spec.vgrid {
            p.line_segment([pos2(x, plot.top()), pos2(x, plot.bottom())], Stroke::new(1.0_f32, alpha(LN2, 120)));
        }
        let anchor = if i == spec.x_ticks && spec.x_ticks > 0 { Align2::RIGHT_TOP } else if i == 0 { Align2::LEFT_TOP } else { Align2::CENTER_TOP };
        p.text(pos2(x, plot.bottom() + 8.0), anchor, (spec.x_fmt)(v), f(10.0), DIM);
    }
    p.line_segment([plot.left_bottom(), plot.right_bottom()], Stroke::new(1.0_f32, LN2));

    let clip = p.with_clip_rect(plot.expand2(vec2(6.0, 6.0)));
    for s in series {
        if s.pts.is_empty() {
            continue;
        }
        let mut pts: Vec<Pos2> = Vec::with_capacity(s.pts.len() * 2);
        for (i, &(x, y)) in s.pts.iter().enumerate() {
            let pt = pos2(sx(x), sy(y.clamp(y0, y1)));
            if s.step && i > 0 {
                pts.push(pos2(pt.x, pts[pts.len() - 1].y));
            }
            pts.push(pt);
        }
        if let Some(fc) = s.fill {
            for w in pts.windows(2) {
                clip.add(Shape::convex_polygon(
                    vec![w[0], w[1], pos2(w[1].x, plot.bottom()), pos2(w[0].x, plot.bottom())],
                    fc,
                    Stroke::NONE,
                ));
            }
        }
        if s.dashed {
            clip.extend(Shape::dashed_line(&pts, Stroke::new(s.width, s.color), 5.0, 4.0));
        } else if pts.len() > 1 {
            clip.add(Shape::line(pts.clone(), Stroke::new(s.width, s.color)));
        }
        if s.markers {
            for pt in &pts {
                clip.rect_filled(Rect::from_center_size(*pt, vec2(9.0, 9.0)), 0.0, BG);
                clip.rect_stroke(Rect::from_center_size(*pt, vec2(9.0, 9.0)), 0.0, Stroke::new(1.8_f32, s.color));
            }
        }
    }
    if let Some(cx) = spec.cursor_x {
        if cx >= x0 && cx <= x1 {
            let x = sx(cx);
            p.line_segment([pos2(x, plot.top()), pos2(x, plot.bottom())], Stroke::new(1.0_f32, alpha(HI, 150)));
        }
    }
}

/// Legend entry: coloured square + label.
pub fn legend_item(ui: &mut Ui, color: Color32, label: &str) {
    let w = label.chars().count() as f32 * 6.6 + 22.0;
    let (rect, _) = ui.allocate_exact_size(vec2(w, 16.0), Sense::hover());
    let p = ui.painter();
    p.rect_filled(Rect::from_center_size(rect.left_center() + vec2(5.0, 0.0), vec2(9.0, 9.0)), 0.0, color);
    p.text(rect.left_center() + vec2(16.0, 0.0), Align2::LEFT_CENTER, label, f(11.0), DIM);
}

#[allow(dead_code)]
pub fn size_v(w: f32, h: f32) -> Vec2 {
    vec2(w, h)
}
