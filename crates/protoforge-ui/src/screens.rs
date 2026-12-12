//! The five prototype screens. Everything is custom-painted; widgets come from `ds`.

use crate::data::*;
use std::path::PathBuf;
use crate::ds::*;
use crate::App;
use egui::*;

const ONE_WAY: f64 = 0.040;

/// Round an axis maximum up to a 1/2/2.5/5/10 step so ticks stay readable as live data grows.
pub fn nice_max(v: f64) -> f64 {
    let v = v.max(1e-6);
    let e = 10f64.powf(v.log10().floor());
    [1.0, 2.0, 2.5, 5.0, 10.0].iter().map(|k| k * e).find(|k| *k >= v).unwrap_or(10.0 * e)
}
fn mx(v: &[f64]) -> f64 {
    v.iter().cloned().fold(1.0, f64::max)
}
pub const CLS_COL: [Color32; 5] = [DATA, ACK, RETX, LOST, CRC];
pub const CLS_NAME: [&str; 5] = ["DATA", "ACK", "RETX", "LOST", "CRC"];

pub fn class(p: &Pkt) -> usize {
    if p.lost {
        3
    } else if p.crc_fail {
        4
    } else if p.kind == Kind::Ack {
        1
    } else if p.retx > 0 {
        2
    } else {
        0
    }
}

/// Shape language: colour is never the only cue. DATA ▸  ACK ◂  RETX ○  LOST ✕  CRC ◆
pub fn glyph(p: &Painter, c: Pos2, k: usize, col: Color32, s: f32) {
    match k {
        0 => { p.add(Shape::convex_polygon(vec![c + vec2(-s * 0.6, -s), c + vec2(s * 0.9, 0.0), c + vec2(-s * 0.6, s)], col, Stroke::NONE)); }
        1 => { p.add(Shape::convex_polygon(vec![c + vec2(s * 0.6, -s), c + vec2(-s * 0.9, 0.0), c + vec2(s * 0.6, s)], col, Stroke::NONE)); }
        2 => { p.add(Shape::circle_stroke(c, s, Stroke::new(1.6_f32, col))); }
        3 => {
            let st = Stroke::new(1.7_f32, col);
            p.line_segment([c + vec2(-s, -s), c + vec2(s, s)], st);
            p.line_segment([c + vec2(-s, s), c + vec2(s, -s)], st);
        }
        _ => { p.add(Shape::convex_polygon(vec![c + vec2(0.0, -s * 1.1), c + vec2(s * 1.1, 0.0), c + vec2(0.0, s * 1.1), c + vec2(-s * 1.1, 0.0)], col, Stroke::NONE)); }
    }
}

fn lane_geom(k: &Pkt) -> (f64, f64, f64) {
    // (t_end, frac_end, frac_start) in lane space: 0 = sender lane, 1 = receiver lane
    match (k.kind, k.lost) {
        (Kind::Data, false) => (k.t_arr, 1.0, 0.0),
        (Kind::Data, true) => (k.t_arr, ((k.t_arr - k.t_send) / ONE_WAY).clamp(0.2, 0.9), 0.0),
        (Kind::Ack, false) => (k.t_arr, 0.0, 1.0),
        (Kind::Ack, true) => (k.t_send + (k.t_arr - k.t_send) * 0.55, 0.45, 1.0),
    }
}

const FIELD_NAMES: [&str; 9] = ["magic", "ver|type", "flags", "conn_id", "seq", "ack", "wnd", "len", "ts"];
const FIELD_LEN: [u32; 9] = [2, 1, 1, 4, 4, 4, 2, 2, 4];
fn field_col(i: usize) -> Color32 {
    [Color32::from_rgb(0x7A, 0x86, 0x9B), DATA, RETX, Color32::from_rgb(0x9A, 0xA6, 0xBA), Color32::from_rgb(0x6F, 0xD0, 0xF4), ACK, CRC, Color32::from_rgb(0xFF, 0xA6, 0x6B), Color32::from_rgb(0xB9, 0xC3, 0xD4)][i]
}

impl App {
    // ═══════════════════════════════════════════════════════ shared: packet inspector ═══════════
    pub fn inspector(&mut self, ui: &mut Ui, r: Rect) {
        let p = ui.painter().clone();
        panel(&p, r);
        if self.d.pk.is_empty() {
            caps(&p, pos2(r.left() + S4, r.top() + S4 + 6.0), Align2::LEFT_CENTER, "PACKET INSPECTOR", 10.0, DIM, 1.8);
            txt(&p, pos2(r.left() + S4, r.top() + 60.0), Align2::LEFT_CENTER, "Select a packet from the diagram or capture", 11.5, DIM);
            txt(&p, pos2(r.left() + S4, r.top() + 80.0), Align2::LEFT_CENTER, "table to inspect its PFv1 wire format.", 11.5, DIM);
            return;
        }
        let pk = self.d.pk[self.sel.min(self.d.pk.len() - 1)].clone();
        let ev = self.engine.packets.get(pk.src).cloned();
        let cl = class(&pk);
        let x0 = r.left() + S4;
        let x1 = r.right() - S4;
        let mut y = r.top() + S4 + 6.0;
        caps(&p, pos2(x0, y), Align2::LEFT_CENTER, "PACKET INSPECTOR", 10.0, DIM, 1.8);
        num(&p, pos2(x1, y), Align2::RIGHT_CENTER, format!("#{}", pk.no), 10.5, MUTE);
        y += 30.0;
        // headline
        glyph(&p, pos2(x0 + 8.0, y + 2.0), cl, CLS_COL[cl], 8.0);
        let t = if pk.kind == Kind::Data { format!("{}  seq {}", pk.ptype, pk.seq) } else { format!("ACK  ack {}", pk.ack) };
        num(&p, pos2(x0 + 26.0, y + 2.0), Align2::LEFT_CENTER, t, 17.0, HI);
        y += 28.0;
        let tag = match cl {
            3 => "LOST IN TRANSIT".to_string(),
            4 => "CRC FAIL · DISCARDED".to_string(),
            2 => format!("RETRANSMIT #{}", pk.retx),
            1 => "ACKNOWLEDGEMENT".to_string(),
            _ => "DELIVERED".to_string(),
        };
        let tw = cap_w(&p, &tag, 9.5, 1.3) + 20.0;
        let tr = Rect::from_min_size(pos2(x0, y), vec2(tw, 22.0));
        p.rect_filled(tr, rr(3.0), a(CLS_COL[cl], 36));
        caps(&p, tr.center(), Align2::CENTER_CENTER, &tag, 9.5, CLS_COL[cl], 1.3);
        y += 36.0;
        // key/values
        let dur = (lane_geom(&pk).0 - pk.t_send) * 1000.0;
        let kv = [
            ("direction", if pk.kind == Kind::Data { "sender → receiver" } else { "receiver → sender" }.to_string()),
            ("t(send)", format!("{:.2} ms", pk.t_send * 1000.0)),
            ("t(arrive)", if pk.lost { "—".into() } else { format!("{:.2} ms", pk.t_arr * 1000.0) }),
            ("one-way delay", if pk.lost { "—".into() } else { format!("{dur:.2} ms") }),
            ("wire size", ev.as_ref().map_or("—".to_string(), |e| format!("{} B  ({} + {} + 4)", e.packet.wire_len(), protoforge_wire::HEADER_LEN, e.packet.payload.len()))),
        ];
        for (k, v) in kv.iter() {
            txt(&p, pos2(x0, y), Align2::LEFT_CENTER, k, 11.5, DIM);
            num(&p, pos2(x1, y), Align2::RIGHT_CENTER, v, 11.5, TEXT);
            y += 22.0;
        }
        y += S3;
        // wire strip
        caps(&p, pos2(x0, y), Align2::LEFT_CENTER, "WIRE FORMAT", 9.0, MUTE, 1.6);
        num(&p, pos2(x1, y), Align2::RIGHT_CENTER, "header 24 B", 9.5, MUTE);
        y += 16.0;
        let sw = x1 - x0;
        let hdr_w = if pk.kind == Kind::Data { sw * 0.58 } else { sw * 0.80 };
        let pay_w = if pk.kind == Kind::Data { sw * 0.28 } else { 2.0 };
        let crc_w = sw - hdr_w - pay_w - 6.0;
        let mut bx = x0;
        for i in 0..9 {
            let w = hdr_w * FIELD_LEN[i] as f32 / 24.0;
            let seg = Rect::from_min_size(pos2(bx, y), vec2(w - 1.5, 26.0));
            p.rect_filled(seg, rr(2.0), a(field_col(i), 215));
            if w > 30.0 {
                num(&p, seg.center(), Align2::CENTER_CENTER, FIELD_NAMES[i].chars().take(((w / 6.5) as usize).max(2)).collect::<String>(), 8.5, Color32::from_rgb(0x07, 0x09, 0x0D));
            }
            bx += w;
        }
        if pk.kind == Kind::Data {
            let pr = Rect::from_min_size(pos2(bx + 3.0, y), vec2(pay_w, 26.0));
            p.rect_filled(pr, rr(2.0), RAISE);
            for k in 0..(pr.width() / 7.0) as i32 {
                let sx = pr.left() + 4.0 + k as f32 * 7.0;
                p.line_segment([pos2(sx, pr.bottom() - 4.0), pos2(sx + 6.0, pr.top() + 4.0)], Stroke::new(1.0_f32, LINE2));
            }
            caps(&p, pr.center(), Align2::CENTER_CENTER, &format!("PAYLOAD {} B", pk.paylen), 8.5, DIM, 1.0);
        }
        let cr = Rect::from_min_size(pos2(x1 - crc_w, y), vec2(crc_w, 26.0));
        p.rect_filled(cr, rr(2.0), a(if pk.crc_fail { CRC } else { LOST }, if pk.crc_fail { 230 } else { 150 }));
        caps(&p, cr.center(), Align2::CENTER_CENTER, "CRC", 8.5, Color32::from_rgb(0x07, 0x09, 0x0D), 1.0);
        y += 38.0;
        // fields table
        let e = ev.as_ref();
        let vals: [String; 9] = [
            "0x5046 \"PF\"".into(),
            e.map_or("—".into(), |e| format!("v{} · {}", e.packet.version, e.packet.pkt_type.as_str())),
            e.map_or("—".into(), |e| format!("0b{:08b} {}", e.packet.flags.0, e.packet.flags.label())),
            e.map_or("—".into(), |e| format!("0x{:08X}", e.packet.conn_id)),
            if pk.kind == Kind::Data { pk.seq.to_string() } else { "—".into() },
            if pk.kind == Kind::Ack { pk.ack.to_string() } else { "0".into() },
            e.map_or("—".into(), |e| e.packet.wnd.to_string()),
            pk.paylen.to_string(),
            pk.ts.to_string(),
        ];
        let mut off = 0;
        for i in 0..9 {
            p.rect_filled(Rect::from_min_size(pos2(x0, y - 7.0), vec2(3.0, 14.0)), rr(1.5), field_col(i));
            num(&p, pos2(x0 + 12.0, y), Align2::LEFT_CENTER, format!("{off:04}"), 9.5, MUTE);
            num(&p, pos2(x0 + 52.0, y), Align2::LEFT_CENTER, FIELD_NAMES[i], 11.5, field_col(i));
            num(&p, pos2(x1, y), Align2::RIGHT_CENTER, &vals[i], 11.5, TEXT);
            off += FIELD_LEN[i];
            y += 21.0;
        }
        y += S2;
        // hex
        caps(&p, pos2(x0, y), Align2::LEFT_CENTER, "HEADER BYTES", 9.0, MUTE, 1.6);
        y += 18.0;
        let bytes: Vec<(u8, usize)> = e
            .map(|e| {
                e.raw_bytes
                    .iter()
                    .take(24)
                    .enumerate()
                    .map(|(i, &b)| (b, match i { 0..=1 => 0, 2 => 1, 3 => 2, 4..=7 => 3, 8..=11 => 4, 12..=15 => 5, 16..=17 => 6, 18..=19 => 7, _ => 8 }))
                    .collect()
            })
            .unwrap_or_default();
        for (row, chunk) in bytes.chunks(8).enumerate() {
            num(&p, pos2(x0, y + row as f32 * 19.0), Align2::LEFT_CENTER, format!("{:04X}", row * 8), 10.0, MUTE);
            for (i, (b, f)) in chunk.iter().enumerate() {
                num(&p, pos2(x0 + 44.0 + i as f32 * 29.0, y + row as f32 * 19.0), Align2::LEFT_CENTER, format!("{b:02X}"), 11.5, field_col(*f));
            }
        }
        // attempts for this segment: the story of one seq number
        y += 3.0 * 19.0 + S3;
        let sq = if pk.kind == Kind::Data { pk.seq } else { pk.ack.saturating_sub(1) };
        if y + 70.0 < r.bottom() {
            caps(&p, pos2(x0, y), Align2::LEFT_CENTER, &format!("SEGMENT {sq} · ATTEMPTS"), 9.0, MUTE, 1.6);
            y += 20.0;
            let tries: Vec<&Pkt> = self.d.pk.iter().filter(|k| k.kind == Kind::Data && k.seq == sq && k.t_send <= self.now).collect();
            for (n, k) in tries.iter().take(4).enumerate() {
                if y + 12.0 > r.bottom() {
                    break;
                }
                let c = class(k);
                glyph(&p, pos2(x0 + 6.0, y), c, CLS_COL[c], 4.2);
                num(&p, pos2(x0 + 20.0, y), Align2::LEFT_CENTER, format!("try {}", n + 1), 10.5, DIM);
                num(&p, pos2(x0 + 76.0, y), Align2::LEFT_CENTER, format!("{:.3} s", k.t_send), 10.5, TEXT);
                let out = if k.lost { "lost" } else if k.crc_fail { "crc fail" } else if k.t_done <= self.now { "acked" } else { "in flight" };
                caps(&p, pos2(x1, y), Align2::RIGHT_CENTER, &out.to_uppercase(), 9.0, CLS_COL[c], 1.2);
                y += 20.0;
            }
        }
    }

    // ═══════════════════════════════════════════════════════════════════ LAB ═══════════════════
    pub fn lab(&mut self, ui: &mut Ui, r: Rect) {
        let p = ui.painter().clone();
        let iw = 356.0;
        let main = Rect::from_min_max(r.min, pos2(r.right() - iw - S3, r.bottom()));
        self.inspector(ui, Rect::from_min_max(pos2(r.right() - iw, r.top()), r.max));

        if self.d.pk.is_empty() {
            panel(&p, main);
            caps(&p, main.left_top() + vec2(S4, 22.0), Align2::LEFT_CENTER, "TIME–SEQUENCE", 10.0, DIM, 1.8);
            txt(&p, main.center(), Align2::CENTER_CENTER, "Press ▶ to run a live UDP session through protoforge-netem", 13.0, DIM);
            return;
        }
        let ov_h = 56.0;
        let lane_h = 150.0;
        let strip_h = 92.0;
        let diag_h = main.height() - ov_h - lane_h - strip_h - 3.0 * S3;
        let ov = Rect::from_min_size(main.min, vec2(main.width(), ov_h));
        let dg = Rect::from_min_size(ov.left_bottom() + vec2(0.0, S3), vec2(main.width(), diag_h));
        let ln = Rect::from_min_size(dg.left_bottom() + vec2(0.0, S3), vec2(main.width(), lane_h));
        let st = Rect::from_min_size(ln.left_bottom() + vec2(0.0, S3), vec2(main.width(), strip_h));
        let now = self.now;
        let nseg = self.d.nseg;
        let span = 0.7;
        let (x0, x1) = (now - span * 0.92, now + span * 0.08);
        let gut = 104.0;

        // ── overview minimap ───────────────────────────────────────────────────────────────────
        panel(&p, ov);
        caps(&p, ov.left_top() + vec2(S4, 14.0), Align2::LEFT_CENTER, "OVERVIEW", 9.0, MUTE, 1.6);
        num(&p, ov.left_top() + vec2(S4, 35.0), Align2::LEFT_CENTER, format!("{:.1} s", self.d.tmax), 11.0, DIM);
        let oa = Axes { r: Rect::from_min_max(ov.min + vec2(gut + S2, 8.0), ov.max - vec2(S4, 8.0)), x0: 0.0, x1: self.d.tmax, y0: 0.0, y1: nice_max(mx(&self.d.goodput)) };
        p.rect_filled(oa.r, rr(3.0), Color32::from_rgb(0x0A, 0x0D, 0x12));
        let gp = self.d.series(&self.d.goodput, now);
        area(&p, &oa, &gp, DATA, 90);
        polyline(&p, &oa, &gp, DATA, 1.3);
        for k in self.d.pk.iter().filter(|k| k.kind == Kind::Data && (k.lost || k.crc_fail) && k.t_send <= now) {
            let x = oa.px(k.t_send);
            p.line_segment([pos2(x, oa.r.bottom() - 6.0), pos2(x, oa.r.bottom())], Stroke::new(1.0_f32, if k.lost { LOST } else { CRC }));
        }
        let vr = Rect::from_min_max(pos2(oa.px(x0.max(0.0)), oa.r.top()), pos2(oa.px(x1.min(self.d.tmax)), oa.r.bottom()));
        p.rect_filled(vr, rr(2.0), a(AMBER, 26));
        p.rect_stroke(vr, rr(2.0), Stroke::new(1.0_f32, a(AMBER, 160)));
        let resp = ui.interact(oa.r, ui.id().with("ovseek"), Sense::click_and_drag());
        if let (true, Some(pp)) = (resp.dragged() || resp.clicked(), resp.interact_pointer_pos()) {
            self.now = oa.tx(pp.x).clamp(0.0, self.d.end);
            self.follow = self.now >= self.d.end - 0.02 * self.d.tmax;
        }
        if resp.hovered() {
            ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
        }

        // ── time-sequence diagram ──────────────────────────────────────────────────────────────
        panel(&p, dg);
        caps(&p, dg.left_top() + vec2(S4, 18.0), Align2::LEFT_CENTER, "TIME–SEQUENCE", 10.0, DIM, 1.8);
        num(&p, dg.left_top() + vec2(S4 + 134.0, 18.0), Align2::LEFT_CENTER, format!("span {span:.1} s"), 10.0, MUTE);
        let mut lx = dg.right() - S4;
        for k in (0..5).rev() {
            let w = cap_w(&p, CLS_NAME[k], 9.0, 1.0);
            caps(&p, pos2(lx, dg.top() + 18.0), Align2::RIGHT_CENTER, CLS_NAME[k], 9.0, DIM, 1.0);
            glyph(&p, pos2(lx - w - 11.0, dg.top() + 18.0), k, CLS_COL[k], 4.5);
            lx -= w + 34.0;
        }
        let ruler = Rect::from_min_max(pos2(dg.left() + gut, dg.top() + 38.0), pos2(dg.right() - S4, dg.top() + 60.0));
        let plot = Rect::from_min_max(pos2(ruler.left(), ruler.bottom()), pos2(ruler.right(), dg.bottom() - S3));
        let ax = Axes { r: plot, x0, x1, y0: 0.0, y1: 1.0 };
        let ys = plot.top() + 26.0;
        let yr = plot.bottom() - 26.0;
        // vertical grid + ruler ticks
        let mut tk = (x0 * 20.0).ceil() as i64;
        while (tk as f64) / 20.0 <= x1 {
            let t = tk as f64 / 20.0;
            let x = ax.px(t);
            let major = tk % 2 == 0;
            p.line_segment([pos2(x, plot.top()), pos2(x, plot.bottom())], Stroke::new(1.0_f32, if major { LINE } else { Color32::from_rgb(0x12, 0x17, 0x1E) }));
            p.line_segment([pos2(x, ruler.bottom() - if major { 7.0 } else { 3.0 }), pos2(x, ruler.bottom())], Stroke::new(1.0_f32, LINE2));
            if major && t >= 0.0 {
                num(&p, pos2(x, ruler.top() + 7.0), Align2::CENTER_CENTER, format!("{t:.2}"), 9.5, MUTE);
            }
            tk += 1;
        }
        // lanes
        for (y, name, ep) in [(ys, "SENDER", "127.0.0.1:9000"), (yr, "RECEIVER", "127.0.0.1:9001")] {
            p.line_segment([pos2(plot.left(), y), pos2(plot.right(), y)], Stroke::new(1.5_f32, LINE2));
            caps(&p, pos2(dg.left() + S4, y - 7.0), Align2::LEFT_CENTER, name, 10.0, TEXT, 1.6);
            num(&p, pos2(dg.left() + S4, y + 9.0), Align2::LEFT_CENTER, ep, 9.0, MUTE);
        }
        // selection cursors A/B
        let selp = self.d.pk[self.sel.min(self.d.pk.len() - 1)].clone();
        let (sel_end, _, _) = lane_geom(&selp);
        let (ca, cb) = (ax.px(selp.t_send), ax.px(sel_end));
        let cp = p.with_clip_rect(Rect::from_min_max(pos2(plot.left(), ruler.top()), pos2(plot.right() + 8.0, plot.bottom())));
        if cb - ca > 1.0 {
            cp.rect_filled(Rect::from_min_max(pos2(ca, plot.top()), pos2(cb, plot.bottom())), 0.0, a(AMBER, 12));
        }
        for (x, l) in [(ca, "A"), (cb, "B")] {
            cp.add(Shape::dashed_line(&[pos2(x, ruler.top() + 14.0), pos2(x, plot.bottom())], Stroke::new(1.0_f32, a(AMBER, 150)), 3.0, 3.0));
            let b = Rect::from_center_size(pos2(x, ruler.top() + 8.0), vec2(14.0, 14.0));
            cp.rect_filled(b, rr(3.0), AMBER);
            txt(&cp, b.center(), Align2::CENTER_CENTER, l, 10.0, Color32::from_rgb(0x1A, 0x0D, 0x02));
        }
        let dl = format!("Δ {:.1} ms", (sel_end - selp.t_send) * 1000.0);
        if cb - ca > 60.0 {
            num(&cp, pos2((ca + cb) / 2.0, ruler.bottom() - 6.0), Align2::CENTER_CENTER, dl, 9.5, AMBER);
        } else if cb + 90.0 > plot.right() {
            num(&cp, pos2(ca - 8.0, plot.top() + 10.0), Align2::RIGHT_CENTER, dl, 9.5, AMBER);
        } else {
            num(&cp, pos2(cb + 10.0, plot.top() + 10.0), Align2::LEFT_CENTER, dl, 9.5, AMBER);
        }
        // packets
        let pp = p.with_clip_rect(plot.expand2(vec2(0.0, 4.0)));
        let ptr = ui.input(|i| i.pointer.hover_pos());
        let in_plot = ptr.map_or(false, |q| plot.contains(q));
        let mut best: Option<(usize, f32)> = None;
        let vis: Vec<usize> = (0..self.d.pk.len()).filter(|&i| { let k = &self.d.pk[i]; k.t_send <= x1.min(now + 0.001) && k.t_arr >= x0 - 0.05 }).collect();
        let ylane = |k: &Pkt, f: f64| -> f32 {
            if k.kind == Kind::Data { ys + (yr - ys) * f as f32 } else { yr - (yr - ys) * (1.0 - f as f32 * 0.0) * 0.0 - (yr - ys) * f as f32 * 0.0 }
        };
        let _ = ylane;
        let yat = |k: &Pkt, frac: f64| -> f32 {
            // frac is lane-space (0 sender .. 1 receiver)
            let _ = k;
            ys + (yr - ys) * frac as f32
        };
        for &i in &vis {
            let k = &self.d.pk[i];
            let (t_end, f_end, f_start) = lane_geom(k);
            let tt = t_end.min(now);
            let span_t = (t_end - k.t_send).max(1e-6);
            let f_here = f_start + (f_end - f_start) * ((tt - k.t_send) / span_t);
            let p0 = pos2(ax.px(k.t_send), yat(k, f_start));
            let p1 = pos2(ax.px(tt), yat(k, f_here));
            let cl = class(k);
            let col = CLS_COL[cl];
            let sel = i == self.sel;
            if in_plot {
                let q = ptr.unwrap();
                let d = seg_dist(q, p0, p1);
                if d < 7.0 && best.map_or(true, |(_, bd)| d < bd) {
                    best = Some((i, d));
                }
            }
            if sel {
                pp.line_segment([p0, p1], Stroke::new(8.0_f32, a(col, 38)));
            }
            let w: f32 = if sel { 2.6 } else if k.kind == Kind::Data { 1.6 } else { 0.9 };
            let alpha = if sel { 255 } else if k.kind == Kind::Data { 215 } else { 90 };
            pp.line_segment([p0, p1], Stroke::new(w, a(if cl == 0 && k.kind == Kind::Data { DATA } else { col }, alpha)));
            if k.retx > 0 && k.kind == Kind::Data {
                pp.circle_stroke(p0, 3.6, Stroke::new(1.4_f32, RETX));
            }
            if t_end <= now {
                match cl {
                    3 => glyph(&pp, p1, 3, LOST, 4.0),
                    4 => glyph(&pp, p1, 4, CRC, 3.6),
                    _ => {
                        if k.kind == Kind::Data {
                            pp.circle_filled(p1, if sel { 3.4 } else { 2.2 }, col);
                        } else {
                            pp.circle_stroke(p1, if sel { 3.4 } else { 2.2 }, Stroke::new(1.2_f32, col));
                        }
                    }
                }
            } else {
                pp.circle_filled(p1, 2.8, HI);
            }
        }
        // lane ticks
        for k in self.d.pk.iter().filter(|k| k.kind == Kind::Data && k.t_send >= x0 && k.t_send <= now) {
            let x = ax.px(k.t_send);
            p.line_segment([pos2(x, ys), pos2(x, ys - 6.0)], Stroke::new(1.5_f32, a(CLS_COL[if k.retx > 0 { 2 } else { 0 }], 220)));
        }
        for k in self.d.pk.iter().filter(|k| k.kind == Kind::Data && !k.lost && k.t_arr >= x0 && k.t_arr <= now) {
            let x = ax.px(k.t_arr);
            p.line_segment([pos2(x, yr), pos2(x, yr + 6.0)], Stroke::new(1.5_f32, a(if k.crc_fail { CRC } else { DATA }, 200)));
        }
        // playhead + hover
        let nx = ax.px(now);
        p.line_segment([pos2(nx, ruler.top() + 16.0), pos2(nx, plot.bottom())], Stroke::new(1.0_f32, a(HI, 70)));
        p.add(Shape::convex_polygon(vec![pos2(nx - 5.0, ruler.bottom() - 8.0), pos2(nx + 5.0, ruler.bottom() - 8.0), pos2(nx, ruler.bottom() - 1.0)], HI, Stroke::NONE));
        if let (true, Some(q)) = (in_plot, ptr) {
            let t = ax.tx(q.x);
            self.hov_next = Some(t);
            p.line_segment([pos2(q.x, ruler.bottom()), pos2(q.x, plot.bottom())], Stroke::new(1.0_f32, a(TEXT, 50)));
            let lr = Rect::from_center_size(pos2(q.x, ruler.top() + 7.0), vec2(52.0, 14.0));
            p.rect_filled(lr, rr(3.0), Color32::from_rgb(0x26, 0x30, 0x3F));
            num(&p, lr.center(), Align2::CENTER_CENTER, format!("{t:.3}"), 9.5, HI);
            if let Some((i, _)) = best {
                ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
                if ui.input(|i| i.pointer.primary_clicked()) {
                    self.sel = i;
                }
            }
        }

        // ── in-flight lane ─────────────────────────────────────────────────────────────────────
        panel(&p, ln);
        caps(&p, ln.left_top() + vec2(S4, 18.0), Align2::LEFT_CENTER, "IN FLIGHT  VS  WINDOW", 10.0, DIM, 1.8);
        let lmax = nice_max(mx(&self.d.inflight).max(self.t_cfg.window_size as f64) * 1.1);
        let la = Axes { r: Rect::from_min_max(pos2(ruler.left(), ln.top() + 36.0), pos2(ruler.right(), ln.bottom() - S3 - 10.0)), x0, x1, y0: 0.0, y1: lmax };
        ygrid(&p, &la, &[0.0, lmax / 2.0, lmax], &|v| format!("{v:.0}"));
        let fl: Vec<(f64, f64)> = self.d.series(&self.d.inflight, now).into_iter().filter(|q| q.0 >= x0 - 0.2).collect();
        let fs = step_pts(&fl);
        area(&p, &la, &fs, DATA, 110);
        polyline(&p, &la, &fs, DATA, 1.5);
        let lim = self.t_cfg.window_size.max(1) as f64;
        p.add(Shape::dashed_line(&[la.pt(x0, lim), la.pt(x1, lim)], Stroke::new(1.4_f32, AMBER), 6.0, 4.0));
        txt(&p, pos2(la.r.right() - 4.0, la.py(lim) - 8.0), Align2::RIGHT_CENTER, format!("LIMIT {lim:.0}"), 9.5, AMBER);
        let cw: Vec<(f64, f64)> = (0..=self.d.at(now)).filter(|&i| self.d.t[i] >= x0 - 0.05).map(|i| (self.d.t[i], self.d.cwnd[i].min(lmax))).collect();
        if self.t_cfg.congestion_control_enabled {
            polyline(&p, &la, &step_pts(&cw), ACK, 1.4);
        }
        for k in self.d.pk.iter().filter(|k| k.kind == Kind::Data && (k.lost || k.crc_fail) && k.t_send >= x0 && k.t_send <= now) {
            glyph(&p, pos2(la.px(k.t_send), la.r.bottom() + 8.0), if k.lost { 3 } else { 4 }, if k.lost { LOST } else { CRC }, 3.4);
        }
        p.line_segment([pos2(la.px(now), la.r.top()), pos2(la.px(now), la.r.bottom())], Stroke::new(1.0_f32, a(HI, 70)));

        // ── window strip ───────────────────────────────────────────────────────────────────────
        panel(&p, st);
        caps(&p, st.left_top() + vec2(S4, 18.0), Align2::LEFT_CENTER, "SENDER WINDOW", 10.0, DIM, 1.8);
        let base = self.d.seg.iter().position(|s| s.done > now).unwrap_or(nseg) as i32;
        let next = self.d.seg.iter().position(|s| s.first_send > now).unwrap_or(nseg) as i32;
        num(&p, st.right_top() + vec2(-S4, 18.0), Align2::RIGHT_CENTER, format!("base {base}   next {next}   win {lim:.0}"), 10.5, DIM);
        let cw_ = 26.0;
        let cells = ((st.width() - gut - S4 - S2) / cw_).floor() as i32;
        let sx = st.left() + gut;
        for i in 0..cells {
            let seq = base - 4 + i;
            let rc = Rect::from_min_size(pos2(sx + i as f32 * cw_, st.top() + 40.0), vec2(cw_ - 3.0, 26.0));
            if seq < 0 || seq >= nseg as i32 {
                continue;
            }
            let s = &self.d.seg[seq as usize];
            let in_win = seq >= base && seq < base + lim as i32;
            if s.done <= now {
                p.rect_filled(rc, rr(2.0), a(DATA, 70));
            } else if s.first_send <= now {
                let retx = s.retx_times.iter().any(|&t| t <= now);
                p.rect_filled(rc, rr(2.0), a(if retx { RETX } else { DATA }, 215));
                if retx {
                    p.circle_stroke(rc.center(), 3.0, Stroke::new(1.3_f32, Color32::from_rgb(0x20, 0x16, 0x02)));
                }
            } else if in_win {
                p.rect_stroke(rc, rr(2.0), Stroke::new(1.0_f32, LINE2));
            } else {
                p.rect_filled(rc, rr(2.0), Color32::from_rgb(0x0B, 0x0F, 0x14));
            }
            if i % 4 == 0 && cw_ > 14.0 {
                num(&p, pos2(rc.left() + 1.0, rc.bottom() + 11.0), Align2::LEFT_CENTER, seq, 8.5, MUTE);
            }
        }
        // window bracket
        let bx0 = sx + 4.0 * cw_;
        let bx1 = bx0 + lim as f32 * cw_ - 3.0;
        let by = st.top() + 34.0;
        p.add(Shape::line(vec![pos2(bx0, by + 4.0), pos2(bx0, by), pos2(bx1, by), pos2(bx1, by + 4.0)], Stroke::new(1.5_f32, AMBER)));
        caps(&p, st.left_top() + vec2(S4, 52.0), Align2::LEFT_CENTER, "SEQ", 9.0, MUTE, 1.4);
    }

    // ═══════════════════════════════════════════════════════════════ TRANSFER ═════════════════
    pub fn transfer(&mut self, ui: &mut Ui, r: Rect) {
        let p = ui.painter().clone();
        let now = self.now;
        let lw = 340.0;
        let left = Rect::from_min_size(r.min, vec2(lw, r.height()));
        let right = Rect::from_min_max(pos2(left.right() + S3, r.top()), r.max);

        // queue
        panel(&p, left);
        caps(&p, left.left_top() + vec2(S4, 20.0), Align2::LEFT_CENTER, "OUTBOUND QUEUE", 10.0, DIM, 1.8);
        num(&p, left.right_top() + vec2(-S4, 20.0), Align2::RIGHT_CENTER, "1 segment = 1 KiB", 9.5, MUTE);
        let nseg = self.d.nseg;
        let acked = (self.engine.stats.segments_acked as usize).max(self.d.acked_segments(now)).min(nseg);
        let samples = ["samples/sample_text.txt", "samples/sample_binary.bin", "samples/sample_telemetry.json"];
        for (i, path_str) in samples.iter().enumerate() {
            let pth = PathBuf::from(path_str);
            let exists = pth.exists();
            let size = std::fs::metadata(&pth).map_or(0, |m| m.len());
            let cr = Rect::from_min_size(left.min + vec2(S3, 44.0 + i as f32 * 84.0), vec2(lw - 2.0 * S3, 76.0));
            let resp = hit(ui, cr, ("file", i));
            if resp.clicked() && exists {
                self.selected_file = Some(pth.clone());
            }
            let on = self.selected_file.as_ref() == Some(&pth);
            p.rect_filled(cr, rr(4.0), if on { a(AMBER, 22) } else if resp.hovered() { HOVER } else { RAISE });
            if on {
                p.rect_filled(Rect::from_min_size(cr.min, vec2(3.0, cr.height())), rr(1.5), AMBER);
            }
            let ext = pth.extension().map_or(String::new(), |e| e.to_string_lossy().to_uppercase());
            let name = pth.file_name().map_or(String::new(), |n| n.to_string_lossy().into_owned());
            let ic = Rect::from_min_size(cr.min + vec2(S3 + 2.0, 14.0), vec2(36.0, 36.0));
            p.rect_filled(ic, rr(4.0), Color32::from_rgb(0x0B, 0x0F, 0x14));
            caps(&p, ic.center(), Align2::CENTER_CENTER, &ext, 8.5, DIM, 0.8);
            txt(&p, cr.min + vec2(64.0, 22.0), Align2::LEFT_CENTER, &name, 13.0, if on { HI } else { TEXT });
            let kib = if size >= 1024 * 1024 { format!("{:.0} MiB", size as f64 / 1_048_576.0) } else { format!("{} KiB", (size as f64 / 1024.0).ceil()) };
            num(&p, cr.right_top() + vec2(-S3, 22.0), Align2::RIGHT_CENTER, kib, 10.0, MUTE);
            let segs = size.div_ceil(1024);
            let st = &self.engine.stats;
            let status = if !exists { "not found" } else if on && self.engine.running { "transferring" } else if on && st.integrity_verified { "verified" } else { "queued" };
            let scol = if !exists { LOST } else if on && self.engine.running { AMBER } else if on && st.integrity_verified { ACK } else { DIM };
            num(&p, cr.min + vec2(64.0, 42.0), Align2::LEFT_CENTER, format!("{segs} segments  ·  {status}"), 10.0, scol);
            let bar = Rect::from_min_size(cr.min + vec2(64.0, 58.0), vec2(cr.width() - 64.0 - S3, 4.0));
            p.rect_filled(bar, rr(2.0), Color32::from_rgb(0x0B, 0x0F, 0x14));
            if on && nseg > 0 {
                p.rect_filled(Rect::from_min_size(bar.min, vec2(bar.width() * (acked as f32 / nseg as f32).clamp(0.0, 1.0), 4.0)), rr(2.0), AMBER);
            }
        }
        let by = left.top() + 44.0 + 3.0 * 84.0 + S2;
        let bw = (lw - 2.0 * S3 - S2) / 2.0;
        let can = self.selected_file.as_ref().is_some_and(|f| f.exists());
        if button(ui, Rect::from_min_size(pos2(left.left() + S3, by), vec2(bw, 40.0)), "START TRANSFER", true, can && !self.engine.running).clicked() {
            self.start();
        }
        if button(ui, Rect::from_min_size(pos2(left.left() + S3 + bw + S2, by), vec2(bw, 40.0)), "ABORT", false, self.engine.running).clicked() {
            self.engine.abort();
        }
        let mut on = self.pfv1;
        toggle(ui, Rect::from_min_size(pos2(left.left() + S3, by + 48.0), vec2(lw - 2.0 * S3, 22.0)), "PFv1 reliability", if on { "on" } else { "plain UDP" }, &mut on, "pfv1");
        if !self.engine.running {
            self.pfv1 = on;
        }
        let pr = Rect::from_min_size(pos2(left.left() + S3, by + 80.0), vec2(lw - 2.0 * S3 - 76.0, 34.0));
        p.rect_filled(pr, rr(4.0), Color32::from_rgb(0x0A, 0x0D, 0x12));
        caps(&p, pr.left_center() + vec2(S3, 0.0), Align2::LEFT_CENTER, "PATH", 9.0, MUTE, 1.4);
        ui.put(
            Rect::from_min_size(pr.left_top() + vec2(54.0, 5.0), vec2(pr.width() - 62.0, 24.0)),
            TextEdit::singleline(&mut self.custom_path).frame(false).font(mono(10.0)).hint_text("custom file…"),
        );
        if button(ui, Rect::from_min_size(pr.right_top() + vec2(S2, 0.0), vec2(68.0, 34.0)), "SELECT", false, true).clicked() && !self.custom_path.trim().is_empty() {
            self.selected_file = Some(PathBuf::from(self.custom_path.trim()));
        }
        let fy = pr.bottom() + S3;
        caps(&p, pos2(left.left() + S4, fy + 12.0), Align2::LEFT_CENTER, "EVENT LOG", 10.0, DIM, 1.8);
        let mut y = fy + 36.0;
        let ev: Vec<&Pkt> = self.d.pk.iter().filter(|k| k.t_send <= now && k.kind == Kind::Data && (k.lost || k.crc_fail || k.retx > 0)).collect();
        for k in ev.iter().rev() {
            if y + 14.0 > left.bottom() - S3 {
                break;
            }
            let c = class(k);
            glyph(&p, pos2(left.left() + S4 + 6.0, y), c, CLS_COL[c], 4.2);
            num(&p, pos2(left.left() + S4 + 22.0, y), Align2::LEFT_CENTER, format!("{:.3}", k.t_send), 10.5, MUTE);
            let msg = if k.lost { format!("seg {} lost in transit", k.seq) } else if k.crc_fail { format!("seg {} crc32 mismatch", k.seq) } else { format!("seg {} retransmit #{}", k.seq, k.retx) };
            txt(&p, pos2(left.left() + S4 + 82.0, y), Align2::LEFT_CENTER, msg, 11.5, if k.lost { LOST } else { TEXT });
            y += 22.0;
        }

        // KPI strip
        let kh = 132.0;
        let kp = Rect::from_min_size(right.min, vec2(right.width(), kh));
        panel(&p, kp);
        let gp = self.d.series(&self.d.goodput, now);
        let gv: Vec<f64> = gp.iter().map(|x| x.1).collect();
        let pstep = (now / 60.0).max(0.2);
        let prog: Vec<f64> = (0..=(now / pstep) as usize).map(|i| self.d.acked_segments(i as f64 * pstep) as f64).collect();
        let rv: Vec<f64> = self.d.series(&self.d.retx_rate, now).iter().map(|x| x.1).collect();
        let cur = self.d.goodput[self.d.at(now)];
        let sent = self.d.sent_until(now);
        let rtx = self.d.pk.iter().filter(|k| k.kind == Kind::Data && k.retx > 0 && k.t_send <= now).count();
        let pct = acked as f64 / nseg as f64 * 100.0;
        let eta = if pct > 1.0 { now * (100.0 - pct) / pct } else { 0.0 };
        let mut cells: [(&str, String, &str, String, Option<(&Vec<f64>, f64, Color32)>); 6] = [
            ("PROGRESS", format!("{pct:.1}"), "%", format!("{acked} / {nseg} segments"), Some((&prog, nseg as f64, AMBER))),
            ("GOODPUT", format!("{cur:.0}"), "kbit/s", format!("peak {:.0}", gv.iter().cloned().fold(0.0, f64::max)), Some((&gv, nice_max(mx(&gv)), DATA))),
            ("ELAPSED", format!("{now:.2}"), "s", "session clock".into(), None),
            ("SENT", format!("{sent}"), "pkts", format!("{} data · {} ack", self.d.pk.iter().filter(|k| k.kind == Kind::Data && k.t_send <= now).count(), self.d.pk.iter().filter(|k| k.kind == Kind::Ack && k.t_send <= now).count()), None),
            ("RETRANSMITS", format!("{rtx}"), "pkts", format!("{:.1}% of data", rtx as f64 / sent.max(1) as f64 * 100.0), Some((&rv, nice_max(mx(&rv)), RETX))),
            ("ETA", format!("{eta:.1}"), "s", "at current rate".into(), None),
        ];
        // plain UDP has no packet events or acks, so these come from the run's own counters
        if let Some(u) = self.engine.udp.as_ref().filter(|_| self.engine.udp_run) {
            let (total, sent, ok) = (u.map.len(), self.engine.stats.packets_sent as usize, u.intact());
            let pct = sent as f64 / total.max(1) as f64 * 100.0;
            let rate = if u.secs > 0.0 { ok as f64 * 8.192 / u.secs } else { 0.0 };
            let eta = if self.engine.running && pct > 1.0 { now * (100.0 - pct) / pct } else { 0.0 };
            cells = [
                ("SENT OFF", format!("{pct:.1}"), "%", format!("{sent} / {total} chunks"), None),
                ("GOODPUT", format!("{rate:.0}"), "kbit/s", "intact data only".into(), None),
                ("ELAPSED", format!("{now:.2}"), "s", "session clock".into(), None),
                ("SENT", format!("{sent}"), "pkts", "no acks in plain UDP".into(), None),
                ("ARRIVED INTACT", format!("{ok}"), "pkts", "no retransmits".into(), None),
                ("ETA", format!("{eta:.1}"), "s", "at current rate".into(), None),
            ];
        }
        let cw = kp.width() / 6.0;
        for (i, (l, v, u, sub, sp)) in cells.iter().enumerate() {
            let c0 = kp.left() + i as f32 * cw + S4;
            caps(&p, pos2(c0, kp.top() + 20.0), Align2::LEFT_CENTER, l, 9.0, MUTE, 1.6);
            let t = num(&p, pos2(c0, kp.top() + 50.0), Align2::LEFT_CENTER, v, 26.0, HI);
            txt(&p, pos2(t.right() + 5.0, kp.top() + 55.0), Align2::LEFT_CENTER, u, 11.0, DIM);
            num(&p, pos2(c0, kp.top() + 78.0), Align2::LEFT_CENTER, sub, 9.5, DIM);
            if let Some((vals, ymax, col)) = sp {
                sparkline(&p, Rect::from_min_size(pos2(c0, kp.top() + 92.0), vec2(cw - 2.0 * S4 - 6.0, 28.0)), vals, *col, *ymax);
            }
            if i > 0 {
                p.line_segment([pos2(kp.left() + i as f32 * cw, kp.top() + 18.0), pos2(kp.left() + i as f32 * cw, kp.bottom() - 18.0)], Stroke::new(1.0_f32, LINE));
            }
        }

        // segment map
        let bottom_h = 190.0;
        let sm = Rect::from_min_max(pos2(right.left(), kp.bottom() + S3), pos2(right.right(), right.bottom() - bottom_h - S3));
        panel(&p, sm);
        let picked = self.selected_file.as_deref().map(crate::engine::file_name);
        if self.engine.udp.as_ref().is_some_and(|u| Some(&u.name) == picked.as_ref()) {
            self.compare(&p, sm);
        } else {
        caps(&p, sm.left_top() + vec2(S4, 20.0), Align2::LEFT_CENTER, "SEGMENT MAP", 10.0, DIM, 1.8);
        let gap = 3.0;
        let (avail_w, avail_h) = (sm.width() - 2.0 * S4, sm.height() - 44.0 - 44.0);
        let mut cs = 11.0_f32;
        for c in (11..=44).rev() {
            let c = c as f32;
            let cols = (avail_w / (c + gap)).floor();
            let rows = (nseg as f32 / cols).ceil();
            if rows * (c + gap) <= avail_h {
                cs = c;
                break;
            }
        }
        let cols = ((avail_w) / (cs + gap)).floor() as usize;
        let origin = sm.min + vec2(S4, 44.0);
        let ptr = ui.input(|i| i.pointer.hover_pos());
        let mut hov_seg = None;
        for i in 0..nseg {
            let s = &self.d.seg[i];
            let rc = Rect::from_min_size(origin + vec2((i % cols) as f32 * (cs + gap), (i / cols) as f32 * (cs + gap)), vec2(cs, cs));
            if rc.bottom() > sm.bottom() - 40.0 {
                break;
            }
            let rn = s.retx_times.iter().filter(|&&t| t <= now).count();
            let (col, filled) = if s.done <= now {
                (a(DATA, if rn > 0 { 200 } else { 120 }), true)
            } else if rn >= 2 {
                (LOST, true)
            } else if rn == 1 && s.first_send <= now {
                (RETX, true)
            } else if s.first_send <= now {
                (HI, true)
            } else {
                (Color32::from_rgb(0x16, 0x1D, 0x27), true)
            };
            if filled {
                p.rect_filled(rc, rr(2.0), col);
            }
            if rn > 0 && s.done <= now {
                p.circle_filled(rc.center(), 1.8, Color32::from_rgb(0x07, 0x09, 0x0D));
            }
            if ptr.map_or(false, |q| rc.expand(1.5).contains(q)) {
                hov_seg = Some(i);
                p.rect_stroke(rc.expand(1.5), rr(3.0), Stroke::new(1.5_f32, AMBER));
            }
        }
        let ly = sm.bottom() - 20.0;
        let mut lx = sm.left() + S4;
        for (c, l) in [(Color32::from_rgb(0x16, 0x1D, 0x27), "pending"), (HI, "in flight"), (a(DATA, 120), "acked"), (RETX, "needs retx"), (LOST, "≥ 2 retx")] {
            p.rect_filled(Rect::from_center_size(pos2(lx + 5.0, ly), vec2(10.0, 10.0)), rr(2.0), c);
            let t = txt(&p, pos2(lx + 16.0, ly), Align2::LEFT_CENTER, l, 11.0, DIM);
            lx = t.right() + S6;
        }
        p.circle_filled(pos2(lx + 5.0, ly), 2.0, DIM);
        txt(&p, pos2(lx + 16.0, ly), Align2::LEFT_CENTER, "recovered after retx", 11.0, DIM);
        if let (Some(i), Some(q)) = (hov_seg, ptr) {
            let s = &self.d.seg[i];
            let rn = s.retx_times.iter().filter(|&&t| t <= now).count();
            tip(&p, q, sm, &format!("segment {i}"), &[(DATA, "first sent".into(), if s.first_send <= now { format!("{:.3} s", s.first_send) } else { "—".into() }), (RETX, "retransmits".into(), rn.to_string()), (ACK, "acked".into(), if s.done <= now { format!("{:.3} s", s.done) } else { "—".into() })]);
        }

        }

        // bottom: throughput + integrity
        let by0 = sm.bottom() + S3;
        let iw = 340.0;
        let tp = Rect::from_min_max(pos2(right.left(), by0), pos2(right.right() - iw - S3, right.bottom()));
        let ip = Rect::from_min_max(pos2(right.right() - iw, by0), right.max);
        panel(&p, tp);
        caps(&p, tp.left_top() + vec2(S4, 20.0), Align2::LEFT_CENTER, "GOODPUT", 10.0, DIM, 1.8);
        num(&p, tp.right_top() + vec2(-S4, 20.0), Align2::RIGHT_CENTER, format!("{cur:.0} kbit/s"), 11.0, DATA);
        let ta = Axes { r: Rect::from_min_max(tp.min + vec2(56.0, 40.0), tp.max - vec2(S4, 28.0)), x0: 0.0, x1: self.d.tmax, y0: 0.0, y1: nice_max(mx(&gp.iter().map(|q| q.1).collect::<Vec<_>>())) };
        let gm = ta.y1;
        ygrid(&p, &ta, &[0.0, gm / 3.0, gm * 2.0 / 3.0, gm], &|v| format!("{v:.0}"));
        let xt: Vec<f64> = (0..=4).map(|k| self.d.tmax * k as f64 / 4.0).collect();
        xgrid(&p, &ta, &xt, &|v| format!("{v:.1}s"), true);
        area(&p, &ta, &gp, DATA, 110);
        polyline(&p, &ta, &gp, DATA, 1.6);
        p.line_segment([pos2(ta.px(now), ta.r.top()), pos2(ta.px(now), ta.r.bottom())], Stroke::new(1.0_f32, a(AMBER, 140)));

        panel(&p, ip);
        caps(&p, ip.left_top() + vec2(S4, 20.0), Align2::LEFT_CENTER, "INTEGRITY", 10.0, DIM, 1.8);
        let st = &self.engine.stats;
        let rows: [(&str, String, Color32, bool); 4] = [
            ("segments verified", format!("{} / {}", st.segments_acked, nseg), ACK, st.segments_total > 0 && st.segments_acked >= st.segments_total),
            ("crc32 failures", format!("{}  (retransmitted)", st.crc_failures), CRC, true),
            ("duplicate segments", st.duplicates.to_string(), TEXT, true),
            ("reassembled sha256", if st.integrity_verified { format!("{}  ✓", st.sha256_actual.get(..16).unwrap_or(&st.sha256_actual)) } else if self.engine.running { "pending…".into() } else { "—".into() }, DIM, st.integrity_verified),
        ];
        for (i, (k, v, c, ok)) in rows.iter().enumerate() {
            let y = ip.top() + 54.0 + i as f32 * 28.0;
            p.circle_filled(pos2(ip.left() + S4 + 4.0, y), 3.5, if *ok { ACK } else { MUTE });
            txt(&p, pos2(ip.left() + S4 + 18.0, y), Align2::LEFT_CENTER, k, 12.0, DIM);
            num(&p, pos2(ip.right() - S4, y), Align2::RIGHT_CENTER, v, 11.5, *c);
        }
        if let Some(err) = &self.engine.last_error {
            txt(&p, pos2(ip.left() + S4, ip.bottom() - 18.0), Align2::LEFT_CENTER, format!("error: {err}"), 11.0, LOST);
        }
    }

    /// Plain UDP and PFv1 runs of the same file, side by side.
    fn compare(&self, p: &Painter, r: Rect) {
        let udp = self.engine.udp.clone().unwrap_or_default();
        // while PFv1 is still sending, fill its map from the acks (segment 0 is the file header)
        let live = self.engine.running && !self.engine.udp_run;
        let pfv1 = if live {
            let map = self.d.seg.iter().skip(1).map(|s| u8::from(s.done <= self.now)).collect();
            Some(crate::engine::RunResult { name: udp.name.clone(), map, resends: self.engine.stats.retransmissions, secs: self.now, net: String::new(), done: false })
        } else {
            self.engine.pfv1.clone().filter(|x| x.name == udp.name)
        };
        let w = (r.width() - 3.0 * S4) / 2.0;
        for (i, (title, run)) in [("PLAIN UDP", Some(udp)), ("UDP + PFv1", pfv1)].into_iter().enumerate() {
            let c = Rect::from_min_size(r.min + vec2(S4 + i as f32 * (w + S4), 10.0), vec2(w, r.height() - 20.0));
            caps(p, c.left_top() + vec2(0.0, 10.0), Align2::LEFT_CENTER, title, 11.0, HI, 1.8);
            let Some(run) = run else {
                txt(p, c.center(), Align2::CENTER_CENTER, "Turn PFv1 on and press START TRANSFER", 13.0, DIM);
                continue;
            };
            num(p, c.right_top() + vec2(0.0, 10.0), Align2::RIGHT_CENTER, &run.net, 10.0, MUTE);
            let (n, ok) = (run.map.len(), run.intact());
            let (verdict, col) = if !run.done {
                ("sending…", AMBER)
            } else if ok == n {
                ("FILE INTACT", ACK)
            } else {
                ("FILE BROKEN", LOST)
            };
            txt(p, c.left_top() + vec2(0.0, 36.0), Align2::LEFT_CENTER, verdict, 18.0, col);
            num(p, c.left_top() + vec2(0.0, 62.0), Align2::LEFT_CENTER, format!("{ok} / {n} chunks intact  ·  {} resends  ·  {:.2} s", run.resends, run.secs), 11.0, TEXT);
            // one square per chunk, shrunk until the whole file fits
            let area = Rect::from_min_max(c.min + vec2(0.0, 80.0), c.max);
            let cell = (area.width() * area.height() / n.max(1) as f32).sqrt().clamp(2.0, 18.0);
            let mut cell = cell;
            while cell > 2.0 && (n as f32 / (area.width() / cell).floor()).ceil() * cell > area.height() {
                cell -= 0.5;
            }
            let cols = ((area.width() / cell).floor() as usize).max(1);
            for (k, state) in run.map.iter().enumerate() {
                let q = Rect::from_min_size(area.min + vec2((k % cols) as f32 * cell, (k / cols) as f32 * cell), vec2(cell - 1.0, cell - 1.0));
                if q.bottom() > area.bottom() {
                    break;
                }
                let fill = match state {
                    1 => DATA,
                    2 => CRC,
                    _ if run.done => LOST,
                    _ => Color32::from_rgb(0x16, 0x1D, 0x27),
                };
                p.rect_filled(q, 1.0, fill);
            }
        }
    }

    // ═══════════════════════════════════════════════════════════════ PACKETS ══════════════════
    pub fn packets(&mut self, ui: &mut Ui, r: Rect) {
        let p = ui.painter().clone();
        let now = self.now;
        let iw = 356.0;
        let main = Rect::from_min_max(r.min, pos2(r.right() - iw - S3, r.bottom()));
        self.inspector(ui, Rect::from_min_max(pos2(r.right() - iw, r.top()), r.max));

        // filter bar
        let fb = Rect::from_min_size(main.min, vec2(main.width(), 52.0));
        panel(&p, fb);
        let sr = Rect::from_min_size(fb.min + vec2(S3, 10.0), vec2(300.0, 32.0));
        p.rect_filled(sr, rr(4.0), Color32::from_rgb(0x0A, 0x0D, 0x12));
        caps(&p, sr.left_center() + vec2(S3, 0.0), Align2::LEFT_CENTER, "FILTER", 9.0, MUTE, 1.4);
        ui.put(
            Rect::from_min_size(sr.min + vec2(62.0, 4.0), vec2(sr.width() - 70.0, 24.0)),
            TextEdit::singleline(&mut self.search).frame(false).font(mono(10.5)).hint_text("type: data | ack | retx"),
        );
        let counts = [
            self.d.pk.iter().filter(|k| k.t_send <= now).count(),
            self.d.pk.iter().filter(|k| k.t_send <= now && k.kind == Kind::Data).count(),
            self.d.pk.iter().filter(|k| k.t_send <= now && k.kind == Kind::Ack).count(),
            self.d.pk.iter().filter(|k| k.t_send <= now && k.retx > 0).count(),
            self.d.pk.iter().filter(|k| k.t_send <= now && k.lost).count(),
            self.d.pk.iter().filter(|k| k.t_send <= now && k.crc_fail).count(),
        ];
        let names = ["ALL", "DATA", "ACK", "RETX", "LOST", "CRC"];
        let mut x = sr.right() + S4;
        for (i, n) in names.iter().enumerate() {
            let (resp, w) = chip(ui, pos2(x, fb.top() + 15.0), 22.0, &format!("{n}  {}", counts[i]), self.filt == i);
            if resp.clicked() {
                self.filt = i;
                self.scroll = 0.0;
            }
            x += w + 6.0;
        }
        let sh = Rect::from_min_max(pos2(main.left(), fb.bottom() + S3), main.max);
        panel(&p, sh);
        // columns
        let cx = [S4 + 8.0, 62.0, 132.0, 206.0, 258.0, 312.0, 360.0, 424.0, 540.0];
        let heads = ["NO.", "TIME  s", "TYPE", "SEQ", "ACK", "LEN", "FLAGS", "DELAY  ms", "INFO"];
        let hh = 34.0;
        p.rect_filled(Rect::from_min_size(sh.min, vec2(sh.width(), hh)), Rounding { nw: 5.0, ne: 5.0, sw: 0.0, se: 0.0 }, HEAD);
        for (i, h) in heads.iter().enumerate() {
            caps(&p, pos2(sh.left() + cx[i], sh.top() + hh / 2.0), Align2::LEFT_CENTER, h, 9.0, DIM, 1.4);
        }
        let q = self.search.to_lowercase();
        let q = q.strip_prefix("type:").map_or(q.clone(), |x| x.trim().to_string());
        let rows: Vec<usize> = (0..self.d.pk.len())
            .filter(|&i| {
                let k = &self.d.pk[i];
                k.t_send <= now
                    && (q.is_empty()
                        || q.split('|').any(|t| {
                            let t = t.trim();
                            !t.is_empty() && (k.ptype.to_lowercase().contains(t) || k.seq.to_string() == t || self.engine.packets.get(k.src).is_some_and(|e| e.info.to_lowercase().contains(t)))
                        }))
                    && match self.filt {
                        1 => k.kind == Kind::Data,
                        2 => k.kind == Kind::Ack,
                        3 => k.retx > 0,
                        4 => k.lost,
                        5 => k.crc_fail,
                        _ => true,
                    }
            })
            .collect();
        let rh = 27.0;
        let body = Rect::from_min_max(sh.min + vec2(0.0, hh), sh.max - vec2(0.0, 4.0));
        let vis = (body.height() / rh).floor() as usize;
        let sc = ui.input(|i| i.pointer.hover_pos()).map_or(false, |q| body.contains(q));
        if sc {
            let dy = ui.input(|i| i.smooth_scroll_delta.y);
            self.scroll = (self.scroll + dy / rh).clamp(0.0, rows.len().saturating_sub(vis) as f32);
        }
        let end = rows.len().saturating_sub(self.scroll as usize);
        let start = end.saturating_sub(vis);
        let pp = p.with_clip_rect(body);
        let ptr = ui.input(|i| i.pointer.hover_pos());
        for (ri, &pi) in rows[start..end].iter().enumerate() {
            let k = self.d.pk[pi].clone();
            let y = body.top() + ri as f32 * rh;
            let rc = Rect::from_min_size(pos2(sh.left() + 4.0, y), vec2(sh.width() - 8.0, rh));
            let hov = ptr.map_or(false, |q| rc.contains(q)) && body.contains(ptr.unwrap());
            let sel = pi == self.sel;
            if sel {
                pp.rect_filled(rc, rr(3.0), a(AMBER, 26));
                pp.rect_filled(Rect::from_min_size(rc.min, vec2(3.0, rh)), rr(1.5), AMBER);
            } else if hov {
                pp.rect_filled(rc, rr(3.0), RAISE);
            }
            if hov && ui.input(|i| i.pointer.primary_clicked()) {
                self.sel = pi;
            }
            let cl = class(&k);
            let col = CLS_COL[cl];
            let cy = y + rh / 2.0;
            let dim = if cl == 1 { DIM } else { TEXT };
            num(&pp, pos2(sh.left() + cx[0], cy), Align2::LEFT_CENTER, k.no, 11.0, MUTE);
            num(&pp, pos2(sh.left() + cx[1], cy), Align2::LEFT_CENTER, format!("{:.4}", k.t_send), 11.0, dim);
            glyph(&pp, pos2(sh.left() + cx[2] + 6.0, cy), cl, col, 4.6);
            caps(&pp, pos2(sh.left() + cx[2] + 20.0, cy), Align2::LEFT_CENTER, if k.ptype != "DATA" && k.ptype != "ACK" { k.ptype } else { CLS_NAME[cl] }, 9.5, col, 1.2);
            num(&pp, pos2(sh.left() + cx[3], cy), Align2::LEFT_CENTER, if k.kind == Kind::Data { k.seq.to_string() } else { "—".into() }, 11.0, dim);
            num(&pp, pos2(sh.left() + cx[4], cy), Align2::LEFT_CENTER, if k.kind == Kind::Ack { k.ack.to_string() } else { "—".into() }, 11.0, dim);
            num(&pp, pos2(sh.left() + cx[5], cy), Align2::LEFT_CENTER, k.paylen, 11.0, MUTE);
            num(&pp, pos2(sh.left() + cx[6], cy), Align2::LEFT_CENTER, if k.retx > 0 { "RTX" } else if k.kind == Kind::Ack { "ACK" } else { "—" }, 10.5, if k.retx > 0 { RETX } else { MUTE });
            let dly = (lane_geom(&k).0 - k.t_send) * 1000.0;
            let bw = (dly / 60.0).clamp(0.0, 1.0) as f32 * 60.0;
            pp.rect_filled(Rect::from_min_size(pos2(sh.left() + cx[7], cy - 2.0), vec2(bw, 4.0)), rr(2.0), a(col, if k.lost { 90 } else { 170 }));
            num(&pp, pos2(sh.left() + cx[7] + 66.0, cy), Align2::LEFT_CENTER, if k.lost { "—".into() } else { format!("{dly:.1}") }, 10.5, MUTE);
            let base_info = self.engine.packets.get(k.src).map_or(String::new(), |e| e.info.clone());
            let info = if cl == 3 { format!("lost in transit · {base_info}") } else { base_info };
            num(&pp, pos2(sh.left() + cx[8], cy), Align2::LEFT_CENTER, info, 11.0, if cl == 3 { LOST } else { dim });
        }
        // scrollbar + tail indicator
        if rows.len() > vis {
            let th = (vis as f32 / rows.len() as f32 * body.height()).max(24.0);
            let ty = body.top() + (start as f32 / (rows.len() - vis).max(1) as f32) * (body.height() - th);
            p.rect_filled(Rect::from_min_size(pos2(sh.right() - 7.0, ty), vec2(3.0, th)), rr(2.0), LINE2);
        }
        if self.scroll < 0.5 {
            let t = Rect::from_center_size(pos2(sh.right() - 70.0, sh.top() + hh / 2.0), vec2(96.0, 22.0));
            p.rect_filled(t, rr(3.0), a(ACK, 30));
            led(&p, t.left_center() + vec2(10.0, 0.0), ACK);
            caps(&p, t.center() + vec2(8.0, 0.0), Align2::CENTER_CENTER, "FOLLOWING", 8.5, ACK, 1.2);
        }
    }

    // ═══════════════════════════════════════════════════════════════ METRICS ══════════════════
    fn chart_frame(&mut self, ui: &mut Ui, r: Rect, title: &str, legend: &[(Color32, &str, String)], ymax: f64, yt: &[f64], fmt: &dyn Fn(f64) -> String) -> Axes {
        let p = ui.painter().clone();
        panel(&p, r);
        caps(&p, r.left_top() + vec2(S4, 22.0), Align2::LEFT_CENTER, title, 10.0, DIM, 1.8);
        let mut x = r.right() - S4;
        for (c, l, v) in legend.iter().rev() {
            let t = num(&p, pos2(x, r.top() + 22.0), Align2::RIGHT_CENTER, v, 11.0, *c);
            let t2 = caps(&p, pos2(t.left() - 6.0, r.top() + 22.0), Align2::RIGHT_CENTER, l, 8.5, DIM, 1.0);
            x = t.left() - 6.0 - t2 - 20.0;
        }
        let ax = Axes { r: Rect::from_min_max(r.min + vec2(58.0, 44.0), r.max - vec2(S4 + 6.0, 32.0)), x0: 0.0, x1: self.d.tmax, y0: 0.0, y1: ymax };
        ygrid(&p, &ax, yt, fmt);
        let xt: Vec<f64> = (0..=6).map(|k| self.d.tmax * k as f64 / 6.0).collect();
        xgrid(&p, &ax, &xt, &|v| format!("{v:.1}s"), true);
        // future (not yet captured) dimmed; playhead
        let nx = ax.px(self.now);
        p.rect_filled(Rect::from_min_max(pos2(nx, ax.r.top()), ax.r.max), 0.0, a(BG, 110));
        p.line_segment([pos2(nx, ax.r.top()), pos2(nx, ax.r.bottom())], Stroke::new(1.0_f32, a(AMBER, 150)));
        ax
    }

    fn chart_cursor(&mut self, ui: &mut Ui, ax: &Axes, dots: &[(Color32, f64)], title_unit: &str, rows: &[(Color32, String, String)]) {
        let p = ui.painter().clone();
        let ptr = ui.input(|i| i.pointer.hover_pos());
        if let (Some(q), true) = (ptr, ptr.map_or(false, |q| ax.r.contains(q))) {
            self.hov_next = Some(ax.tx(q.x));
        }
        if let Some(t) = self.hov {
            if t >= 0.0 && t <= self.now {
                let x = ax.px(t);
                p.line_segment([pos2(x, ax.r.top()), pos2(x, ax.r.bottom())], Stroke::new(1.0_f32, a(TEXT, 70)));
                for (c, y) in dots {
                    p.circle_filled(pos2(x, ax.py(*y)), 3.6, *c);
                    p.circle_stroke(pos2(x, ax.py(*y)), 5.6, Stroke::new(1.0_f32, a(*c, 90)));
                }
                if let Some(q) = ptr {
                    if ax.r.contains(q) {
                        tip(&p, q, ax.r.expand(S3), &format!("t = {:.2} s{title_unit}", t), rows);
                    }
                }
            }
        }
    }

    pub fn metrics(&mut self, ui: &mut Ui, r: Rect) {
        let p = ui.painter().clone();
        let now = self.now;
        let i = self.d.at(now);
        // readouts
        let kp = Rect::from_min_size(r.min, vec2(r.width(), 136.0));
        panel(&p, kp);
        let d = &self.d;
        let rows: [(&str, String, &str, String, Vec<f64>, f64, Color32); 6] = [
            ("GOODPUT", format!("{:.0}", d.goodput[i]), "kbit/s", format!("peak {:.0}", d.goodput[..=i].iter().cloned().fold(0.0, f64::max)), d.goodput[..=i].to_vec(), nice_max(mx(&d.goodput)), DATA),
            ("SRTT", format!("{:.1}", d.srtt[i]), "ms", format!("last {:.1}", d.rtt[i]), d.srtt[..=i].to_vec(), nice_max(mx(&d.srtt)), ACK),
            ("RTO", format!("{:.0}", d.rto[i]), "ms", format!("≈ {:.1}× srtt", if d.srtt[i] > 0.0 { d.rto[i] / d.srtt[i] } else { 0.0 }), d.rto[..=i].to_vec(), nice_max(mx(&d.rto)), RETX),
            ("CWND", format!("{:.1}", d.cwnd[i]), "pkts", format!("ssthresh {:.0}", d.ssthresh[i]), d.cwnd[..=i].to_vec(), nice_max(mx(&d.cwnd)), ACK),
            ("RETX RATE", format!("{:.1}", d.retx_rate[i]), "%", format!("{} retransmits", d.pk.iter().filter(|k| k.kind == Kind::Data && k.retx > 0 && k.t_send <= now).count()), d.retx_rate[..=i].to_vec(), nice_max(mx(&d.retx_rate)), LOST),
            ("DROPS", self.engine.metrics.back().map_or(0, |m| m.drops_total).to_string(), "pkts", format!("net {} · crc {}", self.engine.stats.drops, self.engine.stats.crc_failures), vec![], 1.0, CRC),
        ];
        let cw = kp.width() / 6.0;
        for (n, (l, v, u, sub, sp, ym, col)) in rows.iter().enumerate() {
            let c0 = kp.left() + n as f32 * cw + S4;
            caps(&p, pos2(c0, kp.top() + 22.0), Align2::LEFT_CENTER, l, 9.0, MUTE, 1.6);
            p.rect_filled(Rect::from_min_size(pos2(c0 - 8.0, kp.top() + 15.0), vec2(2.5, 12.0)), rr(1.0), *col);
            let t = num(&p, pos2(c0, kp.top() + 52.0), Align2::LEFT_CENTER, v, 30.0, HI);
            txt(&p, pos2(t.right() + 5.0, kp.top() + 58.0), Align2::LEFT_CENTER, u, 11.5, DIM);
            num(&p, pos2(c0, kp.top() + 82.0), Align2::LEFT_CENTER, sub, 10.0, DIM);
            let spr = Rect::from_min_size(pos2(c0, kp.top() + 98.0), vec2(cw - 2.0 * S4 - 6.0, 26.0));
            sparkline(&p, spr, sp, *col, *ym);
            if n > 0 {
                p.line_segment([pos2(kp.left() + n as f32 * cw, kp.top() + 18.0), pos2(kp.left() + n as f32 * cw, kp.bottom() - 18.0)], Stroke::new(1.0_f32, LINE));
            }
        }
        // 2×2
        let gy = kp.bottom() + S3;
        let ch = (r.bottom() - gy - S3) / 2.0;
        let cw2 = (r.width() - S3) / 2.0;
        let rect = |c: usize, rw: usize| Rect::from_min_size(pos2(r.left() + c as f32 * (cw2 + S3), gy + rw as f32 * (ch + S3)), vec2(cw2, ch));
        let h = self.hov.filter(|t| *t <= now).map(|t| self.d.at(t)).unwrap_or(i);

        // throughput
        let link = self.netem_cfg.forward.bandwidth_kbps;
        let gpk = mx(&self.d.goodput);
        let gmax = nice_max(gpk.max(if link > 0.0 { link.min(gpk * 3.0) } else { 0.0 }) * 1.05);
        let link_s = if link > 0.0 { format!("{link:.0} kb/s") } else { "unlimited".to_string() };
        let ax = self.chart_frame(ui, rect(0, 0), "THROUGHPUT", &[(DATA, "GOODPUT", format!("{:.0} kb/s", self.d.goodput[h])), (AMBER, "LINK", link_s.clone())], gmax, &[0.0, gmax * 0.25, gmax * 0.5, gmax * 0.75, gmax], &|v| format!("{v:.0}"));
        let gp = self.d.series(&self.d.goodput, now);
        area(&p, &ax, &gp, DATA, 120);
        polyline(&p, &ax, &gp, DATA, 1.6);
        if link > 0.0 && link <= gmax {
            p.add(Shape::dashed_line(&[ax.pt(0.0, link), ax.pt(self.d.tmax, link)], Stroke::new(1.3_f32, a(AMBER, 200)), 6.0, 4.0));
        } else if link > 0.0 {
            caps(&p, ax.r.left_top() + vec2(10.0, 12.0), Align2::LEFT_CENTER, &format!("LINK {link:.0} KBIT/S · OFF SCALE"), 8.5, AMBER, 1.2);
        }
        let util = if link > 0.0 { format!("{:.0}%", self.d.goodput[h] / link * 100.0) } else { "—".to_string() };
        self.chart_cursor(ui, &ax, &[(DATA, self.d.goodput[h])], "", &[(DATA, "goodput".into(), format!("{:.0} kbit/s", self.d.goodput[h])), (AMBER, "link rate".into(), link_s), (DIM, "utilisation".into(), util)]);

        // RTT
        let rmax = nice_max(mx(&self.d.rto).max(mx(&self.d.srtt)).max(mx(&self.d.rtt)) * 1.05);
        let ax = self.chart_frame(ui, rect(1, 0), "ROUND-TRIP TIME", &[(RETX, "RTO", format!("{:.0} ms", self.d.rto[h])), (ACK, "SRTT", format!("{:.1} ms", self.d.srtt[h])), (DIM, "RTT", format!("{:.1} ms", self.d.rtt[h]))], rmax, &[0.0, rmax * 0.25, rmax * 0.5, rmax * 0.75, rmax], &|v| format!("{v:.0}"));
        polyline(&p, &ax, &self.d.series(&self.d.rtt, now), a(TEXT, 110), 1.0);
        polyline(&p, &ax, &step_pts(&self.d.series(&self.d.rto, now)), RETX, 1.4);
        area(&p, &ax, &self.d.series(&self.d.srtt, now), ACK, 60);
        polyline(&p, &ax, &self.d.series(&self.d.srtt, now), ACK, 1.8);
        self.chart_cursor(ui, &ax, &[(RETX, self.d.rto[h]), (ACK, self.d.srtt[h]), (DIM, self.d.rtt[h])], "", &[(RETX, "RTO".into(), format!("{:.0} ms", self.d.rto[h])), (ACK, "SRTT".into(), format!("{:.1} ms", self.d.srtt[h])), (DIM, "RTT".into(), format!("{:.1} ms", self.d.rtt[h]))]);

        // window
        let wmax = nice_max(mx(&self.d.inflight).max(self.t_cfg.window_size as f64) * 1.1);
        let ax = self.chart_frame(ui, rect(0, 1), "SENDER WINDOW", &[(ACK, "CWND", format!("{:.1}", self.d.cwnd[h])), (DIM, "SSTHRESH", format!("{:.0}", self.d.ssthresh[h])), (DATA, "IN-FLIGHT", format!("{:.0}", self.d.inflight[h]))], wmax, &[0.0, wmax * 0.25, wmax * 0.5, wmax * 0.75, wmax], &|v| format!("{v:.0}"));
        let fl = step_pts(&self.d.series(&self.d.inflight, now));
        area(&p, &ax, &fl, DATA, 100);
        polyline(&p, &ax, &fl, DATA, 1.4);
        polyline(&p, &ax, &step_pts(&self.d.series(&self.d.ssthresh, now).iter().map(|&(t, v)| (t, v.min(wmax))).collect::<Vec<_>>()), a(DIM, 200), 1.2);
        polyline(&p, &ax, &step_pts(&self.d.series(&self.d.cwnd, now).iter().map(|&(t, v)| (t, v.min(wmax))).collect::<Vec<_>>()), ACK, 1.8);
        p.add(Shape::dashed_line(&[ax.pt(0.0, self.t_cfg.window_size as f64), ax.pt(self.d.tmax, self.t_cfg.window_size as f64)], Stroke::new(1.3_f32, a(AMBER, 200)), 6.0, 4.0));
        self.chart_cursor(ui, &ax, &[(ACK, self.d.cwnd[h].min(wmax)), (DATA, self.d.inflight[h])], "", &[(ACK, "cwnd".into(), format!("{:.1} pkts", self.d.cwnd[h])), (DIM, "ssthresh".into(), format!("{:.0} pkts", self.d.ssthresh[h])), (DATA, "in flight".into(), format!("{:.0} pkts", self.d.inflight[h])), (AMBER, "window N".into(), format!("{} pkts", self.t_cfg.window_size))]);

        // retx + queue
        let qmax = nice_max(mx(&self.d.retx_rate).max(mx(&self.d.queue)) * 1.1);
        let ax = self.chart_frame(ui, rect(1, 1), "RETRANSMISSION & QUEUE", &[(LOST, "RETX", format!("{:.1}%", self.d.retx_rate[h])), (CRC, "QUEUE", format!("{:.1}", self.d.queue[h]))], qmax, &[0.0, qmax * 0.25, qmax * 0.5, qmax * 0.75, qmax], &|v| format!("{v:.0}"));
        let q = self.d.series(&self.d.queue, now);
        area(&p, &ax, &q, CRC, 90);
        polyline(&p, &ax, &q, CRC, 1.3);
        polyline(&p, &ax, &self.d.series(&self.d.retx_rate, now), LOST, 1.8);
        for k in self.d.pk.iter().filter(|k| k.kind == Kind::Data && k.lost && k.t_send <= now) {
            glyph(&p, pos2(ax.px(k.t_send), ax.r.bottom() - 7.0), 3, LOST, 3.2);
        }
        self.chart_cursor(ui, &ax, &[(LOST, self.d.retx_rate[h]), (CRC, self.d.queue[h])], "", &[(LOST, "retx rate".into(), format!("{:.1} %", self.d.retx_rate[h])), (CRC, "queue".into(), format!("{:.1} pkts", self.d.queue[h]))]);
    }

    // ═════════════════════════════════════════════════════════════ BENCHMARKS ══════════════════
    pub fn bench(&mut self, ui: &mut Ui, r: Rect) {
        let p = ui.painter().clone();
        let tb = Rect::from_min_size(r.min, vec2(r.width(), 56.0));
        panel(&p, tb);
        if button(ui, Rect::from_min_size(tb.min + vec2(S3, 10.0), vec2(190.0, 36.0)), if self.engine.bench_running { "RUNNING…" } else { "RUN BENCHMARK" }, true, !self.engine.bench_running && !self.engine.running).clicked() {
            self.engine.start_benchmarks(self.t_cfg.window_size, self.netem_cfg.forward.latency_ms, self.netem_cfg.seed);
        }
        if !self.engine.bench_running {
            let c = pos2(r.left() + S3 + 30.0, tb.top() + 28.0);
            p.add(Shape::convex_polygon(vec![c + vec2(-4.0, -5.5), c + vec2(5.5, 0.0), c + vec2(-4.0, 5.5)], AMBER, Stroke::NONE));
        }
        let done = self.engine.benchmark_results.len();
        let pb = Rect::from_min_size(tb.min + vec2(S3 + 190.0 + S4, 25.0), vec2(150.0, 6.0));
        p.rect_filled(pb, rr(3.0), RAISE);
        p.rect_filled(Rect::from_min_size(pb.min, vec2(pb.width() * (done as f32 / 28.0).min(1.0), 6.0)), rr(3.0), a(ACK, 200));
        num(&p, pb.right_center() + vec2(S3, 0.0), Align2::LEFT_CENTER, format!("{done} / 28 runs  ·  24 segments  ·  RTT {:.0} ms  ·  N={}  ·  seeded 0x{:X}", self.netem_cfg.forward.latency_ms * 2.0, self.t_cfg.window_size, self.netem_cfg.seed), 10.5, DIM);
        // right controls
        let mets = ["GOODPUT", "COMPLETION", "RETX RATIO"];
        let mut x = tb.right() - S3;
        for (i, m) in mets.iter().enumerate().rev() {
            let w = cap_w(&p, m, 9.5, 1.0) + 2.0 * S3;
            x -= w;
            let (resp, _) = chip(ui, pos2(x, tb.top() + 17.0), 22.0, m, self.bmetric == i);
            if resp.clicked() {
                self.bmetric = i;
            }
            x -= 6.0;
        }
        caps(&p, pos2(x - 8.0, tb.center().y), Align2::RIGHT_CENTER, "METRIC", 9.0, MUTE, 1.5);
        x -= 8.0 + 60.0;
        if button(ui, Rect::from_min_size(pos2(x - 110.0, tb.top() + 10.0), vec2(110.0, 36.0)), "EXPORT CSV", false, !self.engine.benchmark_results.is_empty()).clicked() {
            let out_dir = PathBuf::from("experiments/gui_export");
            self.export_status = match protoforge_lab::export_results(&out_dir, &self.engine.benchmark_results) {
                Ok(()) => format!("exported → {}/results.csv", out_dir.display()),
                Err(e) => format!("export failed: {e}"),
            };
        }

        let body = Rect::from_min_max(pos2(r.left(), tb.bottom() + S3), r.max);
        let cwid = (body.width() - S3) * 0.75;
        let chart = Rect::from_min_size(body.min, vec2(cwid, body.height()));
        let side = Rect::from_min_max(pos2(chart.right() + S3, body.top()), body.max);

        let m = self.bmetric;
        let unit = ["kbit/s", "s", "%"][m];
        let results = &self.engine.benchmark_results;
        let val = |pi: usize, li: usize| -> Option<f64> {
            results.iter().find(|r| r.protocol_label == PROTO_KEYS[pi] && (r.loss_pct - LOSS[li]).abs() < 0.01 && r.success).map(|r| match m {
                0 => r.goodput_kbps,
                1 => r.duration_s,
                _ => r.retx_ratio_pct,
            })
        };
        let gp_at = |pi: usize, li: usize| -> Option<f64> {
            results.iter().find(|r| r.protocol_label == PROTO_KEYS[pi] && (r.loss_pct - LOSS[li]).abs() < 0.01 && r.success).map(|r| r.goodput_kbps)
        };
        let hib = m == 0;
        let vmax = (0..4).flat_map(|pi| (0..7).map(move |li| (pi, li))).filter_map(|(pi, li)| val(pi, li)).fold(0.0, f64::max);
        let ymax = {
            let v = vmax.max(1.0) * 1.12;
            let e = 10f64.powf(v.log10().floor());
            [1.0, 2.0, 2.5, 5.0, 10.0].iter().map(|k| k * e).find(|k| *k >= v).unwrap_or(10.0 * e)
        };
        // chart
        panel(&p, chart);
        let title = ["GOODPUT", "COMPLETION TIME", "RETRANSMIT RATIO"][m];
        caps(&p, chart.left_top() + vec2(S6, 26.0), Align2::LEFT_CENTER, title, 11.0, HI, 2.0);
        num(&p, chart.left_top() + vec2(S6 + cap_w(&p, title, 11.0, 2.0) + 12.0, 26.0), Align2::LEFT_CENTER, unit, 10.5, MUTE);
        let mut lx = chart.right() - S6;
        for (pi, (_, name, c)) in PROTOS.iter().enumerate().rev() {
            let w = txt(&p, pos2(lx, chart.top() + 26.0), Align2::RIGHT_CENTER, name, 11.5, DIM);
            bshape(&p, pos2(w.left() - 12.0, chart.top() + 26.0), pi, Color32::from_rgb(c[0], c[1], c[2]), 4.5);
            lx = w.left() - 12.0 - 26.0;
        }
        let ax = Axes { r: Rect::from_min_max(chart.min + vec2(76.0, 64.0), chart.max - vec2(120.0, 56.0)), x0: 0.0, x1: 6.0, y0: 0.0, y1: ymax };
        ygrid(&p, &ax, &[0.0, ymax * 0.25, ymax * 0.5, ymax * 0.75, ymax], &|v| if ymax < 20.0 { format!("{v:.1}") } else { format!("{v:.0}") });
        for (i, l) in LOSS.iter().enumerate() {
            let x = ax.px(i as f64);
            p.line_segment([pos2(x, ax.r.top()), pos2(x, ax.r.bottom())], Stroke::new(1.0_f32, LINE));
            num(&p, pos2(x, ax.r.bottom() + 14.0), Align2::CENTER_CENTER, format!("{l:.0}%"), 10.5, DIM);
        }
        caps(&p, pos2(ax.r.center().x, ax.r.bottom() + 36.0), Align2::CENTER_CENTER, "PACKET LOSS  (%)", 9.0, MUTE, 1.8);
        // hover column
        let ptr = ui.input(|i| i.pointer.hover_pos());
        let hcol = ptr.filter(|q| ax.r.expand2(vec2(30.0, 20.0)).contains(*q)).map(|q| (ax.tx(q.x).round().clamp(0.0, 6.0)) as usize);
        if let Some(c) = hcol {
            let x = ax.px(c as f64);
            p.rect_filled(Rect::from_min_max(pos2(x - 22.0, ax.r.top()), pos2(x + 22.0, ax.r.bottom())), rr(3.0), a(AMBER, 14));
        }
        let mut ends: Vec<(usize, Pos2, String)> = vec![];
        let mut near: Vec<(usize, Pos2, String)> = vec![];
        for (pi, (_, _, c)) in PROTOS.iter().enumerate() {
            let col = Color32::from_rgb(c[0], c[1], c[2]);
            let pts: Vec<(f64, f64)> = (0..7).filter_map(|li| val(pi, li).map(|v| (li as f64, v))).collect();
            polyline(&p, &ax, &pts, col, 2.2);
            for &(x, y) in &pts {
                bshape(&p, ax.pt(x, y), pi, col, 4.5);
            }
            if let Some(&(x, y)) = pts.last() {
                let lab = if m == 0 { format!("{y:.0}") } else { format!("{y:.1}") };
                if x < 6.0 {
                    near.push((pi, ax.pt(x, y), lab));
                } else {
                    ends.push((pi, ax.pt(x, y), lab));
                }
            }
            if !pts.is_empty() && pts.len() < 7 && !self.engine.bench_running {
                let c = ax.pt(6.0, 0.0) - vec2(0.0, 12.0);
                glyph(&p, c, 3, LOST, 5.0);
                caps(&p, c + vec2(-14.0, 0.0), Align2::RIGHT_CENTER, &format!("{} FAILED", PROTOS[pi].0), 8.5, LOST, 1.0);
            }
        }
        for (pi, pt, v) in near {
            let c = PROTOS[pi].2;
            let col = Color32::from_rgb(c[0], c[1], c[2]);
            let w = caps(&p, pt + vec2(12.0, -14.0), Align2::LEFT_CENTER, PROTOS[pi].0, 9.0, col, 1.0);
            num(&p, pt + vec2(12.0 + w + 8.0, -14.0), Align2::LEFT_CENTER, v, 11.0, TEXT);
        }
        // direct labels, de-collided
        ends.sort_by(|a_, b_| a_.1.y.partial_cmp(&b_.1.y).unwrap());
        let mut last_y = f32::MIN;
        for (pi, pt, v) in ends {
            let y = pt.y.max(last_y + 17.0);
            last_y = y;
            let c = PROTOS[pi].2;
            let col = Color32::from_rgb(c[0], c[1], c[2]);
            caps(&p, pos2(ax.r.right() + 16.0, y), Align2::LEFT_CENTER, PROTOS[pi].0, 9.0, col, 1.0);
            num(&p, pos2(ax.r.right() + 56.0, y), Align2::LEFT_CENTER, v, 11.0, TEXT);
        }
        if let (Some(c), Some(q)) = (hcol, ptr) {
            let mut rows = vec![];
            for (pi, (short, _, cc)) in PROTOS.iter().enumerate() {
                rows.push((Color32::from_rgb(cc[0], cc[1], cc[2]), short.to_string(), val(pi, c).map_or("failed".into(), |v| format!("{v:.1} {unit}"))));
            }
            tip(&p, q, chart, &format!("loss {:.0}%", LOSS[c]), &rows);
        }

        // matrix
        let rh = 38.0;
        let mh = 30.0 + 26.0 + rh * 7.0 + S3 + 30.0;
        let mx = Rect::from_min_size(side.min, vec2(side.width(), mh));
        panel(&p, mx);
        caps(&p, mx.left_top() + vec2(S4, 22.0), Align2::LEFT_CENTER, "RESULT MATRIX", 10.0, DIM, 1.8);
        num(&p, mx.right_top() + vec2(-S4, 22.0), Align2::RIGHT_CENTER, unit, 10.0, MUTE);
        let nw = 44.0;
        let cw = (mx.width() - nw - S4 - S2) / 4.0;
        let hy = mx.top() + 52.0;
        caps(&p, pos2(mx.left() + S4, hy), Align2::LEFT_CENTER, "LOSS", 8.5, MUTE, 1.2);
        for (pi, (short, _, c)) in PROTOS.iter().enumerate() {
            let cx = mx.left() + nw + pi as f32 * cw + cw / 2.0;
            let col = Color32::from_rgb(c[0], c[1], c[2]);
            bshape(&p, pos2(cx - 16.0, hy), pi, col, 3.2);
            caps(&p, pos2(cx - 8.0, hy), Align2::LEFT_CENTER, short, 8.5, DIM, 1.0);
        }
        for (li, l) in LOSS.iter().enumerate() {
            let y = mx.top() + 66.0 + li as f32 * rh;
            num(&p, pos2(mx.left() + S4, y + rh / 2.0), Align2::LEFT_CENTER, format!("{l:.0}%"), 11.0, DIM);
            let vs: Vec<f64> = (0..4).filter_map(|pi| val(pi, li)).collect();
            let best = if hib { vs.iter().cloned().fold(f64::MIN, f64::max) } else { vs.iter().cloned().fold(f64::MAX, f64::min) };
            for pi in 0..4 {
                let cr = Rect::from_min_size(pos2(mx.left() + nw + pi as f32 * cw, y), vec2(cw, rh)).shrink(2.0);
                match val(pi, li) {
                    Some(v) => {
                        let norm = if hib { v / best.max(1e-9) } else { best / v.max(1e-9) }.clamp(0.0, 1.0);
                        p.rect_filled(cr, rr(3.0), a(AMBER, (14.0 + 96.0 * norm * norm) as u8));
                        let txtv = if m == 0 { format!("{v:.0}") } else { format!("{v:.1}") };
                        num(&p, cr.center(), Align2::CENTER_CENTER, txtv, 11.0, if (v - best).abs() < 1e-9 { HI } else { TEXT });
                        if (v - best).abs() < 1e-9 {
                            p.add(Shape::convex_polygon(vec![cr.right_top() + vec2(-9.0, 4.0), cr.right_top() + vec2(-5.0, 8.0), cr.right_top() + vec2(-9.0, 12.0), cr.right_top() + vec2(-13.0, 8.0)], ACK, Stroke::NONE));
                        }
                    }
                    None => {
                        p.rect_stroke(cr, rr(3.0), Stroke::new(1.0_f32, a(LOST, 90)));
                        glyph(&p, cr.center(), 3, LOST, 4.0);
                    }
                }
            }
        }
        p.add(Shape::convex_polygon(vec![pos2(mx.left() + S4, mx.bottom() - 18.0 - 4.0), pos2(mx.left() + S4 + 4.0, mx.bottom() - 18.0), pos2(mx.left() + S4, mx.bottom() - 18.0 + 4.0), pos2(mx.left() + S4 - 4.0, mx.bottom() - 18.0)], ACK, Stroke::NONE));
        txt(&p, pos2(mx.left() + S4 + 12.0, mx.bottom() - 18.0), Align2::LEFT_CENTER, "best at each loss rate", 11.0, DIM);

        // insight
        let ins = Rect::from_min_max(pos2(side.left(), mx.bottom() + S3), side.max);
        if ins.height() > 80.0 {
            panel(&p, ins);
            caps(&p, ins.left_top() + vec2(S4, 22.0), Align2::LEFT_CENTER, "INSIGHT  ·  10% LOSS", 10.0, DIM, 1.8);
            let have = (0..4).all(|pi| gp_at(pi, 4).is_some());
            if have {
                let g = |pi: usize| gp_at(pi, 4).unwrap_or(1.0);
                let stats = [(format!("{:.1}×", g(2) / g(1).max(1e-9)), "SR vs Go-Back-N"), (format!("{:.1}×", g(2) / g(0).max(1e-9)), "SR vs Stop-and-Wait"), (format!("{:.1}×", g(3) / g(2).max(1e-9)), "Reno vs SR")];
                for (i, (v, l)) in stats.iter().enumerate() {
                    let y = ins.top() + 56.0 + i as f32 * 38.0;
                    if y + 30.0 > ins.bottom() {
                        break;
                    }
                    num(&p, pos2(ins.left() + S4, y), Align2::LEFT_CENTER, v, 20.0, HI);
                    txt(&p, pos2(ins.left() + S4 + 76.0, y), Align2::LEFT_CENTER, l, 12.0, DIM);
                }
            } else {
                let msg = if self.export_status.is_empty() { "Run the benchmark to compare all four protocols across 7 loss rates. Each cell is a real UDP transfer through protoforge-netem.".to_string() } else { self.export_status.clone() };
                let gal = p.layout(msg, sans(12.0), DIM, ins.width() - 2.0 * S4);
                p.galley(ins.left_top() + vec2(S4, 44.0), gal, DIM);
            }
        }
    }
}

/// Per-protocol marker shapes so series are separable without colour: ● ■ ◆ ▲
fn bshape(p: &Painter, c: Pos2, k: usize, col: Color32, s: f32) {
    let st = Stroke::new(1.8_f32, col);
    let fill = Color32::from_rgb(0x0D, 0x11, 0x17);
    match k {
        0 => {
            p.circle_filled(c, s, fill);
            p.circle_stroke(c, s, st);
        }
        1 => {
            let r = Rect::from_center_size(c, vec2(s * 1.8, s * 1.8));
            p.rect_filled(r, rr(1.0), fill);
            p.rect_stroke(r, rr(1.0), st);
        }
        2 => {
            p.add(Shape::convex_polygon(vec![c + vec2(0.0, -s * 1.2), c + vec2(s * 1.2, 0.0), c + vec2(0.0, s * 1.2), c + vec2(-s * 1.2, 0.0)], fill, st));
        }
        _ => {
            p.add(Shape::convex_polygon(vec![c + vec2(0.0, -s * 1.1), c + vec2(s * 1.1, s * 0.9), c + vec2(-s * 1.1, s * 0.9)], fill, st));
        }
    }
}

fn seg_dist(q: Pos2, a_: Pos2, b: Pos2) -> f32 {
    let ab = b - a_;
    let l2 = ab.length_sq();
    if l2 < 1e-6 {
        return (q - a_).length();
    }
    let t = (((q - a_).dot(ab)) / l2).clamp(0.0, 1.0);
    (q - (a_ + ab * t)).length()
}
