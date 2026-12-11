//! Native dark-engineering graphical network laboratory for ProtoForge.

mod engine;
mod kit;
mod theme;
mod views;

use crate::engine::LabEngine;
use crate::kit::{alpha, paint_spaced, vline};
use crate::theme::*;
use crate::views::{
    render_benchmarks_view, render_lab_view, render_metrics_view, render_packet_inspector,
    render_packets_view, render_transfer_view, BenchMetric, NavTab, PacketFilter,
};
use eframe::egui;
use egui::{pos2, vec2, Align2, CursorIcon, Frame, Margin, Rect, Sense, Shape, Stroke};
use protoforge_core::{ConnectionState, ReliabilityMode, TransportConfig};
use protoforge_netem::{NetemConfig, NetemPreset};
use std::path::PathBuf;

/// Launches the ProtoForge native desktop application.
pub fn run_gui() -> Result<(), eframe::Error> {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([1440.0, 900.0])
            .with_min_inner_size([1100.0, 680.0])
            .with_maximized(true)
            .with_decorations(false)
            .with_title("ProtoForge 0.3.0 — Reliable Transport Protocol Laboratory"),
        ..Default::default()
    };
    eframe::run_native(
        "ProtoForge",
        options,
        Box::new(|cc| {
            apply_protoforge_theme(&cc.egui_ctx);
            Ok(Box::<ProtoForgeApp>::default())
        }),
    )
}

struct ProtoForgeApp {
    engine: LabEngine,
    tab: NavTab,
    t_cfg: TransportConfig,
    netem_cfg: NetemConfig,
    playback_speed: f32,
    selected_pkt_id: Option<u64>,
    packet_filter: PacketFilter,
    search_query: String,
    did_maximize: bool,
    selected_file: Option<PathBuf>,
    custom_path_input: String,
    bench_metric: BenchMetric,
    export_status: String,
    synthetic_segments: usize,
}

impl Default for ProtoForgeApp {
    fn default() -> Self {
        let default_file = PathBuf::from("samples/sample_text.txt");
        let t_cfg = TransportConfig {
            rx_app_read_rate_pps: 420,
            ..TransportConfig::default()
        };
        Self {
            engine: LabEngine::default(),
            tab: NavTab::Lab,
            t_cfg,
            netem_cfg: NetemConfig::from_preset(NetemPreset::WiFi, 0xBEEF),
            playback_speed: 0.25,
            selected_pkt_id: None,
            packet_filter: PacketFilter::All,
            search_query: String::new(),
            did_maximize: false,
            selected_file: default_file.exists().then_some(default_file),
            custom_path_input: String::new(),
            bench_metric: BenchMetric::Goodput,
            export_status: String::new(),
            synthetic_segments: 400,
        }
    }
}

const NAV_ICONS: [(NavTab, &str, &[&[(f32, f32)]]); 5] = [
    (
        NavTab::Lab,
        "Time-Space Laboratory",
        &[
            &[(5.0, 4.0), (5.0, 20.0)],
            &[(19.0, 4.0), (19.0, 20.0)],
            &[(5.0, 8.0), (19.0, 12.0)],
            &[(19.0, 14.0), (5.0, 18.0)],
        ],
    ),
    (
        NavTab::Transfer,
        "Reliable File Transfer",
        &[
            &[(12.0, 4.0), (12.0, 16.0)],
            &[(7.0, 11.0), (12.0, 16.0), (17.0, 11.0)],
            &[(5.0, 20.0), (19.0, 20.0)],
        ],
    ),
    (
        NavTab::Packets,
        "Packet Capture & Inspector",
        &[
            &[(4.0, 5.0), (20.0, 5.0), (20.0, 19.0), (4.0, 19.0), (4.0, 5.0)],
            &[(4.0, 10.0), (20.0, 10.0)],
            &[(10.0, 5.0), (10.0, 19.0)],
        ],
    ),
    (
        NavTab::Metrics,
        "Live Performance Metrics",
        &[
            &[(4.0, 19.0), (4.0, 5.0)],
            &[(4.0, 19.0), (20.0, 19.0)],
            &[(7.0, 15.0), (11.0, 10.0), (14.0, 13.0), (19.0, 6.0)],
        ],
    ),
    (
        NavTab::Benchmarks,
        "Protocol Benchmark Matrix",
        &[
            &[(6.0, 20.0), (6.0, 12.0)],
            &[(12.0, 20.0), (12.0, 5.0)],
            &[(18.0, 20.0), (18.0, 9.0)],
        ],
    ),
];

impl ProtoForgeApp {
    fn title_bar(&mut self, ctx: &egui::Context) {
        egui::TopBottomPanel::top("title_bar")
            .exact_height(46.0)
            .frame(Frame::none().fill(P0))
            .show(ctx, |ui| {
                let rect = ui.max_rect();
                let maximized = ctx.input(|i| i.viewport().maximized.unwrap_or(false));
                // Whole bar drags the window; double-click toggles maximise.
                let drag = ui.interact(rect, ui.id().with("drag"), Sense::click_and_drag());
                if drag.drag_started() {
                    ctx.send_viewport_cmd(egui::ViewportCommand::StartDrag);
                }
                if drag.double_clicked() {
                    ctx.send_viewport_cmd(egui::ViewportCommand::Maximized(!maximized));
                }
                let p = ui.painter().clone();
                let cy = rect.top() + 23.0;

                // Logo: hexagon with prompt glyph.
                let c = pos2(rect.left() + 22.0, cy);
                let hex: Vec<_> = (0..6)
                    .map(|i| {
                        let a = (60.0f32 * i as f32 - 90.0).to_radians();
                        c + vec2(a.cos() * 10.5, a.sin() * 10.5)
                    })
                    .collect();
                p.add(Shape::closed_line(hex, Stroke::new(1.4_f32, EMBER)));
                p.text(c + vec2(0.0, 0.5), Align2::CENTER_CENTER, ">_", fb(7.5), EMBER);

                let mut x = rect.left() + 42.0;
                let w = paint_spaced(&p, pos2(x, cy), Align2::LEFT_CENTER, "PROTOFORGE", fb(13.0), HI, 0.3);
                x += w + 20.0;
                p.text(pos2(x, cy), Align2::LEFT_CENTER, "0.3.0-α", f(10.5), MUTE);
                let _ = x;

                // Window controls.
                let ctl = |i: usize| Rect::from_center_size(pos2(rect.right() - 25.0 - 45.0 * (2 - i) as f32 + 0.0, cy), vec2(44.0, 34.0));
                for i in 0..3 {
                    let r = ctl(i);
                    let resp = ui.interact(r, ui.id().with(("wc", i)), Sense::click());
                    if resp.hovered() {
                        p.rect_filled(r, 0.0, if i == 2 { alpha(RED, 200) } else { alpha(egui::Color32::WHITE, 14) });
                    }
                    let st = Stroke::new(1.2_f32, if resp.hovered() { HI } else { DIM });
                    let cc = r.center();
                    match i {
                        0 => {
                            p.line_segment([cc - vec2(5.0, 0.0), cc + vec2(5.0, 0.0)], st);
                        }
                        1 => {
                            p.rect_stroke(Rect::from_center_size(cc, vec2(10.0, 10.0)), 0.0, st);
                        }
                        _ => {
                            p.line_segment([cc - vec2(5.5, 5.5), cc + vec2(5.5, 5.5)], st);
                            p.line_segment([cc + vec2(-5.5, 5.5), cc + vec2(5.5, -5.5)], st);
                        }
                    }
                    if resp.clicked() {
                        match i {
                            0 => ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(true)),
                            1 => ctx.send_viewport_cmd(egui::ViewportCommand::Maximized(!maximized)),
                            _ => ctx.send_viewport_cmd(egui::ViewportCommand::Close),
                        }
                    }
                }
            });
    }

    fn nav_rail(&mut self, ctx: &egui::Context) {
        egui::SidePanel::left("nav_rail")
            .exact_width(64.0)
            .resizable(false)
            .frame(Frame::none().fill(P0))
            .show(ctx, |ui| {
                let rect = ui.max_rect();
                let _ = rect;
                ui.add_space(8.0);
                for (tab, tip, paths) in NAV_ICONS {
                    let (r, resp) = ui.allocate_exact_size(vec2(64.0, 56.0), Sense::click());
                    let active = self.tab == tab;
                    let p = ui.painter();
                    if active {
                        p.rect_filled(r, 0.0, alpha(EMBER, 22));
                        p.rect_filled(Rect::from_min_size(r.left_top(), vec2(3.0, r.height())), 0.0, EMBER);
                    } else if resp.hovered() {
                        p.rect_filled(r, 0.0, alpha(egui::Color32::WHITE, 8));
                    }
                    let col = if active { EMBER } else if resp.hovered() { TEXT } else { DIM };
                    let o = r.center() - vec2(11.0, 11.0);
                    let k = 22.0 / 24.0;
                    for path in paths {
                        let pts: Vec<_> = path.iter().map(|&(x, y)| o + vec2(x * k, y * k)).collect();
                        p.add(Shape::line(pts, Stroke::new(1.3_f32, col)));
                    }
                    if resp.on_hover_text(tip).on_hover_cursor(CursorIcon::PointingHand).clicked() {
                        self.tab = tab;
                    }
                }
            });
    }

    fn config_panel(&mut self, ctx: &egui::Context) {
        egui::SidePanel::left("config_sidebar")
            .exact_width(344.0)
            .resizable(false)
            .frame(Frame::none().fill(PANEL))
            .show(ctx, |ui| {
                let rect = ui.max_rect();
                let _ = rect;
                ui.spacing_mut().item_spacing = vec2(0.0, 0.0);
                kit::side_header(ui, "CONFIGURATION", "Ctrl B");
                egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
                    ui.set_width(344.0);
                    kit::section(ui, "TRANSPORT PROTOCOL");
                    let sel = match self.t_cfg.mode {
                        ReliabilityMode::StopAndWait => 0,
                        ReliabilityMode::GoBackN => 1,
                        ReliabilityMode::SelectiveRepeat => 2,
                    };
                    if let Some(i) = kit::segmented(ui, &["STOP\n&WAIT", "GO-BACK\n-N", "SELECTIVE\nREPEAT"], sel) {
                        self.t_cfg.mode = [ReliabilityMode::StopAndWait, ReliabilityMode::GoBackN, ReliabilityMode::SelectiveRepeat][i];
                    }

                    let mut v = self.t_cfg.window_size as f64;
                    if kit::slider(ui, "SLIDING WINDOW N", &format!("{} pkts", self.t_cfg.window_size), &mut v, 1.0, 32.0) {
                        self.t_cfg.window_size = v.round().max(1.0) as usize;
                    }
                    kit::toggle(ui, "Flow control", "rwnd", &mut self.t_cfg.flow_control_enabled);
                    kit::toggle(ui, "Congestion control", "Reno AIMD", &mut self.t_cfg.congestion_control_enabled);
                    let mut v = self.t_cfg.rx_buffer_capacity as f64;
                    if kit::slider(ui, "RX BUFFER", &format!("{} pkts", self.t_cfg.rx_buffer_capacity), &mut v, 4.0, 64.0) {
                        self.t_cfg.rx_buffer_capacity = v.round() as usize;
                    }
                    let mut v = f64::from(self.t_cfg.rx_app_read_rate_pps);
                    if kit::slider(ui, "RX APP READ RATE", &format!("{} pkt/s", self.t_cfg.rx_app_read_rate_pps), &mut v, 0.0, 1000.0) {
                        self.t_cfg.rx_app_read_rate_pps = (v / 10.0).round() as u32 * 10;
                    }

                    kit::section(ui, "NETWORK IMPAIRMENT");
                    Frame::none().inner_margin(Margin::symmetric(16.0, 0.0)).show(ui, |ui| {
                        ui.spacing_mut().item_spacing = vec2(8.0, 8.0);
                        ui.horizontal_wrapped(|ui| {
                            for preset in [
                                NetemPreset::Ideal,
                                NetemPreset::Lan,
                                NetemPreset::WiFi,
                                NetemPreset::Lte4G,
                                NetemPreset::Satellite,
                                NetemPreset::Congested,
                                NetemPreset::SevereLoss,
                                NetemPreset::Chaos,
                            ] {
                                if kit::chip(ui, preset.label(), self.netem_cfg.preset == preset).clicked() {
                                    self.netem_cfg = NetemConfig::from_preset(preset, self.netem_cfg.seed);
                                }
                            }
                        });
                    });
                    ui.add_space(8.0);

                    let mut changed = false;
                    let fwd = &mut self.netem_cfg.forward;
                    let mut v = fwd.loss_pct;
                    if kit::slider(ui, "PACKET LOSS", &format!("{:.1} %", fwd.loss_pct), &mut v, 0.0, 50.0) {
                        fwd.loss_pct = (v * 2.0).round() / 2.0;
                        changed = true;
                    }
                    let mut v = fwd.latency_ms;
                    if kit::slider(ui, "ONE-WAY LATENCY", &format!("{:.0} ms", fwd.latency_ms), &mut v, 0.0, 300.0) {
                        fwd.latency_ms = v.round();
                        changed = true;
                    }
                    let mut v = fwd.jitter_ms;
                    if kit::slider(ui, "JITTER ±", &format!("±{:.0} ms", fwd.jitter_ms), &mut v, 0.0, 100.0) {
                        fwd.jitter_ms = v.round();
                        changed = true;
                    }
                    let mut v = fwd.corruption_pct;
                    if kit::slider(ui, "BIT CORRUPTION", &format!("{:.1} %", fwd.corruption_pct), &mut v, 0.0, 20.0) {
                        fwd.corruption_pct = (v * 2.0).round() / 2.0;
                        changed = true;
                    }
                    let mut v = fwd.bandwidth_kbps;
                    let bw_txt = if fwd.bandwidth_kbps <= 0.0 {
                        "unlimited".to_string()
                    } else if fwd.bandwidth_kbps >= 1000.0 {
                        format!("{} Mbit/s", trim_num(fwd.bandwidth_kbps / 1000.0))
                    } else {
                        format!("{:.0} kbit/s", fwd.bandwidth_kbps)
                    };
                    if kit::slider(ui, "BANDWIDTH", &bw_txt, &mut v, 0.0, 20_000.0) {
                        fwd.bandwidth_kbps = (v / 250.0).round() * 250.0;
                        changed = true;
                    }

                    if changed {
                        self.netem_cfg.preset = NetemPreset::Custom;
                        self.netem_cfg.reverse.loss_pct = self.netem_cfg.forward.loss_pct * 0.5;
                        self.netem_cfg.reverse.latency_ms = self.netem_cfg.forward.latency_ms;
                        self.netem_cfg.reverse.jitter_ms = self.netem_cfg.forward.jitter_ms;
                        self.netem_cfg.reverse.bandwidth_kbps = self.netem_cfg.forward.bandwidth_kbps;
                        if let Some(h) = &self.engine.netem_handle {
                            let cfg_clone = self.netem_cfg.clone();
                            let h_clone = h.clone();
                            std::thread::spawn(move || {
                                let rt = tokio::runtime::Builder::new_current_thread().build().unwrap();
                                rt.block_on(async {
                                    *h_clone.config.write().await = cfg_clone;
                                });
                            });
                        }
                    }

                    kit::section(ui, "DERIVED");
                    let d = derived(&self.netem_cfg);
                    kit::kv(ui, "RTT (min)", &format!("{:.0} ms", d.rtt_min), TEXT, 12.5, 16.0, 28.0);
                    kit::kv(ui, "serialisation", &format!("{:.2} ms / pkt", d.ser_ms), TEXT, 12.5, 16.0, 28.0);
                    kit::kv(ui, "BDP", &format!("{:.1} pkts", d.bdp), TEXT, 12.5, 16.0, 28.0);
                    kit::kv(ui, "optimal N", &format!("{}", d.optimal_n), YELLOW, 12.5, 16.0, 28.0);
                    kit::kv(ui, "P(pkt+ack ok)", &format!("{:.1} %", d.p_ok), TEXT, 12.5, 16.0, 28.0);
                    ui.add_space(24.0);
                });
            });
    }

    fn status_bar(&mut self, ctx: &egui::Context) {
        egui::TopBottomPanel::bottom("status_bar")
            .exact_height(34.0)
            .frame(Frame::none().fill(P0))
            .show(ctx, |ui| {
                let rect = ui.max_rect();
                let p = ui.painter().clone();
                let cy = rect.center().y + 0.5;
                let (st_label, st_col) = match self.engine.state {
                    ConnectionState::Established => ("ESTABLISHED", EMBER),
                    ConnectionState::Closed => ("CLOSED", GREEN),
                    ConnectionState::Failed => ("FAILED", RED),
                    ConnectionState::Idle => ("ESTABLISHED", EMBER),
                    _ => ("CONNECTING", YELLOW),
                };
                let st_label = if self.engine.state == ConnectionState::Idle { "ESTABLISHED" } else { st_label };
                let pill = Rect::from_min_max(rect.left_top() + vec2(0.0, 1.0), pos2(rect.left() + 124.0, rect.bottom()));
                p.rect_filled(pill, 0.0, st_col);
                paint_spaced(&p, pill.center(), Align2::CENTER_CENTER, st_label, fb(10.5), BG, 0.16);

                let b = &self.netem_cfg.forward;
                let acked = self.engine.stats.segments_acked;
                let total = self.engine.stats.segments_total.max(if self.engine.stats.segments_total == 0 { self.synthetic_segments as u32 } else { 0 });
                let inflight = self.engine.metrics.back().map_or(0, |m| m.in_flight);
                let bw = if b.bandwidth_kbps >= 1000.0 { format!("{} Mbit/s", trim_num(b.bandwidth_kbps / 1000.0)) } else { format!("{:.0} kbit/s", b.bandwidth_kbps) };
                let t = |s: &str, hi: bool| (s.to_string(), hi);
                let netem = vec![
                    t("NETEM loss ", false), t(&format!("{}%", trim_num(b.loss_pct)), true),
                    t(" · delay ", false), t(&format!("{:.0}±{:.0} ms", b.latency_ms, b.jitter_ms), true),
                    t(" · bw ", false), t(&bw, true),
                    t(" · flip ", false), t(&format!("{}%", trim_num(b.corruption_pct)), true),
                ];
                let mode = self.t_cfg.mode.label().to_string() + if self.t_cfg.congestion_control_enabled && self.tab == NavTab::Metrics { " + RENO" } else { "" };
                let st = &self.engine.stats;
                let m = self.engine.metrics.back();
                let cells: Vec<Vec<(String, bool)>> = match self.tab {
                    NavTab::Lab => vec![
                        vec![t(&mode, false)],
                        vec![t("UDP ", false), t("127.0.0.1:9000", true), t(" ⇄ ", false), t(":9001", true)],
                        vec![t("BASE ", false), t(&acked.to_string(), true), t(" NEXT ", false), t(&(acked as usize + inflight).to_string(), true), t(" / ", false), t(&total.to_string(), false)],
                        netem,
                    ],
                    NavTab::Transfer => vec![
                        vec![t(&mode, false)],
                        vec![t("SENT ", false), t(&st.packets_sent.to_string(), true)],
                        vec![t("RETX ", false), t(&st.retransmissions.to_string(), true)],
                        vec![t("GOODPUT ", false), t(&format!("{:.0}", st.goodput_kbps), true), t(" kbit/s", false)],
                    ],
                    NavTab::Packets => vec![
                        vec![t(&mode, false)],
                        vec![t("UDP ", false), t("127.0.0.1:9000", true), t(" ⇄ ", false), t(":9001", true)],
                        vec![t("capture filter: ", false), t(self.packet_filter.label(), true)],
                    ],
                    NavTab::Metrics => vec![
                        vec![t(&mode, false)],
                        vec![t("SRTT ", false), t(&format!("{:.1}", m.map_or(0.0, |m| m.srtt_ms)), true), t(" ms", false)],
                        vec![t("CWND ", false), t(&format!("{:.1}", m.map_or(0.0, |m| m.cwnd)), true)],
                        vec![t("GOODPUT ", false), t(&format!("{:.0}", m.map_or(0.0, |m| m.goodput_kbps)), true), t(" kbit/s", false)],
                    ],
                    NavTab::Benchmarks => vec![
                        vec![t("BENCHMARK MATRIX", false)],
                        vec![t("4 protocols × 7 loss rates", false)],
                        vec![t("seed ", false), t(&format!("0x{:X}", self.netem_cfg.seed), true)],
                    ],
                };
                let cwid = ui.fonts(|fo| fo.glyph_width(&f(10.5), 'M'));
                let mut x = pill.right();
                for cell in &cells {
                    x += 24.0;
                    for (t, hi) in cell {
                        let col = if *hi { TEXT } else { DIM };
                        let font = if *hi { fm(10.5) } else { f(10.5) };
                        p.text(pos2(x, cy), Align2::LEFT_CENTER, t, font, col);
                        x += t.chars().count() as f32 * (cwid + 0.5);
                    }
                    x += 24.0;
                }
            });
    }

    /// Borderless-window resize handles (the title bar draws the window controls).
    fn resize_edges(&self, ctx: &egui::Context) {
        use egui::viewport::ResizeDirection as D;
        if ctx.input(|i| i.viewport().maximized.unwrap_or(false)) {
            return;
        }
        let screen = ctx.screen_rect();
        let Some(pos) = ctx.input(|i| i.pointer.hover_pos()) else { return };
        let m = 5.0;
        let l = pos.x <= screen.left() + m;
        let r = pos.x >= screen.right() - m;
        let t = pos.y <= screen.top() + m;
        let b = pos.y >= screen.bottom() - m;
        let dir = match (l, r, t, b) {
            (true, _, true, _) => Some((D::NorthWest, CursorIcon::ResizeNwSe)),
            (_, true, true, _) => Some((D::NorthEast, CursorIcon::ResizeNeSw)),
            (true, _, _, true) => Some((D::SouthWest, CursorIcon::ResizeNeSw)),
            (_, true, _, true) => Some((D::SouthEast, CursorIcon::ResizeNwSe)),
            (true, ..) => Some((D::West, CursorIcon::ResizeHorizontal)),
            (_, true, ..) => Some((D::East, CursorIcon::ResizeHorizontal)),
            (_, _, true, _) => Some((D::North, CursorIcon::ResizeVertical)),
            (_, _, _, true) => Some((D::South, CursorIcon::ResizeVertical)),
            _ => None,
        };
        if let Some((d, icon)) = dir {
            ctx.set_cursor_icon(icon);
            if ctx.input(|i| i.pointer.primary_pressed()) {
                ctx.send_viewport_cmd(egui::ViewportCommand::BeginResize(d));
            }
        }
    }
}

struct Derived {
    rtt_min: f64,
    ser_ms: f64,
    bdp: f64,
    optimal_n: usize,
    p_ok: f64,
}

fn derived(n: &NetemConfig) -> Derived {
    let rtt_min = n.forward.latency_ms * 2.0;
    let bw = n.forward.bandwidth_kbps;
    let ser_ms = if bw > 0.0 { (1052.0 * 8.0) / bw } else { 0.0 };
    let bdp = if bw > 0.0 { (rtt_min / ser_ms).max(1.0) } else { 1.0 };
    let p_ok = (1.0 - n.forward.loss_pct / 100.0) * (1.0 - n.reverse.loss_pct / 100.0) * 100.0;
    Derived { rtt_min, ser_ms, bdp, optimal_n: (bdp.ceil() as usize).clamp(1, 64), p_ok }
}

/// `2.0 → "2"`, `1.5 → "1.5"`.
fn trim_num(v: f64) -> String {
    if (v - v.round()).abs() < 1e-9 {
        format!("{v:.0}")
    } else {
        format!("{v:.1}")
    }
}

impl eframe::App for ProtoForgeApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        // Borderless windows on Windows ignore the builder flag, so maximize on the first frame.
        if !std::mem::replace(&mut self.did_maximize, true) {
            ctx.send_viewport_cmd(egui::ViewportCommand::Maximized(true));
        }
        self.engine.poll();
        if self.engine.running || self.engine.bench_running {
            ctx.request_repaint_after(std::time::Duration::from_millis(16));
        }

        self.title_bar(ctx);
        self.status_bar(ctx);
        self.nav_rail(ctx);
        self.config_panel(ctx);

        if matches!(self.tab, NavTab::Lab | NavTab::Packets) {
            egui::SidePanel::right("packet_inspector")
                .exact_width(404.0)
                .resizable(false)
                .frame(Frame::none().fill(PANEL))
                .show(ctx, |ui| {
                    let rect = ui.max_rect();
                    vline(ui.painter(), rect.left() + 0.5, rect.top(), rect.bottom(), HAIRLINE);
                    let selected = self
                        .selected_pkt_id
                        .and_then(|id| self.engine.packets.iter().find(|p| p.id == id))
                        .or_else(|| self.engine.packets.back());
                    render_packet_inspector(ui, selected);
                });
        }

        egui::CentralPanel::default()
            .frame(Frame::none().fill(BG))
            .show(ctx, |ui| {
                ui.spacing_mut().item_spacing = vec2(0.0, 0.0);
                match self.tab {
                    NavTab::Lab => render_lab_view(
                        ui,
                        &mut self.engine,
                        &self.t_cfg,
                        &self.netem_cfg,
                        &mut self.playback_speed,
                        &mut self.selected_pkt_id,
                        self.synthetic_segments,
                    ),
                    NavTab::Transfer => render_transfer_view(
                        ui,
                        &mut self.engine,
                        &self.t_cfg,
                        &self.netem_cfg,
                        &mut self.selected_file,
                        &mut self.custom_path_input,
                    ),
                    NavTab::Packets => render_packets_view(
                        ui,
                        &self.engine,
                        &mut self.packet_filter,
                        &mut self.search_query,
                        &mut self.selected_pkt_id,
                    ),
                    NavTab::Metrics => render_metrics_view(ui, &mut self.engine, &self.t_cfg, &self.netem_cfg, self.synthetic_segments),
                    NavTab::Benchmarks => render_benchmarks_view(
                        ui,
                        &mut self.engine,
                        &self.t_cfg,
                        &self.netem_cfg,
                        &mut self.bench_metric,
                        &mut self.export_status,
                    ),
                }
            });

        self.resize_edges(ctx);
    }
}
