use crate::engine::LabEngine;
use crate::kit::{self, alpha, chart, hline, paint_spaced, spaced_width, vline, BtnKind, ChartSpec, IconKind, Series};
use crate::theme::*;
use egui::{pos2, vec2, Align2, Color32, FontId, Rect, Sense, Shape, Stroke, Ui, UiBuilder};
use protoforge_core::{PacketDirection, PacketEvent, PacketStatus, TransportConfig};
use protoforge_lab::export_results;
use protoforge_netem::NetemConfig;
use protoforge_wire::{PacketFlags, PacketType};
use std::path::PathBuf;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NavTab {
    Lab,
    Transfer,
    Packets,
    Metrics,
    Benchmarks,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PacketFilter {
    All,
    Data,
    Ack,
    Retx,
    Lost,
    Crc,
}

impl PacketFilter {
    pub fn label(self) -> &'static str {
        match self {
            Self::All => "ALL",
            Self::Data => "DATA",
            Self::Ack => "ACK",
            Self::Retx => "RETX",
            Self::Lost => "LOST",
            Self::Crc => "CRC",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BenchMetric {
    Goodput,
    Completion,
    RetxRatio,
}

// ───────────────────────── shared helpers ─────────────────────────

/// Line/table colour: DATA blue, ACK green, RETX yellow, LOST red, CRC lilac.
fn line_color(ev: &PacketEvent) -> Color32 {
    match ev.status {
        PacketStatus::Dropped => RED,
        PacketStatus::Corrupted => LILAC,
        _ if ev.packet.pkt_type == PacketType::Ack => GREEN,
        PacketStatus::Retransmitted => YELLOW,
        _ if ev.packet.flags.contains(PacketFlags::RTX) => YELLOW,
        _ => BLUE,
    }
}

fn fate_color(ev: &PacketEvent) -> Color32 {
    match ev.status {
        PacketStatus::Delivered | PacketStatus::Acked => {
            if ev.rtx_attempt > 0 {
                YELLOW
            } else {
                GREEN
            }
        }
        PacketStatus::Retransmitted => YELLOW,
        PacketStatus::Dropped => RED,
        PacketStatus::Corrupted | PacketStatus::OutOfOrder | PacketStatus::Duplicate => LILAC,
    }
}

fn tw(ui: &Ui, s: &str, font: FontId) -> f32 {
    ui.fonts(|f| f.layout_no_wrap(s.to_string(), font, Color32::WHITE).size().x)
}

fn region(ui: &mut Ui, rect: Rect, add: impl FnOnce(&mut Ui)) {
    ui.allocate_new_ui(UiBuilder::new().max_rect(rect), |ui| {
        ui.spacing_mut().item_spacing = vec2(0.0, 0.0);
        add(ui);
    });
}

fn fmt_int(n: usize) -> String {
    let s = n.to_string();
    let mut out = String::new();
    for (i, c) in s.chars().rev().enumerate() {
        if i > 0 && i % 3 == 0 {
            out.push(',');
        }
        out.push(c);
    }
    out.chars().rev().collect()
}

fn mode_crumb(t: &TransportConfig) -> String {
    let mut s = format!("{} · N={}", t.mode.label(), t.window_size);
    if t.flow_control_enabled {
        s += " · FC";
    }
    if t.congestion_control_enabled {
        s += " · CC";
    }
    s
}

/// Top transport strip. Passing `speed` adds the reset button, scrub bar and speed chips (Lab).
#[allow(clippy::too_many_arguments)]
fn transport_bar(
    ui: &mut Ui,
    rect: Rect,
    engine: &mut LabEngine,
    t_cfg: &TransportConfig,
    netem_cfg: &NetemConfig,
    synth: usize,
    selected: &mut Option<u64>,
    crumb_root: &str,
    crumb_tail: &str,
    speed: Option<&mut f32>,
    file: Option<PathBuf>,
) {
    let p = ui.painter().clone();
    p.rect_filled(rect, 0.0, P0);
    let cy = rect.center().y;

    let mut x = rect.left() + 24.0;
    let run_rect = Rect::from_min_size(pos2(x, cy - 18.0), vec2(44.0, 36.0));
    region(ui, run_rect, |ui| {
        let kind = if engine.running { IconKind::Pause } else { IconKind::Play };
        if kit::icon_button(ui, kind, true).clicked() {
            if engine.running {
                engine.abort();
            } else {
                engine.start_session(t_cfg.clone(), netem_cfg.clone(), file, synth);
            }
        }
    });
    x += 44.0 + 12.0;
    if speed.is_some() {
        let r = Rect::from_min_size(pos2(x, cy - 18.0), vec2(36.0, 36.0));
        region(ui, r, |ui| {
            if kit::icon_button(ui, IconKind::Reset, false).clicked() {
                engine.reset();
                *selected = None;
            }
        });
        x += 36.0 + 24.0;
    } else {
        x += 4.0;
    }

    // T+ readout
    let t = engine.metrics.back().map_or(engine.stats.duration_s, |m| m.time_s.max(engine.stats.duration_s));
    let ts = format!("T+{t:.3}");
    p.text(pos2(x, cy + 1.0), Align2::LEFT_CENTER, &ts, fm(20.0), HI);
    let w = tw(ui, &ts, fm(20.0));
    p.text(pos2(x + w + 2.0, cy + 5.0), Align2::LEFT_CENTER, "s", f(11.0), DIM);
    x += w + 32.0;

    if let Some(speed) = speed {
        let total = if engine.stats.segments_total > 0 { engine.stats.segments_total as f32 } else { synth as f32 };
        let frac = (engine.stats.segments_acked as f32 / total.max(1.0)).clamp(0.0, 1.0);
        let tr = Rect::from_min_size(pos2(x + 8.0, cy - 14.0), vec2(90.0, 28.0));
        let ty = tr.center().y;
        p.line_segment([pos2(tr.left(), ty), pos2(tr.right(), ty)], Stroke::new(3.0_f32, LN2));
        let tx = tr.left() + frac * tr.width();
        p.line_segment([pos2(tr.left(), ty), pos2(tx, ty)], Stroke::new(3.0_f32, EMBER));
        p.circle_filled(pos2(tx, ty), 7.0, EMBER);
        p.circle_filled(pos2(tx, ty), 3.0, THUMB);
        x = tr.right() + 22.0;
        x += 8.0;
        let sw = paint_spaced(&p, pos2(x, cy), Align2::LEFT_CENTER, "SPEED", f(10.5), DIM, 0.16);
        x += sw + 14.0;
        for (label, spd) in [("0.1×", 0.1_f32), ("0.25×", 0.25), ("0.5×", 0.5)] {
            let cw = spaced_width(ui, label, 10.0, 0.1) + 24.0;
            let r = Rect::from_min_size(pos2(x, cy - 14.0), vec2(cw, 28.0));
            region(ui, r, |ui| {
                if kit::chip(ui, label, (*speed - spd).abs() < 0.01).clicked() {
                    *speed = spd;
                }
            });
            x += cw + 8.0;
        }
    }

    // right-hand breadcrumb
    let mut rx = rect.right() - 14.0;
    let tail_w = paint_spaced(&p, pos2(rx, cy), Align2::RIGHT_CENTER, crumb_tail, f(12.0), HI, 0.06);
    rx -= tail_w + 10.0;
    p.text(pos2(rx, cy), Align2::RIGHT_CENTER, "›", f(12.0), MUTE);
    rx -= 14.0;
    paint_spaced(&p, pos2(rx, cy), Align2::RIGHT_CENTER, crumb_root, f(12.0), DIM, 0.1);
}

// ───────────────────────── packet inspector ─────────────────────────

const FIELD_COLORS: [Color32; 11] = [
    BLUE,
    LILAC,
    YELLOW,
    Color32::from_rgb(0xA3, 0x9F, 0x92),
    GREEN,
    Color32::from_rgb(0x7F, 0xD1, 0xB0),
    Color32::from_rgb(0x6F, 0x9C, 0xF0),
    Color32::from_rgb(0xE5, 0x8F, 0xC0),
    Color32::from_rgb(0xA3, 0x9F, 0x92),
    TEXT,
    RED,
];

fn field_of_byte(i: usize, total: usize) -> usize {
    match i {
        0..=1 => 0,
        2 => 1,
        3 => 2,
        4..=7 => 3,
        8..=11 => 4,
        12..=15 => 5,
        16..=17 => 6,
        18..=19 => 7,
        20..=23 => 8,
        _ if i + 4 >= total => 10,
        _ => 9,
    }
}

pub fn render_packet_inspector(ui: &mut Ui, selected: Option<&PacketEvent>) {
    ui.spacing_mut().item_spacing = vec2(0.0, 0.0);
    kit::side_header(ui, "PACKET INSPECTOR", &selected.map_or(String::new(), |e| format!("#{}", e.id)));
    let Some(ev) = selected else {
        ui.add_space(24.0);
        ui.horizontal(|ui| {
            ui.add_space(20.0);
            ui.add(
                egui::Label::new(
                    egui::RichText::new("Select a packet from the diagram or capture table to inspect its PFv1 wire format and hex dump.")
                        .font(f(11.5))
                        .color(DIM),
                )
                .wrap(),
            );
        });
        return;
    };

    egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
        ui.spacing_mut().item_spacing = vec2(0.0, 0.0);
        let pkt = &ev.packet;
        let w = ui.available_width();
        let pad = 20.0;
        let type_col = if pkt.pkt_type == PacketType::Ack { GREEN } else { BLUE };

        // Title
        let (r, _) = ui.allocate_exact_size(vec2(w, 56.0), Sense::hover());
        let p = ui.painter();
        let mut x = r.left() + pad;
        let cy = r.center().y + 2.0;
        let seg = |p: &egui::Painter, s: &str, col: Color32, x: &mut f32| {
            let wd = paint_spaced(p, pos2(*x, cy), Align2::LEFT_CENTER, s, fm(19.0), col, 0.04);
            *x += wd + 12.0;
        };
        seg(p, pkt.pkt_type.as_str(), type_col, &mut x);
        let what = if pkt.pkt_type == PacketType::Ack { format!("ack {}", pkt.ack) } else { format!("seq {}", pkt.seq) };
        seg(p, &what, HI, &mut x);
        if ev.rtx_attempt > 0 {
            seg(p, &format!("↻ rtx #{}", ev.rtx_attempt), YELLOW, &mut x);
        }

        // Badge
        let (r, _) = ui.allocate_exact_size(vec2(w, 40.0), Sense::hover());
        let col = fate_color(ev);
        let label = ev.status.label();
        let bw = spaced_width(ui, label, 11.0, 0.12) + 22.0;
        let br = Rect::from_min_size(pos2(r.left() + pad, r.top() + 2.0), vec2(bw, 26.0));
        ui.painter().rect_filled(br, 0.0, alpha(col, 38));
        paint_spaced(ui.painter(), br.center(), Align2::CENTER_CENTER, label, fm(11.0), col, 0.12);
        ui.add_space(8.0);

        let dir = match ev.direction {
            PacketDirection::SenderToReceiver => "sender → receiver",
            PacketDirection::ReceiverToSender => "receiver → sender",
        };
        let lost = ev.status == PacketStatus::Dropped;
        let owd = if lost { "—".to_string() } else { format!("{:.2} ms", ev.arrive_time_ms - ev.send_time_ms) };
        let arrive = if lost { "—".to_string() } else { format!("{:.2} ms", ev.arrive_time_ms) };
        let wire = format!("{} B ({} + {} + 4)", pkt.wire_len(), protoforge_wire::HEADER_LEN, pkt.payload.len());
        for (k, v) in [
            ("direction", dir.to_string()),
            ("t(send)", format!("{:.2} ms", ev.send_time_ms)),
            ("t(arrive)", arrive),
            ("one-way delay", owd),
            ("wire size", wire),
        ] {
            kit::kv(ui, k, &v, TEXT, 12.5, pad, 30.0);
        }

        // Wire format grid
        kit::section(ui, "WIRE FORMAT · 32-BIT ROWS");
        let crc = ev
            .raw_bytes
            .len()
            .checked_sub(4)
            .map(|i| u32::from_be_bytes([ev.raw_bytes[i], ev.raw_bytes[i + 1], ev.raw_bytes[i + 2], ev.raw_bytes[i + 3]]));
        let rows: Vec<Vec<(&str, String, usize, f32)>> = vec![
            vec![("magic", "0x5046".into(), 0, 2.0), ("ver|type", format!("v{}", pkt.version), 1, 1.0), ("flags", format!("0b{:08b}", pkt.flags.0), 2, 1.1)],
            vec![("conn_id", format!("0x{:08X}", pkt.conn_id), 3, 1.0)],
            vec![("seq", pkt.seq.to_string(), 4, 1.0)],
            vec![("ack", pkt.ack.to_string(), 5, 1.0)],
            vec![("wnd", pkt.wnd.to_string(), 6, 1.0), ("len", pkt.payload.len().to_string(), 7, 1.0)],
            vec![("ts", pkt.ts.to_string(), 8, 1.0)],
            vec![("payload", format!("{} B", pkt.payload.len()), 9, 1.0)],
            vec![("crc32", crc.map_or("—".into(), |c| format!("0x{c:08X}")), 10, 1.0)],
        ];
        let gw = w - pad * 2.0;
        let (gr, _) = ui.allocate_exact_size(vec2(w, rows.len() as f32 * 52.0 + 2.0), Sense::hover());
        let p = ui.painter();
        let gx = gr.left() + pad;
        p.rect_filled(Rect::from_min_size(pos2(gx, gr.top()), vec2(gw, gr.height() - 1.0)), 0.0, PANEL_ALT);
        for (ri, row) in rows.iter().enumerate() {
            let total: f32 = row.iter().map(|c| c.3).sum();
            let y = gr.top() + ri as f32 * 52.0;
            let mut cx = gx;
            for (name, val, fi, wt) in row {
                let cw = gw * wt / total;
                p.text(pos2(cx + 12.0, y + 15.0), Align2::LEFT_CENTER, name, f(10.5), DIM);
                p.text(pos2(cx + 12.0, y + 36.0), Align2::LEFT_CENTER, val, f(12.0), FIELD_COLORS[*fi]);
                if cx > gx {
                    vline(p, cx, y + 6.0, y + 46.0, alpha(LN2, 140));
                }
                cx += cw;
            }
            if ri + 1 < rows.len() {
                hline(p, gx + 8.0, gx + gw - 8.0, y + 52.0, alpha(LN2, 90));
            }
        }

        // Fields table
        kit::section(ui, "FIELDS");
        let paylen = pkt.payload.len();
        let fields: Vec<(String, &str, String, usize)> = vec![
            ("0000".into(), "magic", "0x5046 \"PF\"".into(), 0),
            ("0002".into(), "ver|type", format!("v{} · {}", pkt.version, pkt.pkt_type.as_str()), 1),
            ("0003".into(), "flags", format!("0b{:08b} {}", pkt.flags.0, pkt.flags.label()), 2),
            ("0004".into(), "conn_id", format!("0x{:08X}", pkt.conn_id), 3),
            ("0008".into(), "seq", pkt.seq.to_string(), 4),
            ("000C".into(), "ack", pkt.ack.to_string(), 5),
            ("0010".into(), "wnd", pkt.wnd.to_string(), 6),
            ("0012".into(), "len", paylen.to_string(), 7),
            ("0014".into(), "ts", format!("{} ms", pkt.ts), 8),
            ("0018".into(), "payload", format!("{paylen} B · opaque"), 9),
            (format!("{:04X}", 24 + paylen), "crc32", crc.map_or("—".into(), |c| format!("0x{c:08X}")), 10),
        ];
        for (off, name, val, fi) in &fields {
            let (r, _) = ui.allocate_exact_size(vec2(w, 30.0), Sense::hover());
            let p = ui.painter();
            p.text(pos2(r.left() + pad, r.center().y), Align2::LEFT_CENTER, off, f(11.0), MUTE);
            p.text(pos2(r.left() + pad + 56.0, r.center().y), Align2::LEFT_CENTER, name, f(12.5), FIELD_COLORS[*fi]);
            p.text(pos2(r.right() - pad, r.center().y), Align2::RIGHT_CENTER, val, f(12.5), HI);
        }

        // Hex dump
        kit::section(ui, "HEX");
        let bytes = &ev.raw_bytes;
        let total = bytes.len();
        let shown = total.min(48);
        let boxw = w - pad * 2.0;
        let rows_n = shown.div_ceil(16) + if total > shown + 4 { 2 } else { 0 };
        let (hr, _) = ui.allocate_exact_size(vec2(w, rows_n as f32 * 26.0 + 28.0), Sense::hover());
        let p = ui.painter();
        let box_r = Rect::from_min_size(pos2(hr.left() + pad, hr.top()), vec2(boxw, hr.height()));
        p.rect_filled(box_r, 0.0, P0);
        let pitch = (boxw - 72.0) / 16.6;
        let draw_row = |row_i: usize, start: usize, n: usize| {
            let y = box_r.top() + 20.0 + row_i as f32 * 26.0;
            p.text(pos2(box_r.left() + 12.0, y), Align2::LEFT_CENTER, format!("{start:04X}"), f(10.0), MUTE);
            for k in 0..n {
                let i = start + k;
                let gap = if k >= 8 { pitch * 0.6 } else { 0.0 };
                p.text(
                    pos2(box_r.left() + 60.0 + k as f32 * pitch + gap + pitch / 2.0, y),
                    Align2::CENTER_CENTER,
                    format!("{:02X}", bytes[i]),
                    f(10.5),
                    FIELD_COLORS[field_of_byte(i, total)],
                );
            }
        };
        let mut ri = 0;
        let mut o = 0;
        while o < shown {
            draw_row(ri, o, (shown - o).min(16));
            ri += 1;
            o += 16;
        }
        if total > shown + 4 {
            let y = box_r.top() + 20.0 + ri as f32 * 26.0;
            p.text(pos2(box_r.left() + 60.0, y), Align2::LEFT_CENTER, format!("⋮ {} more bytes", total - shown - 4), f(10.0), DIM);
            draw_row(ri + 1, total - 4, 4);
        }
        ui.add_space(32.0);
    });
}

// ───────────────────────── Lab ─────────────────────────

#[allow(clippy::too_many_arguments)]
pub fn render_lab_view(
    ui: &mut Ui,
    engine: &mut LabEngine,
    t_cfg: &TransportConfig,
    netem_cfg: &NetemConfig,
    playback_speed: &mut f32,
    selected: &mut Option<u64>,
    synth: usize,
) {
    let full = ui.max_rect();
    let bar = Rect::from_min_size(full.left_top(), vec2(full.width(), 56.0));
    transport_bar(ui, bar, engine, t_cfg, netem_cfg, synth, selected, "LAB", t_cfg.mode.label(), Some(playback_speed), None);
    let p = ui.painter().clone();

    // Endpoint row
    let ep = Rect::from_min_size(bar.left_bottom(), vec2(full.width(), 72.0));
    let box_w = 144.0;
    for (i, (name, addr)) in [("SENDER", "127.0.0.1:9000"), ("RECEIVER", "127.0.0.1:9001")].iter().enumerate() {
        let x = if i == 0 { ep.left() + 32.0 } else { ep.right() - 32.0 - box_w };
        let r = Rect::from_min_size(pos2(x, ep.top() + 14.0), vec2(box_w, 46.0));
        p.rect_filled(r, 0.0, alpha(EMBER, 28));
        paint_spaced(&p, pos2(r.center().x, r.top() + 16.0), Align2::CENTER_CENTER, name, fm(12.0), HI, 0.08);
        p.text(pos2(r.center().x, r.top() + 34.0), Align2::CENTER_CENTER, addr, f(10.0), DIM);
    }
    let fwd = &netem_cfg.forward;
    let bw = if fwd.bandwidth_kbps >= 1000.0 { format!("{} Mbit/s", fwd.bandwidth_kbps / 1000.0) } else { format!("{:.0} kbit/s", fwd.bandwidth_kbps) };
    let l1 = format!("◂ {bw} · {:.0} ms ±{:.0} · loss {}% · bit-flip {}% ▸", fwd.latency_ms, fwd.jitter_ms, fwd.loss_pct, fwd.corruption_pct);
    let ser = if fwd.bandwidth_kbps > 0.0 { 1052.0 * 8.0 / fwd.bandwidth_kbps } else { 1.0 };
    let bdp = (fwd.latency_ms * 2.0 / ser).max(1.0);
    p.text(pos2(ep.center().x, ep.top() + 28.0), Align2::CENTER_CENTER, l1, f(11.5), TEXT);
    p.text(pos2(ep.center().x, ep.top() + 50.0), Align2::CENTER_CENTER, format!("BDP ≈ {bdp:.0} pkts · window {}", t_cfg.window_size), f(10.5), DIM);

    let chart_h = 184.0;
    let strips_h = 132.0;
    let diag = Rect::from_min_max(
        pos2(full.left(), ep.bottom()),
        pos2(full.right(), (full.bottom() - chart_h - strips_h).max(ep.bottom() + 200.0)),
    );
    let strips = Rect::from_min_size(diag.left_bottom(), vec2(full.width(), strips_h));
    let chart_r = Rect::from_min_max(strips.left_bottom(), full.right_bottom());

    draw_time_space(ui, diag, engine, netem_cfg, selected);
    draw_window_strips(ui, strips, engine, t_cfg, synth);
    draw_inflight_chart(ui, chart_r, engine);
}

fn draw_time_space(ui: &mut Ui, rect: Rect, engine: &LabEngine, netem: &NetemConfig, selected: &mut Option<u64>) {
    let resp = ui.interact(rect, ui.id().with("tsd"), Sense::click());
    let p = ui.painter_at(rect);
    let sx = rect.left() + 104.0;
    let rx = rect.right() - 104.0;
    vline(&p, sx, rect.top(), rect.bottom(), alpha(LN2, 120));
    vline(&p, rx, rect.top(), rect.bottom(), alpha(LN2, 120));

    if engine.packets.is_empty() {
        p.text(rect.center(), Align2::CENTER_CENTER, "Press ▶ to run a live UDP session through protoforge-netem", f(12.0), DIM);
        return;
    }
    let span = 300.0_f64;
    let t1 = engine.packets.iter().rev().take(40).map(|e| e.send_time_ms).fold(0.0_f64, f64::max) + 20.0;
    let t0 = (t1 - span).max(0.0);
    let span = (t1 - t0).max(span.min(t1));
    let top = rect.top() + 6.0;
    let h = rect.height() - 12.0;
    let y_of = |t: f64| top + ((t - t0) / span) as f32 * h;

    let mut g = (t0 / 100.0).ceil() * 100.0;
    while g <= t1 {
        let y = y_of(g);
        p.extend(Shape::dashed_line(&[pos2(rect.left() + 8.0, y), pos2(rect.right() - 8.0, y)], Stroke::new(1.0_f32, alpha(LN2, 160)), 3.0, 5.0));
        p.text(pos2(rect.left() + 8.0, y - 1.0), Align2::LEFT_BOTTOM, format!("{:.3}s", g / 1000.0), f(10.0), DIM);
        g += 100.0;
    }

    let click = resp.clicked().then(|| resp.interact_pointer_pos()).flatten();
    let mut best: Option<(f32, u64)> = None;
    let lat = netem.forward.latency_ms.max(5.0);
    for ev in engine.packets.iter().rev().take(900) {
        let lost = ev.status == PacketStatus::Dropped;
        let arr = if lost || ev.arrive_time_ms <= ev.send_time_ms { ev.send_time_ms + lat } else { ev.arrive_time_ms };
        if arr < t0 || ev.send_time_ms > t1 {
            continue;
        }
        let (x1, x2) = match ev.direction {
            PacketDirection::SenderToReceiver => (sx, rx),
            PacketDirection::ReceiverToSender => (rx, sx),
        };
        let (a, b) = (pos2(x1, y_of(ev.send_time_ms)), pos2(x2, y_of(arr)));
        let col = line_color(ev);
        let is_sel = *selected == Some(ev.id);
        let end = if lost { a + (b - a) * 0.52 } else { b };
        let a_col = if is_sel { col } else { alpha(col, 120) };
        p.line_segment([a, end], Stroke::new(if is_sel { 2.4_f32 } else { 1.0_f32 }, a_col));
        if lost {
            let s = 5.0;
            let st = Stroke::new(1.8_f32, RED);
            p.line_segment([end + vec2(-s, -s), end + vec2(s, s)], st);
            p.line_segment([end + vec2(-s, s), end + vec2(s, -s)], st);
        }
        let label = if ev.packet.pkt_type == PacketType::Ack { format!("A{}", ev.packet.ack) } else { format!("#{}", ev.packet.seq) };
        let lc = if is_sel { HI } else { col };
        if ev.direction == PacketDirection::SenderToReceiver {
            let mut s = label;
            if ev.rtx_attempt > 0 {
                s += " ↻";
            }
            p.text(pos2(sx - 8.0, a.y), Align2::RIGHT_CENTER, s, f(10.5), lc);
        } else {
            p.text(pos2(rx + 10.0, a.y), Align2::LEFT_CENTER, label, f(10.5), lc);
        }
        if let Some(cp) = click {
            let ab = b - a;
            let t = ((cp - a).dot(ab) / ab.length_sq().max(1.0)).clamp(0.0, 1.0);
            let d = (a + ab * t - cp).length();
            if d < 7.0 && best.is_none_or(|(bd, _)| d < bd) {
                best = Some((d, ev.id));
            }
        }
    }
    if let Some((_, id)) = best {
        *selected = Some(id);
    }

    let items = [("DATA", BLUE), ("ACK", GREEN), ("RETX", YELLOW), ("LOST", RED), ("CRC FAIL", LILAC)];
    let lw: f32 = items.iter().map(|(l, _)| l.len() as f32 * 7.6 + 34.0).sum::<f32>() + 14.0;
    let lr = Rect::from_min_size(pos2(rect.right() - lw - 12.0, rect.bottom() - 46.0), vec2(lw, 34.0));
    p.rect_filled(lr, 0.0, alpha(PANEL, 240));
    let mut x = lr.left() + 16.0;
    for (l, c) in items {
        p.rect_filled(Rect::from_center_size(pos2(x + 4.0, lr.center().y), vec2(8.0, 8.0)), 0.0, c);
        p.text(pos2(x + 14.0, lr.center().y), Align2::LEFT_CENTER, l, f(11.0), DIM);
        x += l.len() as f32 * 7.6 + 34.0;
    }
}

fn draw_window_strips(ui: &mut Ui, rect: Rect, engine: &LabEngine, t_cfg: &TransportConfig, synth: usize) {
    let p = ui.painter_at(rect);
    let m = engine.metrics.back();
    let inflight = m.map_or(0, |m| m.in_flight);
    let win = m.map_or(t_cfg.window_size, |m| m.effective_window).max(1);
    let base = engine.stats.segments_acked as usize;
    let next = base + inflight;
    let total = if engine.stats.segments_total > 0 { engine.stats.segments_total as usize } else { synth };
    let ooo = engine.packets.iter().rev().take(40).filter(|e| e.status == PacketStatus::OutOfOrder).count();

    let x0 = rect.left() + 104.0;
    let pitch = 20.0;
    let cells = (((rect.right() - 20.0 - x0) / pitch) as usize).clamp(8, 48);
    let first = base.saturating_sub(3);

    for (row, (name, sub, col)) in [("SENDER", "WINDOW", EMBER), ("RECEIVER", "BUFFER", GREEN)].iter().enumerate() {
        let y = rect.top() + 22.0 + row as f32 * 54.0;
        p.text(pos2(rect.left() + 24.0, y + 14.0), Align2::LEFT_CENTER, name, f(12.0), *col);
        p.text(pos2(rect.left() + 24.0, y + 31.0), Align2::LEFT_CENTER, sub, f(10.0), DIM);
        for c in 0..cells {
            let seq = first + c;
            let r = Rect::from_min_size(pos2(x0 + c as f32 * pitch, y + 8.0), vec2(pitch - 4.0, 24.0));
            let (fill, stroke) = if row == 0 {
                if seq < base {
                    (alpha(BLUE, 55), alpha(BLUE, 130))
                } else if seq < next {
                    (YELLOW, YELLOW)
                } else if seq < base + win {
                    (Color32::TRANSPARENT, alpha(YELLOW, 90))
                } else {
                    (Color32::TRANSPARENT, LN2)
                }
            } else if seq < base {
                (alpha(GREEN, 50), alpha(GREEN, 130))
            } else if seq == base && seq < total {
                (Color32::TRANSPARENT, RED)
            } else {
                (Color32::TRANSPARENT, LN2)
            };
            p.rect_filled(r, 0.0, fill);
            p.rect_stroke(r, 0.0, Stroke::new(1.0_f32, alpha(stroke, 150)));
            if row == 0 && c % 4 == 0 && r.right() < rect.right() - 230.0 {
                p.text(pos2(r.center().x, y - 1.0), Align2::CENTER_CENTER, seq.to_string(), f(9.5), DIM);
            }
        }
        if row == 0 {
            let bs = base.saturating_sub(first);
            let bx0 = x0 + bs as f32 * pitch;
            let bx1 = bx0 + (win.min(cells.saturating_sub(bs))) as f32 * pitch - 3.0;
            let by = y + 4.0;
            let st = Stroke::new(1.5_f32, EMBER);
            p.line_segment([pos2(bx0, by), pos2(bx1, by)], st);
            p.line_segment([pos2(bx0, by), pos2(bx0, by + 5.0)], st);
            p.line_segment([pos2(bx1, by), pos2(bx1, by + 5.0)], st);
            p.text(pos2(rect.right() - 24.0, y - 2.0), Align2::RIGHT_CENTER, format!("base {base} next {next} win {win}"), f(11.0), TEXT);
        } else {
            p.text(pos2(rect.right() - 24.0, y + 2.0), Align2::RIGHT_CENTER, format!("rexp {base} buf {ooo}"), f(11.0), TEXT);
        }
    }
}

fn draw_inflight_chart(ui: &mut Ui, rect: Rect, engine: &LabEngine) {
    let p = ui.painter().clone();
    let inflight: Vec<(f64, f64)> = engine.metrics.iter().map(|m| (m.time_s, m.in_flight as f64)).collect();
    let limit: Vec<(f64, f64)> = engine.metrics.iter().map(|m| (m.time_s, m.effective_window as f64)).collect();
    let tmax = engine.metrics.back().map_or(2.4, |m| m.time_s).max(2.4);
    let ymax = limit.iter().chain(inflight.iter()).map(|p| p.1).fold(4.0, f64::max);
    let ymax = ((ymax / 2.0).ceil() * 2.0 + 2.0).max(6.0);

    let mut x = rect.left() + 24.0;
    let cy = rect.top() + 24.0;
    let w = paint_spaced(&p, pos2(x, cy), Align2::LEFT_CENTER, "PACKETS IN FLIGHT vs WINDOW LIMIT", fm(11.5), HI, 0.1);
    x += w + 32.0;
    let li = engine.metrics.back().map_or(0, |m| m.in_flight);
    let ll = engine.metrics.back().map_or(0, |m| m.effective_window);
    for (lbl, c) in [(format!("IN-FLIGHT {li}"), BLUE), (format!("LIMIT {ll}"), YELLOW)] {
        p.rect_filled(Rect::from_center_size(pos2(x + 4.0, cy), vec2(9.0, 9.0)), 0.0, c);
        p.text(pos2(x + 16.0, cy), Align2::LEFT_CENTER, &lbl, f(11.5), DIM);
        x += lbl.chars().count() as f32 * 7.7 + 46.0;
    }
    let plot = Rect::from_min_max(pos2(rect.left() + 12.0, rect.top() + 42.0), pos2(rect.right() - 12.0, rect.bottom() - 8.0));
    chart(
        ui,
        plot,
        &[Series::line(&inflight, BLUE).fill(alpha(BLUE, 36)).step(), Series::line(&limit, YELLOW).dashed()],
        &ChartSpec {
            x: (0.0, tmax),
            y: (0.0, ymax),
            y_ticks: 3,
            x_ticks: 3,
            vgrid: false,
            x_fmt: &|v| if v == 0.0 { "0".into() } else { format!("{v:.1}s") },
            y_fmt: &|v| format!("{v:.0}"),
            cursor_x: engine.metrics.back().map(|m| m.time_s),
            left: 40.0,
            bottom: 22.0,
        },
    );
}

// ───────────────────────── Transfer ─────────────────────────

fn kib(bytes: u64) -> String {
    if bytes >= 1024 * 1024 {
        format!("{:.0} MiB", bytes as f64 / 1_048_576.0)
    } else {
        format!("{} KiB", (bytes as f64 / 1024.0).ceil())
    }
}

pub fn render_transfer_view(
    ui: &mut Ui,
    engine: &mut LabEngine,
    t_cfg: &TransportConfig,
    netem_cfg: &NetemConfig,
    selected_file: &mut Option<PathBuf>,
    custom_path_input: &mut String,
) {
    let full = ui.max_rect();
    let bar = Rect::from_min_size(full.left_top(), vec2(full.width(), 56.0));
    let mut none = None;
    let file = selected_file.clone().filter(|p| p.exists());
    transport_bar(ui, bar, engine, t_cfg, netem_cfg, 0, &mut none, "TRANSFER", &mode_crumb(t_cfg), None, file);

    let body = Rect::from_min_max(bar.left_bottom() + vec2(24.0, 24.0), full.right_bottom() - vec2(24.0, 24.0));
    let left_w = (body.width() * 0.37).clamp(340.0, 440.0);
    let left = Rect::from_min_size(body.left_top(), vec2(left_w, body.height()));
    let right = Rect::from_min_max(pos2(left.right() + 24.0, body.top()), body.right_bottom());

    region(ui, left, |ui| {
        let samples = ["samples/sample_text.txt", "samples/sample_binary.bin", "samples/sample_telemetry.json"];
        kit::panel(ui, true, |ui| {
            kit::panel_title(ui, "OUTBOUND QUEUE", "1 segment = 1 KiB");
            for path_str in samples {
                let pth = PathBuf::from(path_str);
                let exists = pth.exists();
                let size = std::fs::metadata(&pth).map_or(0, |m| m.len());
                let is_sel = selected_file.as_ref() == Some(&pth);
                let name = pth.file_name().map_or(String::new(), |n| n.to_string_lossy().into_owned());
                let ext = pth.extension().map_or(String::new(), |e| e.to_string_lossy().to_uppercase());
                let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 72.0), Sense::click());
                let status = if !exists {
                    ("not found", RED)
                } else if is_sel && engine.running {
                    ("transferring", EMBER)
                } else if is_sel && engine.stats.integrity_verified {
                    ("verified", GREEN)
                } else {
                    ("queued", DIM)
                };
                let segs = size.div_ceil(1024);
                let sub = format!("{segs} segments · ");
                let sw = tw(ui, &sub, f(11.5));
                let p = ui.painter();
                if is_sel {
                    p.rect_filled(r, 0.0, alpha(EMBER, 22));
                    p.rect_filled(Rect::from_min_size(r.left_top(), vec2(2.0, r.height())), 0.0, EMBER);
                } else if resp.hovered() {
                    p.rect_filled(r, 0.0, alpha(Color32::WHITE, 6));
                }
                let badge = Rect::from_min_size(pos2(r.left() + 20.0, r.top() + 15.0), vec2(42.0, 42.0));
                p.rect_filled(badge, 0.0, PANEL_ALT);
                p.text(badge.center(), Align2::CENTER_CENTER, &ext, f(9.0), EMBER);
                p.text(pos2(r.left() + 78.0, r.top() + 25.0), Align2::LEFT_CENTER, &name, fm(13.5), HI);
                p.text(pos2(r.left() + 78.0, r.top() + 49.0), Align2::LEFT_CENTER, &sub, f(11.5), DIM);
                p.text(pos2(r.left() + 78.0 + sw, r.top() + 49.0), Align2::LEFT_CENTER, status.0, f(11.5), status.1);
                p.text(pos2(r.right() - 20.0, r.top() + 25.0), Align2::RIGHT_CENTER, kib(size), f(12.0), DIM);
                if resp.clicked() && exists {
                    *selected_file = Some(pth);
                }
            }
        });
        ui.add_space(16.0);
        kit::panel(ui, true, |ui| {
            kit::panel_title(ui, "INTEGRITY", "");
            let st = &engine.stats;
            let rows: [(&str, Vec<(String, Color32)>); 3] = [
                ("segments verified", vec![(st.segments_acked.to_string(), GREEN), (format!(" / {}", st.segments_total), DIM)]),
                ("crc32 failures", vec![(st.crc_failures.to_string(), LILAC), (" (retransmitted)".into(), DIM)]),
                (
                    "reassembled sha256",
                    if st.integrity_verified {
                        vec![(format!("VERIFIED {}", st.sha256_actual.get(..16).unwrap_or(&st.sha256_actual)), GREEN)]
                    } else if engine.running {
                        vec![("pending…".into(), DIM)]
                    } else {
                        vec![("idle".into(), DIM)]
                    },
                ),
            ];
            ui.add_space(4.0);
            for (k, parts) in rows {
                let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 34.0), Sense::hover());
                let p = ui.painter();
                p.text(pos2(r.left() + 24.0, r.center().y), Align2::LEFT_CENTER, k, f(12.5), DIM);
                let mut x = r.left() + 24.0 + 19.0 * 8.2 + 12.0;
                for (t, c) in parts {
                    p.text(pos2(x, r.center().y), Align2::LEFT_CENTER, &t, f(12.5), c);
                    x += t.chars().count() as f32 * 8.2;
                }
            }
            if let Some(err) = &engine.last_error {
                let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 22.0), Sense::hover());
                ui.painter().text(pos2(r.left() + 20.0, r.center().y), Align2::LEFT_CENTER, format!("error: {err}"), f(11.5), RED);
            }
            ui.add_space(16.0);
        });
        ui.add_space(24.0);
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing = vec2(16.0, 0.0);
            let can = selected_file.as_ref().is_some_and(|p| p.exists());
            if kit::button(ui, "START TRANSFER", BtnKind::Primary, true, can && !engine.running).clicked() {
                engine.start_session(t_cfg.clone(), netem_cfg.clone(), selected_file.clone(), 0);
            }
            if kit::button(ui, "ABORT", BtnKind::Plain, false, engine.running).clicked() {
                engine.abort();
            }
        });
        ui.add_space(24.0);
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing = vec2(12.0, 0.0);
            kit::spaced(ui, "PATH", 10.0, DIM, 0.14);
            ui.add(
                egui::TextEdit::singleline(custom_path_input)
                    .font(f(11.0))
                    .hint_text(egui::RichText::new("custom file…").font(f(11.0)).color(MUTE))
                    .desired_width(210.0),
            );
            if kit::chip(ui, "SELECT", false).clicked() && !custom_path_input.trim().is_empty() {
                *selected_file = Some(PathBuf::from(custom_path_input.trim()));
            }
        });
    });

    region(ui, right, |ui| {
        let st = engine.stats.clone();
        kit::panel(ui, true, |ui| {
            let pct = if st.segments_total > 0 { f64::from(st.segments_acked) / f64::from(st.segments_total) * 100.0 } else { 0.0 };
            let retx_pct = if st.packets_sent > 0 { st.retransmissions as f64 / st.packets_sent as f64 * 100.0 } else { 0.0 };
            let eta = if st.goodput_kbps > 0.0 && st.segments_total > 0 {
                let left = f64::from(st.segments_total.saturating_sub(st.segments_acked)) * 1024.0 * 8.0 / 1000.0;
                format!("{:.1}", left / st.goodput_kbps)
            } else {
                "—".into()
            };
            let retx_unit = format!("({retx_pct:.1}%)");
            let tiles: [(&str, String, &str); 6] = [
                ("PROGRESS", format!("{pct:.1}"), "%"),
                ("GOODPUT", format!("{:.0}", st.goodput_kbps), "kbit/s"),
                ("ELAPSED", format!("{:.2}", st.duration_s), "s"),
                ("SENT", st.packets_sent.to_string(), "pkts"),
                ("RETRANSMITS", st.retransmissions.to_string(), &retx_unit),
                ("ETA", eta, "s"),
            ];
            let w = ui.available_width();
            let (r, _) = ui.allocate_exact_size(vec2(w, 176.0), Sense::hover());
            for (i, (lab, val, unit)) in tiles.iter().enumerate() {
                let (cx, cy) = (i % 3, i / 3);
                let cell = Rect::from_min_size(pos2(r.left() + cx as f32 * w / 3.0, r.top() + cy as f32 * 88.0), vec2(w / 3.0, 88.0));
                let vw = tw(ui, val, fm(24.0));
                let p = ui.painter();
                paint_spaced(p, cell.left_top() + vec2(24.0, 26.0), Align2::LEFT_CENTER, lab, f(10.5), DIM, 0.16);
                p.text(cell.left_top() + vec2(24.0, 58.0), Align2::LEFT_CENTER, val, fm(24.0), HI);
                p.text(cell.left_top() + vec2(30.0 + vw, 62.0), Align2::LEFT_CENTER, unit, f(11.0), DIM);
            }
            let (pr, _) = ui.allocate_exact_size(vec2(w, 60.0), Sense::hover());
            let p = ui.painter();
            let bar = Rect::from_min_max(pr.left_top() + vec2(24.0, 8.0), pr.right_bottom() - vec2(24.0, 24.0));
            p.rect_filled(bar, 0.0, PANEL_ALT);
            let frac = (pct / 100.0).clamp(0.0, 1.0) as f32;
            let inner = bar.shrink(4.0);
            let n = (inner.width() / 9.0) as usize;
            for i in 0..n {
                if (i as f32 + 0.5) / n as f32 <= frac {
                    p.rect_filled(Rect::from_min_size(pos2(inner.left() + i as f32 * 9.0, inner.top()), vec2(7.0, inner.height())), 0.0, EMBER);
                }
            }
        });
        ui.add_space(24.0);

        let avail_h = ui.max_rect().bottom() - ui.cursor().top();
        kit::panel(ui, true, |ui| {
            let total = st.segments_total.max(1) as usize;
            let cols_n = ((total as f32 * 3.0).sqrt().ceil() as usize).clamp(10, 40).min(total.max(1));
            let rows_n = total.div_ceil(cols_n);
            kit::panel_title(ui, "SEGMENT MAP", &format!("{total} segments · {cols_n} × {rows_n}"));
            let w = ui.available_width();
            let pitch = ((w - 48.0) / cols_n as f32).min(((avail_h - 120.0) / rows_n as f32).max(8.0)).min(30.0);
            let (r, _) = ui.allocate_exact_size(vec2(w, rows_n as f32 * pitch + 48.0), Sense::hover());
            let p = ui.painter();
            let mut retx = vec![0u32; total];
            for ev in &engine.packets {
                if ev.packet.pkt_type == PacketType::Data && (ev.packet.seq as usize) < total {
                    let s = ev.packet.seq as usize;
                    retx[s] = retx[s].max(ev.rtx_attempt);
                }
            }
            let acked = st.segments_acked as usize;
            let infl = engine.metrics.back().map_or(0, |m| m.in_flight);
            let pending = Color32::from_rgb(0x24, 0x2E, 0x42);
            for (i, rt) in retx.iter().enumerate() {
                let (cx, cy) = (i % cols_n, i / cols_n);
                let cr = Rect::from_min_size(r.left_top() + vec2(24.0 + cx as f32 * pitch, 8.0 + cy as f32 * pitch), vec2(pitch - 4.0, pitch - 4.0));
                let col = if i < acked {
                    match rt {
                        0 => BLUE,
                        1 => YELLOW,
                        _ => RED,
                    }
                } else if i < acked + infl {
                    Color32::WHITE
                } else {
                    pending
                };
                p.rect_filled(cr, 0.0, col);
            }
            let (lr, _) = ui.allocate_exact_size(vec2(w, 52.0), Sense::hover());
            let p = ui.painter();
            let mut x = lr.left() + 24.0;
            for (c, l) in [(pending, "pending"), (Color32::WHITE, "in flight"), (BLUE, "acked ×1"), (YELLOW, "needed 1 retx"), (RED, "≥ 2 retx")] {
                p.rect_filled(Rect::from_center_size(pos2(x + 4.0, lr.center().y), vec2(9.0, 9.0)), 0.0, c);
                p.text(pos2(x + 16.0, lr.center().y), Align2::LEFT_CENTER, l, f(12.0), DIM);
                x += l.chars().count() as f32 * 7.9 + 38.0;
            }
        });
    });
}

// ───────────────────────── Packets ─────────────────────────

pub fn render_packets_view(ui: &mut Ui, engine: &LabEngine, filter: &mut PacketFilter, search: &mut String, selected: &mut Option<u64>) {
    let full = ui.max_rect();
    let bar = Rect::from_min_size(full.left_top(), vec2(full.width(), 56.0));
    let p = ui.painter().clone();
    p.rect_filled(bar, 0.0, P0);
    let cy = bar.center().y;
    let mut x = bar.left() + 24.0;
    let w = paint_spaced(&p, pos2(x, cy), Align2::LEFT_CENTER, "FILTER", f(10.5), DIM, 0.16);
    x += w + 16.0;
    let ib = Rect::from_min_size(pos2(x, cy - 16.0), vec2(200.0, 32.0));
    p.rect_filled(ib, 0.0, PANEL_ALT);
    region(ui, ib.shrink2(vec2(8.0, 0.0)), |ui| {
        ui.visuals_mut().widgets.inactive.bg_fill = Color32::TRANSPARENT;
        ui.add(
            egui::TextEdit::singleline(search)
                .frame(false)
                .font(f(12.0))
                .hint_text(egui::RichText::new("type: data | ack | retx").font(f(12.0)).color(DIM))
                .desired_width(ib.width() - 16.0)
                .vertical_align(egui::Align::Center)
                .margin(vec2(0.0, 6.0)),
        );
    });
    x = ib.right() + 16.0;
    for (label, fl) in [
        ("ALL", PacketFilter::All),
        ("DATA", PacketFilter::Data),
        ("ACK", PacketFilter::Ack),
        ("RETX", PacketFilter::Retx),
        ("LOST", PacketFilter::Lost),
        ("CRC", PacketFilter::Crc),
    ] {
        let cw = spaced_width(ui, label, 10.0, 0.1) + 24.0;
        region(ui, Rect::from_min_size(pos2(x, cy - 14.0), vec2(cw, 28.0)), |ui| {
            if kit::chip(ui, label, *filter == fl).clicked() {
                *filter = fl;
            }
        });
        x += cw + 8.0;
    }

    let q = search.to_lowercase();
    let q = q.strip_prefix("type:").map_or(q.clone(), |s| s.trim().to_string());
    let pass = |ev: &PacketEvent| -> bool {
        let ok = match *filter {
            PacketFilter::All => true,
            PacketFilter::Data => ev.packet.pkt_type == PacketType::Data,
            PacketFilter::Ack => ev.packet.pkt_type == PacketType::Ack,
            PacketFilter::Retx => ev.status == PacketStatus::Retransmitted || ev.packet.flags.contains(PacketFlags::RTX),
            PacketFilter::Lost => ev.status == PacketStatus::Dropped,
            PacketFilter::Crc => ev.status == PacketStatus::Corrupted,
        };
        ok && (q.is_empty()
            || q.split('|').any(|t| {
                let t = t.trim();
                !t.is_empty() && (ev.info.to_lowercase().contains(t) || ev.packet.pkt_type.as_str().to_lowercase().contains(t) || ev.packet.seq.to_string() == t)
            }))
    };
    let rows: Vec<&PacketEvent> = engine.packets.iter().filter(|e| pass(e)).collect();
    paint_spaced(
        &p,
        pos2(bar.right() - 14.0, cy),
        Align2::RIGHT_CENTER,
        &format!("{} / {}", fmt_int(rows.len()), fmt_int(engine.packets.len())),
        f(11.0),
        DIM,
        0.02,
    );

    let cols = [24.0, 84.0, 174.0, 204.0, 280.0, 340.0, 400.0, 456.0, 520.0, 612.0];
    let head = Rect::from_min_size(bar.left_bottom(), vec2(full.width(), 48.0));
    for (c, t) in cols.iter().zip(["NO.", "TIME MS", "", "TYPE", "SEQ", "ACK", "WIN", "LEN", "FLAGS", "INFO"]) {
        paint_spaced(&p, pos2(head.left() + c, head.center().y), Align2::LEFT_CENTER, t, f(10.5), DIM, 0.16);
    }

    let list = Rect::from_min_max(head.left_bottom(), full.right_bottom());
    region(ui, list, |ui| {
        let row_h = 30.0;
        egui::ScrollArea::vertical()
            .auto_shrink([false, false])
            .stick_to_bottom(engine.running)
            .show_rows(ui, row_h, rows.len(), |ui, range| {
                for i in range {
                    let ev = rows[i];
                    let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width(), row_h), Sense::click());
                    let p = ui.painter();
                    let is_sel = *selected == Some(ev.id);
                    if is_sel {
                        p.rect_filled(r, 0.0, alpha(EMBER, 26));
                        p.rect_filled(Rect::from_min_size(r.left_top(), vec2(3.0, r.height())), 0.0, EMBER);
                    } else if resp.hovered() {
                        p.rect_filled(r, 0.0, alpha(Color32::WHITE, 8));
                    }
                    let col = line_color(ev);
                    let is_ack = ev.packet.pkt_type == PacketType::Ack;
                    let lost = ev.status == PacketStatus::Dropped;
                    let base = if lost { RED } else { TEXT };
                    let cy = r.center().y;
                    let dash = |v: String, on: bool| if on { v } else { "—".to_string() };
                    let put = |c: usize, s: &str, color: Color32| {
                        p.text(pos2(r.left() + cols[c], cy), Align2::LEFT_CENTER, s, f(12.0), color);
                    };
                    put(0, &ev.id.to_string(), if is_sel { HI } else { DIM });
                    put(1, &format!("{:.2}", ev.send_time_ms), base);
                    put(2, if is_ack { "←" } else { "→" }, if lost { RED } else { col });
                    put(3, ev.packet.pkt_type.as_str(), col);
                    put(4, &dash(ev.packet.seq.to_string(), !is_ack), if ev.rtx_attempt > 0 || lost { col } else { YELLOW });
                    put(5, &dash(ev.packet.ack.to_string(), is_ack), base);
                    put(6, &dash(ev.packet.wnd.to_string(), is_ack), base);
                    put(7, &ev.packet.payload.len().to_string(), base);
                    let fl = ev.packet.flags.label();
                    put(8, if fl == "-" { "—" } else { &fl }, if lost { RED } else { DIM });
                    let maxc = (((r.width() - cols[9] - 10.0) / 7.9) as usize).max(8);
                    let mut info = ev.info.clone();
                    if info.chars().count() > maxc {
                        info = info.chars().take(maxc - 1).collect::<String>() + "…";
                    }
                    put(9, &info, if lost || ev.rtx_attempt > 0 { col } else { TEXT });
                    if resp.clicked() {
                        *selected = Some(ev.id);
                    }
                }
            });
    });
}

// ───────────────────────── Metrics ─────────────────────────

pub fn render_metrics_view(ui: &mut Ui, engine: &mut LabEngine, t_cfg: &TransportConfig, netem_cfg: &NetemConfig, synth: usize) {
    let full = ui.max_rect();
    let bar = Rect::from_min_size(full.left_top(), vec2(full.width(), 56.0));
    let mut none = None;
    transport_bar(ui, bar, engine, t_cfg, netem_cfg, synth, &mut none, "METRICS", &mode_crumb(t_cfg), None, None);

    let last = engine.metrics.back().cloned();
    let m = |f: &dyn Fn(&protoforge_core::MetricSample) -> f64| last.as_ref().map_or(0.0, f);
    let peak = engine.metrics.iter().map(|x| x.goodput_kbps).fold(0.0, f64::max);
    let link = netem_cfg.forward.bandwidth_kbps;
    let tiles: [(&str, String, &str, String); 6] = [
        ("GOODPUT", format!("{:.0}", m(&|x| x.goodput_kbps)), "kbit/s", format!("link {link:.0} · peak {peak:.0}")),
        ("SRTT", format!("{:.1}", m(&|x| x.srtt_ms)), "ms", format!("last {:.1}", m(&|x| x.last_rtt_ms))),
        ("RTO", format!("{:.0}", m(&|x| x.rto_ms)), "ms", format!("≈ {:.1}× srtt", m(&|x| if x.srtt_ms > 0.0 { x.rto_ms / x.srtt_ms } else { 0.0 }))),
        ("CWND", format!("{:.1}", m(&|x| x.cwnd)), "pkts", format!("ssthresh {:.0}", m(&|x| x.ssthresh.min(9999.0)))),
        ("RETX RATE", format!("{:.1}", m(&|x| x.retx_rate_pct)), "%", format!("{} retransmits", engine.stats.retransmissions)),
        ("DROPS", format!("{}", m(&|x| x.drops_total as f64) as u64), "pkts", format!("net {} · crc {}", engine.stats.drops, m(&|x| x.crc_failures as f64) as u64)),
    ];
    let strip = Rect::from_min_size(bar.left_bottom(), vec2(full.width(), 112.0));
    let p = ui.painter().clone();
    let tile_w = strip.width() / 6.0;
    for (i, (lab, val, unit, det)) in tiles.iter().enumerate() {
        let c = Rect::from_min_size(strip.left_top() + vec2(i as f32 * tile_w, 0.0), vec2(tile_w, 112.0));
        paint_spaced(&p, c.left_top() + vec2(24.0, 28.0), Align2::LEFT_CENTER, lab, f(10.5), DIM, 0.16);
        p.text(c.left_top() + vec2(24.0, 60.0), Align2::LEFT_CENTER, val, fm(24.0), HI);
        let vw = tw(ui, val, fm(24.0));
        p.text(c.left_top() + vec2(30.0 + vw, 65.0), Align2::LEFT_CENTER, unit, f(11.5), DIM);
        p.text(c.left_top() + vec2(24.0, 92.0), Align2::LEFT_CENTER, det, f(11.5), DIM);
    }

    let body = Rect::from_min_max(strip.left_bottom() + vec2(24.0, 8.0), full.right_bottom() - vec2(24.0, 24.0));
    let gap = 16.0;
    let cw = (body.width() - gap) / 2.0;
    let ch = (body.height() - gap) / 2.0;
    let tmax = engine.metrics.back().map_or(9.0, |x| x.time_s).max(1.0);
    let ser = |f: &dyn Fn(&protoforge_core::MetricSample) -> f64| -> Vec<(f64, f64)> { engine.metrics.iter().map(|x| (x.time_s, f(x))).collect() };
    let gp = ser(&|x| x.goodput_kbps);
    let srtt = ser(&|x| x.srtt_ms);
    let rtt = ser(&|x| x.last_rtt_ms);
    let rto = ser(&|x| x.rto_ms);
    let cwnd = ser(&|x| x.cwnd.min(9999.0));
    let ssth = ser(&|x| x.ssthresh.min(1000.0));
    let infl = ser(&|x| x.in_flight as f64);
    let queue = ser(&|x| x.queue_delay_ms);
    let retxs = ser(&|x| x.retx_rate_pct);
    let link_line: Vec<(f64, f64)> = vec![(0.0, link), (tmax, link)];
    let nice = |v: f64| -> f64 {
        if v <= 0.0 {
            return 4.0;
        }
        let p10 = 10f64.powf(v.log10().floor());
        [1.0, 1.5, 2.0, 3.0, 4.0, 5.0, 7.5, 10.0].iter().map(|m| m * p10).find(|m| *m >= v).unwrap_or(10.0 * p10)
    };
    let fmax = |a: &[&Vec<(f64, f64)>]| a.iter().flat_map(|s| s.iter().map(|p| p.1)).fold(0.0, f64::max);
    let xf = |v: f64| format!("{v:.1}s");
    let yf = |v: f64| if v >= 10.0 || v == 0.0 { format!("{v:.0}") } else { format!("{v:.1}") };

    let quad = |i: usize| Rect::from_min_size(body.left_top() + vec2((i % 2) as f32 * (cw + gap), (i / 2) as f32 * (ch + gap)), vec2(cw, ch));
    let panel_chart = |ui: &mut Ui, r: Rect, title: &str, legend: Vec<(String, Color32)>, series: Vec<Series>, ymax: f64| {
        let p = ui.painter().clone();
        p.rect_filled(r, 0.0, PANEL);
        kit::corner_ticks(&p, r);
        let cy = r.top() + 30.0;
        let mut x = r.left() + 24.0;
        let w = paint_spaced(&p, pos2(x, cy), Align2::LEFT_CENTER, title, fm(11.5), HI, 0.1);
        x += w + 22.0;
        for (l, c) in legend {
            p.rect_filled(Rect::from_center_size(pos2(x + 4.0, cy), vec2(9.0, 9.0)), 0.0, c);
            p.text(pos2(x + 16.0, cy), Align2::LEFT_CENTER, &l, f(11.5), DIM);
            x += l.chars().count() as f32 * 7.7 + 42.0;
        }
        let plot = Rect::from_min_max(pos2(r.left() + 12.0, r.top() + 52.0), pos2(r.right() - 12.0, r.bottom() - 12.0));
        chart(
            ui,
            plot,
            &series,
            &ChartSpec { x: (0.0, tmax), y: (0.0, ymax), y_ticks: 4, x_ticks: 5, vgrid: false, x_fmt: &xf, y_fmt: &yf, cursor_x: None, left: 46.0, bottom: 24.0 },
        );
    };
    let lastv = |s: &Vec<(f64, f64)>| s.last().map_or(0.0, |p| p.1);

    let ymax_gp = nice((link.max(fmax(&[&gp])) * 1.1).max(10.0));
    panel_chart(
        ui,
        quad(0),
        "THROUGHPUT",
        vec![(format!("GOODPUT {:.0} kbit/s", lastv(&gp)), BLUE)],
        vec![Series::line(&gp, BLUE).fill(alpha(BLUE, 40)), Series::line(&link_line, RED).dashed()],
        ymax_gp,
    );
    let ymax_rtt = nice((fmax(&[&rto, &rtt, &srtt]) * 1.1).max(10.0));
    panel_chart(
        ui,
        quad(1),
        "ROUND-TRIP TIME",
        vec![(format!("RTO {:.1}ms", lastv(&rto)), YELLOW), (format!("RTT {:.1}ms", lastv(&rtt)), alpha(GREEN, 150)), (format!("SRTT {:.1}ms", lastv(&srtt)), GREEN)],
        vec![Series::line(&rto, YELLOW).dashed(), Series::line(&rtt, alpha(GREEN, 110)), Series::line(&srtt, GREEN)],
        ymax_rtt,
    );
    let ymax_w = nice((fmax(&[&cwnd, &ssth, &infl]) * 1.15).max(4.0));
    panel_chart(
        ui,
        quad(2),
        "SENDER WINDOW",
        vec![(format!("WINDOW {:.0}", lastv(&cwnd)), BLUE), (format!("SSTHRESH {:.0}", lastv(&ssth)), YELLOW), (format!("IN-FLIGHT {:.0}", lastv(&infl)), GREEN)],
        vec![Series::line(&cwnd, BLUE).fill(alpha(BLUE, 22)), Series::line(&ssth, YELLOW).dashed(), Series::line(&infl, GREEN).step()],
        ymax_w,
    );
    let ymax_q = nice((fmax(&[&queue, &retxs]) * 1.1).max(10.0));
    panel_chart(
        ui,
        quad(3),
        "QUEUE & RETRANSMISSION",
        vec![(format!("QUEUE {:.1}ms", lastv(&queue)), LILAC), (format!("RETX {:.1}%", lastv(&retxs)), RED)],
        vec![Series::line(&retxs, RED), Series::line(&queue, LILAC)],
        ymax_q,
    );
}

// ───────────────────────── Benchmarks ─────────────────────────

const BENCH_LOSS: [f64; 7] = [0.0, 1.0, 2.0, 5.0, 10.0, 15.0, 20.0];
const BENCH_PROTOS: [(&str, &str, Color32); 4] = [
    ("STOP-AND-WAIT", "Stop-and-Wait", LILAC),
    ("GO-BACK-N", "Go-Back-N", YELLOW),
    ("SELECTIVE REPEAT", "Selective Repeat", BLUE),
    ("SR + RENO CC", "SR + Reno CC", GREEN),
];

pub fn render_benchmarks_view(
    ui: &mut Ui,
    engine: &mut LabEngine,
    t_cfg: &TransportConfig,
    netem_cfg: &NetemConfig,
    metric: &mut BenchMetric,
    export_status: &mut String,
) {
    let full = ui.max_rect();
    let bar = Rect::from_min_size(full.left_top(), vec2(full.width(), 56.0));
    let p = ui.painter().clone();
    p.rect_filled(bar, 0.0, P0);
    let cy = bar.center().y;
    let total_runs = BENCH_LOSS.len() * BENCH_PROTOS.len();
    let done = engine.benchmark_results.len();

    let mut x = bar.left() + 24.0;
    let run_r = Rect::from_min_size(pos2(x, cy - 18.0), vec2(210.0, 36.0));
    region(ui, run_r, |ui| {
        if engine.bench_running {
            let (r, _) = ui.allocate_exact_size(vec2(210.0, 36.0), Sense::hover());
            ui.painter().rect_filled(r, 0.0, alpha(YELLOW, 30));
            paint_spaced(ui.painter(), r.center(), Align2::CENTER_CENTER, "RUNNING…", fm(11.5), YELLOW, 0.16);
        } else {
            let (r, resp) = ui.allocate_exact_size(vec2(210.0, 36.0), Sense::click());
            let pp = ui.painter();
            if resp.hovered() {
                pp.rect_filled(r, 0.0, alpha(EMBER, 24));
            }
            pp.rect_filled(r, 0.0, alpha(EMBER, 34));
            let c = pos2(r.left() + 18.0, r.center().y);
            pp.add(Shape::convex_polygon(vec![c + vec2(-4.0, -5.0), c + vec2(5.0, 0.0), c + vec2(-4.0, 5.0)], EMBER, Stroke::NONE));
            paint_spaced(pp, pos2(r.left() + 36.0, r.center().y), Align2::LEFT_CENTER, "RUN BENCHMARK", fm(11.5), EMBER, 0.16);
            if resp.clicked() {
                engine.start_benchmarks(t_cfg.window_size, netem_cfg.forward.latency_ms, netem_cfg.seed);
            }
        }
    });
    x = run_r.right() + 24.0;
    let pb = Rect::from_min_size(pos2(x, cy - 3.0), vec2(150.0, 6.0));
    p.rect_filled(pb, 0.0, LN2);
    p.rect_filled(Rect::from_min_size(pb.left_top(), vec2(150.0 * (done as f32 / total_runs as f32).min(1.0), 6.0)), 0.0, EMBER);
    x = pb.right() + 24.0;
    let info = format!("{total_runs} runs · 24 segments · RTT {:.0} ms · N={} · seeded", netem_cfg.forward.latency_ms * 2.0, t_cfg.window_size);
    p.text(pos2(x, cy), Align2::LEFT_CENTER, &info, f(11.5), DIM);

    let mut rx = bar.right() - 24.0;
    for (label, m) in [("RETX RATIO", BenchMetric::RetxRatio), ("COMPLETION", BenchMetric::Completion), ("GOODPUT", BenchMetric::Goodput)] {
        let cw = spaced_width(ui, label, 10.0, 0.1) + 24.0;
        rx -= cw;
        region(ui, Rect::from_min_size(pos2(rx, cy - 14.0), vec2(cw, 28.0)), |ui| {
            if kit::chip(ui, label, *metric == m).clicked() {
                *metric = m;
            }
        });
        rx -= 8.0;
    }
    let mw = paint_spaced(&p, pos2(rx - 4.0, cy), Align2::RIGHT_CENTER, "METRIC", f(10.5), DIM, 0.16);
    rx -= mw + 22.0;
    let ew = spaced_width(ui, "EXPORT CSV", 10.0, 0.1) + 24.0;
    region(ui, Rect::from_min_size(pos2(rx - ew, cy - 14.0), vec2(ew, 28.0)), |ui| {
        if kit::chip(ui, "EXPORT CSV", false).clicked() && !engine.benchmark_results.is_empty() {
            let out_dir = PathBuf::from("experiments/gui_export");
            *export_status = match export_results(&out_dir, &engine.benchmark_results) {
                Ok(()) => format!("exported → {}/results.csv", out_dir.display()),
                Err(e) => format!("export failed: {e}"),
            };
        }
    });

    let metric_v = *metric;
    let val = |proto: &str, loss: f64| -> Option<f64> {
        engine
            .benchmark_results
            .iter()
            .find(|r| r.protocol_label == proto && (r.loss_pct - loss).abs() < 0.01 && r.success)
            .map(|r| match metric_v {
                BenchMetric::Goodput => r.goodput_kbps,
                BenchMetric::Completion => r.duration_s,
                BenchMetric::RetxRatio => r.retx_ratio_pct,
            })
    };
    let higher_better = metric_v == BenchMetric::Goodput;
    let (mname, munit) = match metric_v {
        BenchMetric::Goodput => ("GOODPUT", "kbit/s"),
        BenchMetric::Completion => ("COMPLETION", "s"),
        BenchMetric::RetxRatio => ("RETX RATIO", "%"),
    };

    let body = Rect::from_min_max(bar.left_bottom() + vec2(24.0, 24.0), full.right_bottom() - vec2(24.0, 24.0));
    let lw = ((body.width() - 24.0) * 0.75).max(380.0);
    let left = Rect::from_min_size(body.left_top(), vec2(lw, body.height()));
    let right = Rect::from_min_max(pos2(left.right() + 24.0, body.top()), body.right_bottom());

    // Chart panel
    {
        let r = left;
        p.rect_filled(r, 0.0, PANEL);
        kit::corner_ticks(&p, r);
        p.text(r.left_top() + vec2(32.0, 34.0), Align2::LEFT_CENTER, format!("{mname} · {munit}"), fm(12.5), HI);
        let all: Vec<f64> = BENCH_PROTOS.iter().flat_map(|(k, _, _)| BENCH_LOSS.iter().filter_map(|l| val(k, *l))).collect();
        let ymax = {
            let v = all.iter().cloned().fold(0.0, f64::max).max(1.0) * 1.1;
            let p10 = 10f64.powf(v.log10().floor());
            [1.0, 2.0, 2.5, 5.0, 10.0].iter().map(|m| m * p10).find(|m| *m >= v).unwrap_or(10.0 * p10)
        };
        let series_pts: Vec<Vec<(f64, f64)>> = BENCH_PROTOS
            .iter()
            .map(|(k, _, _)| BENCH_LOSS.iter().enumerate().filter_map(|(i, l)| val(k, *l).map(|v| (i as f64, v))).collect())
            .collect();
        let series: Vec<Series> = series_pts.iter().zip(BENCH_PROTOS.iter()).map(|(pts, (_, _, c))| Series::line(pts, *c).markers()).collect();
        let plot = Rect::from_min_max(r.left_top() + vec2(24.0, 64.0), r.right_bottom() - vec2(28.0, 92.0));
        chart(
            ui,
            plot,
            &series,
            &ChartSpec {
                x: (0.0, (BENCH_LOSS.len() - 1) as f64),
                y: (0.0, ymax),
                y_ticks: 4,
                x_ticks: BENCH_LOSS.len() - 1,
                vgrid: true,
                x_fmt: &|v| format!("{:.0}%", BENCH_LOSS[v.round().clamp(0.0, 6.0) as usize]),
                y_fmt: &|v| format!("{v:.0}"),
                cursor_x: None,
                left: 48.0,
                bottom: 26.0,
            },
        );
        p.text(pos2(plot.center().x + 20.0, plot.bottom() + 46.0), Align2::CENTER_CENTER, "PACKET LOSS →", f(10.5), DIM);
        let mut lx = r.left() + 32.0;
        for (_, name, c) in BENCH_PROTOS {
            let nm = name.to_uppercase();
            p.rect_filled(Rect::from_center_size(pos2(lx + 4.0, r.bottom() - 30.0), vec2(9.0, 9.0)), 0.0, c);
            p.text(pos2(lx + 15.0, r.bottom() - 30.0), Align2::LEFT_CENTER, &nm, f(10.5), DIM);
            lx += nm.chars().count() as f32 * 7.1 + 38.0;
        }
    }

    // Matrix + insight
    let mut y = right.top();
    {
        let row_h = 40.0;
        let h = 52.0 + 44.0 + row_h * BENCH_LOSS.len() as f32 + 12.0;
        let r = Rect::from_min_size(pos2(right.left(), y), vec2(right.width(), h));
        p.rect_filled(r, 0.0, PANEL);
        kit::corner_ticks(&p, r);
        paint_spaced(&p, r.left_top() + vec2(20.0, 28.0), Align2::LEFT_CENTER, "RESULT MATRIX", fm(12.0), HI, 0.16);
        p.text(r.right_top() + vec2(-20.0, 28.0), Align2::RIGHT_CENTER, munit, f(11.0), DIM);
        let name_w = 56.0;
        let cell_w = (r.width() - name_w - 12.0) / BENCH_PROTOS.len() as f32;
        let hy = r.top() + 52.0 + 18.0;
        p.text(pos2(r.left() + 20.0, hy), Align2::LEFT_CENTER, "LOSS", f(10.0), DIM);
        let short = ["SW", "GBN", "SR", "RENO"];
        for (i, (_, _, c)) in BENCH_PROTOS.iter().enumerate() {
            let cx = r.left() + name_w + (i as f32 + 0.5) * cell_w;
            p.rect_filled(Rect::from_center_size(pos2(cx - 16.0, hy), vec2(7.0, 7.0)), 0.0, *c);
            p.text(pos2(cx - 8.0, hy), Align2::LEFT_CENTER, short[i], f(10.0), DIM);
        }
        for (ri, l) in BENCH_LOSS.iter().enumerate() {
            let ry = r.top() + 96.0 + ri as f32 * row_h;
            p.text(pos2(r.left() + 20.0, ry + row_h / 2.0), Align2::LEFT_CENTER, format!("{l:.0}%"), f(11.5), TEXT);
            let vs: Vec<f64> = BENCH_PROTOS.iter().filter_map(|(k, _, _)| val(k, *l)).collect();
            let b = if vs.is_empty() {
                None
            } else if higher_better {
                Some(vs.iter().cloned().fold(f64::MIN, f64::max))
            } else {
                Some(vs.iter().cloned().fold(f64::MAX, f64::min))
            };
            for (ci, (k, _, _)) in BENCH_PROTOS.iter().enumerate() {
                let cr = Rect::from_min_size(pos2(r.left() + name_w + ci as f32 * cell_w, ry), vec2(cell_w, row_h));
                if let (Some(v), Some(b)) = (val(k, *l), b) {
                    let norm = if higher_better { v / b.max(1e-9) } else { b / v.max(1e-9) }.clamp(0.0, 1.0);
                    p.rect_filled(cr.shrink(2.0), 0.0, alpha(EMBER, (16.0 + 100.0 * norm) as u8));
                    let txt = match metric_v {
                        BenchMetric::Goodput => format!("{v:.0}"),
                        BenchMetric::Completion => format!("{v:.2}"),
                        BenchMetric::RetxRatio => format!("{v:.1}"),
                    };
                    let is_best = (v - b).abs() < 1e-9;
                    p.text(cr.center(), Align2::CENTER_CENTER, txt, f(11.5), HI);
                    if is_best {
                        let d = cr.right_top() + vec2(-8.0, 8.0);
                        p.add(Shape::convex_polygon(vec![d + vec2(0.0, -3.5), d + vec2(3.5, 0.0), d + vec2(0.0, 3.5), d + vec2(-3.5, 0.0)], GREEN, Stroke::NONE));
                    }
                } else {
                    p.text(cr.center(), Align2::CENTER_CENTER, "—", f(12.0), MUTE);
                }
            }
        }
        y += h + 16.0;
    }
    {
        let r = Rect::from_min_size(pos2(right.left(), y), vec2(right.width(), (right.bottom() - y).clamp(150.0, 220.0)));
        p.rect_filled(r, 0.0, PANEL);
        kit::corner_ticks(&p, r);
        let g = |k: &str, l: f64, m: &dyn Fn(&protoforge_lab::ExperimentResult) -> f64| {
            engine.benchmark_results.iter().find(|r| r.protocol_label == k && (r.loss_pct - l).abs() < 0.01 && r.success).map(m)
        };
        let sr = g("SELECTIVE REPEAT", 10.0, &|r| r.goodput_kbps);
        let gbn = g("GO-BACK-N", 10.0, &|r| r.goodput_kbps);
        let sw = g("STOP-AND-WAIT", 10.0, &|r| r.goodput_kbps);
        let rg = g("GO-BACK-N", 10.0, &|r| r.retx_ratio_pct);
        let rs = g("SELECTIVE REPEAT", 10.0, &|r| r.retx_ratio_pct);
        p.text(r.left_top() + vec2(20.0, 28.0), Align2::LEFT_CENTER, "◆", f(12.0), EMBER);
        p.text(r.left_top() + vec2(42.0, 28.0), Align2::LEFT_CENTER, "best per loss rate.", fm(12.0), EMBER);
        let lines: Vec<String> = match (sr, gbn, sw) {
            (Some(s), Some(gb), Some(w)) => vec![
                format!("At 10% loss, Selective Repeat sustains {:.1}× the goodput", s / gb.max(1e-9)),
                format!(
                    "of Go-Back-N and {:.1}× Stop-and-Wait.{}",
                    s / w.max(1e-9),
                    match (rg, rs) {
                        (Some(a), Some(b)) => format!(" GBN retransmit ratio {a:.0}% vs {b:.0}% for SR."),
                        _ => String::new(),
                    }
                ),
            ],
            _ => vec![
                "Run the benchmark to compare all four protocols across 7 loss rates.".into(),
                if export_status.is_empty() { "Each cell is a real UDP transfer through protoforge-netem.".into() } else { export_status.clone() },
            ],
        };
        let gal = p.layout(lines.join(" "), f(12.0), TEXT, r.width() - 40.0);
        p.galley(r.left_top() + vec2(20.0, 50.0), gal, TEXT);
    }
}
