//! Native "Bench" instrument UI for ProtoForge: transport bar, device rack and five custom-painted screens.
//! The UI only reads the engine buffers and writes the transport/netem configs; it never touches the protocol code.

mod data;
mod ds;
mod engine;
mod screens;

use crate::data::*;
use crate::ds::*;
use crate::engine::LabEngine;
use eframe::egui;
use egui::*;
use protoforge_core::{ConnectionState, ReliabilityMode, TransportConfig};
use protoforge_netem::{NetemConfig, NetemPreset};
use std::path::PathBuf;

pub const TABS: [&str; 5] = ["LAB", "TRANSFER", "PACKETS", "METRICS", "BENCHMARKS"];

const SPEEDS: [f64; 3] = [0.1, 0.5, 1.0];

/// Advances a replaying playhead; the flag turns false once it reaches the end (no loop).
fn replay_step(now: f64, end: f64, dt: f64, speed: f64) -> (f64, bool) {
    let next = now + dt * speed;
    if next < end { (next, true) } else { (end, false) }
}

/// Launches the ProtoForge native desktop application.
pub fn run_gui() -> Result<(), eframe::Error> {
    let options = eframe::NativeOptions {
        viewport: ViewportBuilder::default()
            .with_inner_size([1500.0, 940.0])
            .with_min_inner_size([1200.0, 760.0])
            .with_maximized(true)
            .with_decorations(false)
            .with_title("ProtoForge 0.3.0 — Reliable Transport Protocol Laboratory"),
        ..Default::default()
    };
    eframe::run_native(
        "ProtoForge",
        options,
        Box::new(|cc| {
            ds::install(&cc.egui_ctx);
            Ok(Box::<App>::default())
        }),
    )
}

pub struct App {
    pub tab: usize,
    pub engine: LabEngine,
    pub d: Data,
    d_key: (usize, u64, usize, u32, u32, usize, u64),
    pub t_cfg: TransportConfig,
    pub netem_cfg: NetemConfig,
    pub synthetic_segments: usize,
    /// playhead (seconds into the session); follows the live edge until the user scrubs back
    pub now: f64,
    pub follow: bool,
    replaying: bool,
    /// index into `SPEEDS`
    speed: usize,
    pub sel_id: Option<u64>,
    pub sel: usize,
    pub hov: Option<f64>,
    pub hov_next: Option<f64>,
    pub rack: bool,
    pub filt: usize,
    pub scroll: f32,
    pub search: String,
    pub bmetric: usize,
    pub selected_file: Option<PathBuf>,
    pub custom_path: String,
    pub export_status: String,
    /// Transfer screen: send with PFv1 (on) or as plain UDP (off)
    pub pfv1: bool,
    did_maximize: bool,
    started: std::time::Instant,
}

impl Default for App {
    fn default() -> Self {
        let default_file = PathBuf::from("samples/sample_text.txt");
        let engine = LabEngine::default();
        let t_cfg = TransportConfig { rx_app_read_rate_pps: 420, ..TransportConfig::default() };
        let netem_cfg = NetemConfig::from_preset(NetemPreset::WiFi, 0xBEEF);
        let d = Data::from_engine(&engine, netem_cfg.forward.latency_ms / 1000.0, 400);
        App {
            tab: 0,
            engine,
            d,
            d_key: (usize::MAX, 0, 0, 0, 0, 0, 0),
            t_cfg,
            netem_cfg,
            synthetic_segments: 400,
            now: 0.0,
            follow: true,
            replaying: false,
            speed: 1,
            sel_id: None,
            sel: 0,
            hov: None,
            hov_next: None,
            rack: true,
            filt: 0,
            scroll: 0.0,
            search: String::new(),
            bmetric: 0,
            selected_file: default_file.exists().then_some(default_file),
            custom_path: String::new(),
            export_status: String::new(),
            pfv1: true,
            did_maximize: false,
            started: std::time::Instant::now(),
        }
    }
}

/// `2.0 → "2"`, `1.5 → "1.5"`.
fn trim_num(v: f64) -> String {
    if (v - v.round()).abs() < 1e-9 {
        format!("{v:.0}")
    } else {
        format!("{v:.1}")
    }
}

fn bw_text(kbps: f64) -> String {
    if kbps <= 0.0 {
        "unlimited".to_string()
    } else if kbps >= 1000.0 {
        format!("{} Mbit/s", trim_num(kbps / 1000.0))
    } else {
        format!("{kbps:.0} kbit/s")
    }
}

impl App {
    /// Segment count shown before/while a session runs: the engine's own total once known.
    fn pending_segments(&self) -> usize {
        let st = &self.engine.stats;
        if st.segments_total > 0 {
            return st.segments_total as usize;
        }
        if self.tab == 1 {
            if let Some(len) = self.selected_file.as_ref().and_then(|p| std::fs::metadata(p).ok()).map(|m| m.len()) {
                return (len.div_ceil(1024) as usize).max(1);
            }
        }
        self.synthetic_segments
    }

    fn refresh_data(&mut self) {
        let nseg = self.pending_segments();
        let e = &self.engine;
        let key = (
            e.packets.len(),
            e.packets.back().map_or(0, |p| p.id),
            e.metrics.len(),
            e.stats.segments_acked,
            e.stats.segments_total,
            nseg,
            self.netem_cfg.forward.latency_ms.to_bits(),
        );
        if key != self.d_key {
            self.d = Data::from_engine(&self.engine, self.netem_cfg.forward.latency_ms / 1000.0, nseg);
            self.d_key = key;
        }
        // keep the playhead moving on the wall clock; telemetry alone arrives in bursts
        if self.engine.running {
            self.d.end = self.d.end.max(self.started.elapsed().as_secs_f64());
            self.d.tmax = self.d.end.max(2.0);
        }
        if self.follow {
            self.now = self.d.end;
        }
        self.now = self.now.clamp(0.0, self.d.end.max(0.0));
        let n = self.d.pk.len();
        self.sel = match self.sel_id {
            Some(id) => self.d.pk.iter().rposition(|k| k.id == id).unwrap_or(n.saturating_sub(1)),
            None => n.saturating_sub(1),
        };
    }

    /// Starts a real session. Only ever called from a button/key press: nothing autoplays.
    pub fn start(&mut self) {
        self.replaying = false;
        self.started = std::time::Instant::now();
        let file = if self.tab == 1 { self.selected_file.clone().filter(|p| p.exists()) } else { None };
        if self.tab == 1 && !self.pfv1 {
            if let Some(f) = file {
                self.follow = true;
                self.engine.start_udp(self.netem_cfg.clone(), f);
            }
            return;
        }
        self.follow = true;
        self.sel_id = None;
        self.scroll = 0.0;
        self.engine.start_session(self.t_cfg.clone(), self.netem_cfg.clone(), file, self.synthetic_segments);
    }

    /// Replays the finished session from the playhead, or from the start if it is at the end.
    fn toggle_replay(&mut self) {
        self.replaying = !self.replaying;
        if self.replaying {
            if self.now >= self.d.end - 0.02 * self.d.tmax {
                self.now = 0.0;
            }
            self.follow = false;
        }
    }

    fn toggle_run(&mut self) {
        if self.engine.running {
            self.engine.abort();
        } else if !self.engine.bench_running {
            self.start();
        }
    }

    fn push_netem_live(&mut self) {
        self.netem_cfg.preset = NetemPreset::Custom;
        self.netem_cfg.reverse.loss_pct = self.netem_cfg.forward.loss_pct * 0.5;
        self.netem_cfg.reverse.latency_ms = self.netem_cfg.forward.latency_ms;
        self.netem_cfg.reverse.jitter_ms = self.netem_cfg.forward.jitter_ms;
        self.netem_cfg.reverse.bandwidth_kbps = self.netem_cfg.forward.bandwidth_kbps;
        if let Some(h) = &self.engine.netem_handle {
            let cfg = self.netem_cfg.clone();
            let h = h.clone();
            std::thread::spawn(move || {
                let rt = tokio::runtime::Builder::new_current_thread().build().unwrap();
                rt.block_on(async {
                    *h.config.write().await = cfg;
                });
            });
        }
    }

    fn frame(&mut self, ui: &mut Ui) {
        let full = ui.max_rect();
        let top = Rect::from_min_size(full.min, vec2(full.width(), 42.0));
        let trans = Rect::from_min_size(top.left_bottom(), vec2(full.width(), 60.0));
        let status = Rect::from_min_max(pos2(full.left(), full.bottom() - 26.0), full.max);
        let body = Rect::from_min_max(pos2(full.left() + S3, trans.bottom() + S3), pos2(full.right() - S3, status.top() - S3));
        self.topbar(ui, top);
        self.transport(ui, trans);
        self.statusbar(ui, status);

        let mut content = body;
        if self.rack {
            let rw = 304.0;
            self.rack_ui(ui, Rect::from_min_size(body.min, vec2(rw, body.height())));
            content.min.x += rw + S3;
        }
        match self.tab {
            0 => self.lab(ui, content),
            1 => self.transfer(ui, content),
            2 => self.packets(ui, content),
            3 => self.metrics(ui, content),
            _ => self.bench(ui, content),
        }
    }

    // ── chrome ────────────────────────────────────────────────────────────────────────────────
    fn topbar(&mut self, ui: &mut Ui, r: Rect) {
        let ctx = ui.ctx().clone();
        let p = ui.painter().clone();
        p.rect_filled(r, 0.0, SURF);
        p.line_segment([r.left_bottom(), r.right_bottom()], Stroke::new(1.0_f32, LINE));
        // whole bar drags the window; double-click toggles maximise (registered first so tabs/buttons win)
        let maximized = ctx.input(|i| i.viewport().maximized.unwrap_or(false));
        let drag = ui.interact(r, ui.id().with("titledrag"), Sense::click_and_drag());
        if drag.drag_started() {
            ctx.send_viewport_cmd(ViewportCommand::StartDrag);
        }
        if drag.double_clicked() {
            ctx.send_viewport_cmd(ViewportCommand::Maximized(!maximized));
        }
        // brand mark: forged hex with a packet spark
        let c = pos2(r.left() + 30.0, r.center().y);
        let hex: Vec<Pos2> = (0..6)
            .map(|i| {
                let t = std::f32::consts::PI / 3.0 * i as f32 + std::f32::consts::PI / 6.0;
                c + vec2(t.cos(), t.sin()) * 11.0
            })
            .collect();
        p.add(Shape::convex_polygon(hex, a(AMBER, 34), Stroke::new(1.5_f32, AMBER)));
        p.add(Shape::line(vec![c + vec2(-4.5, 3.5), c + vec2(-1.0, -3.5), c + vec2(1.5, 3.5), c + vec2(5.0, -3.0)], Stroke::new(1.5_f32, HI)));
        let w = caps(&p, pos2(r.left() + 50.0, r.center().y), Align2::LEFT_CENTER, "PROTOFORGE", 13.0, HI, 3.2);
        txt(&p, pos2(r.left() + 50.0 + w + 10.0, r.center().y + 1.0), Align2::LEFT_CENTER, "0.3.0", 11.0, MUTE);

        let mut x = r.left() + 270.0;
        for (i, t) in TABS.iter().enumerate() {
            let tw = cap_w(&p, t, 10.5, 1.7) + 46.0;
            let tr = Rect::from_min_size(pos2(x, r.top()), vec2(tw, r.height()));
            let resp = hit(ui, tr, ("tab", i));
            if resp.clicked() {
                self.tab = i;
            }
            let on = self.tab == i;
            if resp.hovered() && !on {
                p.rect_filled(tr.shrink2(vec2(2.0, 6.0)), rr(4.0), RAISE);
            }
            num(&p, pos2(tr.left() + 18.0, r.center().y), Align2::CENTER_CENTER, i + 1, 10.0, if on { AMBER } else { MUTE });
            caps(&p, pos2(tr.left() + 30.0, r.center().y), Align2::LEFT_CENTER, t, 10.5, if on { HI } else { DIM }, 1.7);
            if on {
                p.rect_filled(Rect::from_min_max(pos2(tr.left() + 10.0, r.bottom() - 2.0), pos2(tr.right() - 10.0, r.bottom())), rr(1.0), AMBER);
            }
            x += tw + 2.0;
        }

        // window controls (borderless window)
        for i in 0..3 {
            let cr = Rect::from_center_size(pos2(r.right() - 24.0 - 44.0 * (2 - i) as f32, r.center().y), vec2(42.0, 30.0));
            let resp = hit(ui, cr, ("wc", i));
            if resp.hovered() {
                p.rect_filled(cr, rr(4.0), if i == 2 { a(LOST, 200) } else { HOVER });
            }
            let st = Stroke::new(1.3_f32, if resp.hovered() { HI } else { DIM });
            let cc = cr.center();
            match i {
                0 => {
                    p.line_segment([cc - vec2(5.0, 0.0), cc + vec2(5.0, 0.0)], st);
                }
                1 => {
                    p.rect_stroke(Rect::from_center_size(cc, vec2(10.0, 10.0)), rr(1.0), st);
                }
                _ => {
                    p.line_segment([cc - vec2(5.0, 5.0), cc + vec2(5.0, 5.0)], st);
                    p.line_segment([cc + vec2(-5.0, 5.0), cc + vec2(5.0, -5.0)], st);
                }
            }
            if resp.clicked() {
                match i {
                    0 => ctx.send_viewport_cmd(ViewportCommand::Minimized(true)),
                    1 => ctx.send_viewport_cmd(ViewportCommand::Maximized(!maximized)),
                    _ => ctx.send_viewport_cmd(ViewportCommand::Close),
                }
            }
        }
    }

    fn transport(&mut self, ui: &mut Ui, r: Rect) {
        let p = ui.painter().clone();
        let cy = r.center().y;
        let mut x = r.left() + S3;
        // play / pause (pause = abort the live session)
        let pr = Rect::from_center_size(pos2(x + 24.0, cy), vec2(48.0, 36.0));
        let resp = hit(ui, pr, "play");
        if resp.clicked() {
            self.toggle_run();
        }
        p.rect_filled(pr, rr(5.0), if resp.hovered() { Color32::from_rgb(0xFF, 0x9C, 0x5C) } else { AMBER });
        let g = Color32::from_rgb(0x1A, 0x0D, 0x02);
        if self.engine.running {
            p.rect_filled(Rect::from_center_size(pr.center() - vec2(4.5, 0.0), vec2(3.5, 13.0)), rr(1.0), g);
            p.rect_filled(Rect::from_center_size(pr.center() + vec2(4.5, 0.0), vec2(3.5, 13.0)), rr(1.0), g);
        } else {
            let c = pr.center();
            p.add(Shape::convex_polygon(vec![c + vec2(-4.5, -7.0), c + vec2(6.5, 0.0), c + vec2(-4.5, 7.0)], g, Stroke::NONE));
        }
        x = pr.right() + S2;
        let rr_ = Rect::from_center_size(pos2(x + 18.0, cy), vec2(36.0, 36.0));
        let resp = hit(ui, rr_, "reset");
        if resp.clicked() {
            self.engine.reset();
            self.engine.udp = None;
            self.engine.pfv1 = None;
            self.sel_id = None;
            self.follow = true;
            self.replaying = false;
            self.now = 0.0;
        }
        p.rect_filled(rr_, rr(5.0), if resp.hovered() { HOVER } else { RAISE });
        let c = rr_.center();
        let arc: Vec<Pos2> = (0..=18)
            .map(|i| {
                let t = -0.6 + 5.0 * i as f32 / 18.0;
                c + vec2(t.cos(), t.sin()) * 6.5
            })
            .collect();
        p.add(Shape::line(arc, Stroke::new(1.6_f32, TEXT)));
        p.add(Shape::convex_polygon(vec![c + vec2(5.0, -9.0), c + vec2(10.5, -4.0), c + vec2(3.0, -3.0)], TEXT, Stroke::NONE));
        x = rr_.right() + S2;

        // slow-motion replay of the finished session
        let br = Rect::from_min_size(pos2(x, cy - 18.0), vec2(76.0, 36.0));
        let can = !self.engine.running && !self.d.pk.is_empty();
        if button(ui, br, if self.replaying { "STOP" } else { "REPLAY" }, self.replaying, can).clicked() {
            self.toggle_replay();
        }
        let sr = Rect::from_min_size(pos2(br.right() + S2, cy - 14.0), vec2(132.0, 28.0));
        if let Some(i) = segmented(ui, sr, &["0.1×", "0.5×", "1×"], self.speed, "replay_speed") {
            self.speed = i;
        }
        x = sr.right() + S6;

        // time readout
        caps(&p, pos2(x, cy - 12.0), Align2::LEFT_CENTER, "ELAPSED", 8.5, MUTE, 1.5);
        let t = num(&p, pos2(x, cy + 8.0), Align2::LEFT_CENTER, format!("{:06.3}", self.now), 24.0, HI);
        txt(&p, pos2(t.right() + 4.0, cy + 12.0), Align2::LEFT_CENTER, "s", 11.0, DIM);
        x += 150.0;

        // session pill (right) reserves space
        let pill_w = 292.0;
        let pill = Rect::from_min_size(pos2(r.right() - S3 - pill_w, cy - 18.0), vec2(pill_w, 36.0));
        p.rect_filled(pill, rr(5.0), RAISE);
        let (st_label, st_col) = match self.engine.state {
            ConnectionState::Idle => ("", MUTE),
            ConnectionState::Connecting | ConnectionState::Closing => ("CONNECTING", RETX),
            ConnectionState::Established => ("ESTABLISHED", ACK),
            ConnectionState::Closed => ("CLOSED", ACK),
            ConnectionState::Failed => ("FAILED", LOST),
        };
        led(&p, pill.left_center() + vec2(S3 + 3.0, 0.0), st_col);
        let mode = match self.t_cfg.mode {
            ReliabilityMode::StopAndWait => "STOP-AND-WAIT",
            ReliabilityMode::GoBackN => "GO-BACK-N",
            ReliabilityMode::SelectiveRepeat => "SELECTIVE REPEAT",
        };
        let mode = if self.engine.udp_run { "PLAIN UDP" } else { mode };
        if st_label.is_empty() {
            caps(&p, pill.left_center() + vec2(30.0, 0.0), Align2::LEFT_CENTER, mode, 9.5, TEXT, 1.2);
        } else {
            caps(&p, pill.left_center() + vec2(30.0, -6.0), Align2::LEFT_CENTER, st_label, 9.0, st_col, 1.4);
            caps(&p, pill.left_center() + vec2(30.0, 8.0), Align2::LEFT_CENTER, mode, 9.5, TEXT, 1.2);
        }
        let fwd = &self.netem_cfg.forward;
        num(&p, pill.right_center() - vec2(S3, 8.0), Align2::RIGHT_CENTER, format!("N={}  {}{}", self.t_cfg.window_size, if self.t_cfg.flow_control_enabled { "FC" } else { "--" }, if self.t_cfg.congestion_control_enabled { " CC" } else { "" }), 10.5, DIM);
        num(&p, pill.right_center() - vec2(S3, -8.0), Align2::RIGHT_CENTER, format!("{}% · {:.0} ms · {}", trim_num(fwd.loss_pct), fwd.latency_ms, bw_text(fwd.bandwidth_kbps)), 10.0, MUTE);

        // scrub timeline with loss ticks
        let sx0 = x;
        let sx1 = pill.left() - S6;
        if sx1 - sx0 > 120.0 {
            let tr = Rect::from_min_max(pos2(sx0, cy - 4.0), pos2(sx1, cy + 4.0));
            // live: total duration is unknown, so show transfer progress; afterwards: time scrubber
            let live = self.engine.running;
            caps(&p, pos2(sx0, cy - 16.0), Align2::LEFT_CENTER, if live { "PROGRESS" } else { "SESSION" }, 8.5, MUTE, 1.5);
            let resp = ui.interact(tr.expand2(vec2(0.0, 10.0)), ui.id().with("scrub"), Sense::click_and_drag());
            if let Some(pp) = resp.interact_pointer_pos() {
                if !live && (resp.dragged() || resp.clicked()) {
                    self.now = (((pp.x - tr.left()) / tr.width()) as f64 * self.d.tmax).clamp(0.0, self.d.end);
                    self.follow = self.now >= self.d.end - 0.02 * self.d.tmax;
                }
            }
            if resp.hovered() && !live {
                ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
            }
            p.rect_filled(tr, rr(4.0), RAISE);
            let done = if self.engine.udp_run { self.engine.stats.packets_sent } else { u64::from(self.engine.stats.segments_acked) };
            let frac = if live { (done as f64 / self.d.nseg as f64).min(1.0) } else { self.now / self.d.tmax };
            let fx = tr.left() + tr.width() * frac as f32;
            p.rect_filled(Rect::from_min_max(tr.min, pos2(fx, tr.bottom())), rr(4.0), a(AMBER, 70));
            for k in self.d.pk.iter().filter(|k| !live && k.kind == Kind::Data && (k.lost || k.crc_fail)) {
                let x = tr.left() + tr.width() * (k.t_send / self.d.tmax) as f32;
                p.line_segment([pos2(x, tr.top() - 2.0), pos2(x, tr.bottom() + 2.0)], Stroke::new(1.0_f32, if k.lost { a(LOST, 200) } else { a(CRC, 200) }));
            }
            p.rect_filled(Rect::from_center_size(pos2(fx, cy), vec2(4.0, 20.0)), rr(2.0), AMBER);
            let st = &self.engine.stats;
            num(&p, pos2(sx1, cy - 16.0), Align2::RIGHT_CENTER, format!("{} retx · {} crc", st.retransmissions, st.crc_failures), 9.5, MUTE);
        }
    }

    fn statusbar(&mut self, ui: &mut Ui, r: Rect) {
        let p = ui.painter().clone();
        p.rect_filled(r, 0.0, SURF);
        p.line_segment([r.left_top(), r.right_top()], Stroke::new(1.0_f32, LINE));
        let cy = r.center().y;
        let mut x = r.left() + S3;
        let mut cell = |s: String, k: &str, col: Color32, p: &Painter| {
            let w = caps(p, pos2(x, cy), Align2::LEFT_CENTER, k, 8.5, MUTE, 1.3);
            let r2 = num(p, pos2(x + w + 6.0, cy), Align2::LEFT_CENTER, s, 10.5, col);
            x = r2.right() + S6;
        };
        let st = &self.engine.stats;
        let b = &self.netem_cfg.forward;
        cell("127.0.0.1:9000 ⇄ :9001".into(), "UDP", TEXT, &p);
        cell(format!("{} / {}", st.segments_acked, self.d.nseg), "SEGMENTS ACKED", TEXT, &p);
        cell(st.packets_sent.to_string(), "PKTS", TEXT, &p);
        cell(format!("{} retx", st.retransmissions), "RETX", TEXT, &p);
        cell(format!("{}%  {:.0}±{:.0} ms  {}  flip {}%", trim_num(b.loss_pct), b.latency_ms, b.jitter_ms, bw_text(b.bandwidth_kbps), trim_num(b.corruption_pct)), "NETEM", DIM, &p);
        caps(&p, r.right_center() - vec2(S3, 0.0), Align2::RIGHT_CENTER, "CTRL+B RACK  ·  SPACE RUN  ·  1–5 SCREENS", 8.5, MUTE, 1.3);
    }

    // ── rack ──────────────────────────────────────────────────────────────────────────────────
    fn rack_ui(&mut self, ui: &mut Ui, r: Rect) {
        let p = ui.painter().clone();
        // PROTOCOL
        let m1 = Rect::from_min_size(r.min, vec2(r.width(), 192.0));
        let b = module(&p, m1, "PROTOCOL", Some(ACK));
        let sel = match self.t_cfg.mode {
            ReliabilityMode::StopAndWait => 0,
            ReliabilityMode::GoBackN => 1,
            ReliabilityMode::SelectiveRepeat => 2,
        };
        if let Some(i) = segmented(ui, Rect::from_min_size(b.min + vec2(S3, S3), vec2(b.width() - 2.0 * S3, 28.0)), &["STOP & WAIT", "GO-BACK-N", "SEL. REPEAT"], sel, "proto") {
            self.t_cfg.mode = [ReliabilityMode::StopAndWait, ReliabilityMode::GoBackN, ReliabilityMode::SelectiveRepeat][i];
        }
        let kc = b.min + vec2(S3 + 30.0, 84.0);
        let mut v = (self.t_cfg.window_size as f32 - 1.0) / 31.0;
        let rd = format!("{}", self.t_cfg.window_size);
        if knob(ui, kc, 22.0, &mut v, "WINDOW N", &rd, AMBER) {
            self.t_cfg.window_size = (1.0 + v * 31.0).round().max(1.0) as usize;
        }
        let tx = b.min.x + 96.0;
        toggle(ui, Rect::from_min_size(pos2(tx, b.min.y + 62.0), vec2(b.right() - tx - S3, 22.0)), "Flow control", "rwnd", &mut self.t_cfg.flow_control_enabled, "fc");
        toggle(ui, Rect::from_min_size(pos2(tx, b.min.y + 94.0), vec2(b.right() - tx - S3, 22.0)), "Congestion", "Reno", &mut self.t_cfg.congestion_control_enabled, "cc");

        if self.tab == 1 && !self.pfv1 {
            p.rect_filled(m1, rr(5.0), a(BG, 215));
            caps(&p, m1.center(), Align2::CENTER_CENTER, "NOT USED BY PLAIN UDP", 10.0, TEXT, 1.4);
        }

        // CHANNEL
        let y2 = m1.bottom() + S2;
        let m2 = Rect::from_min_size(pos2(r.left(), y2), vec2(r.width(), 340.0));
        let b = module(&p, m2, "CHANNEL  ·  NETEM", Some(AMBER));
        let mut x = b.left() + S3;
        let mut y = b.top() + S3;
        for preset in [NetemPreset::Ideal, NetemPreset::Lan, NetemPreset::WiFi, NetemPreset::Lte4G, NetemPreset::Satellite, NetemPreset::Congested, NetemPreset::SevereLoss, NetemPreset::Chaos] {
            let name = preset.label().to_uppercase();
            let w = cap_w(&p, &name, 9.5, 1.0) + 2.0 * S3;
            if x + w > b.right() - S3 {
                x = b.left() + S3;
                y += 28.0;
            }
            let (resp, w) = chip(ui, pos2(x, y), 22.0, &name, self.netem_cfg.preset == preset);
            if resp.clicked() {
                self.netem_cfg = NetemConfig::from_preset(preset, self.netem_cfg.seed);
            }
            x += w + 6.0;
        }
        let ky = y + 70.0;
        let cols = [b.left() + 52.0, b.center().x, b.right() - 52.0];
        let mut changed = false;
        let f = &mut self.netem_cfg.forward;
        // (label, colour, value, lo, hi, step, readout)
        let specs: [(&str, Color32, f64, f64, f64, f64, String); 5] = [
            ("LOSS", LOST, f.loss_pct, 0.0, 50.0, 0.5, format!("{:.1}%", f.loss_pct)),
            ("LATENCY", DATA, f.latency_ms, 0.0, 300.0, 1.0, format!("{:.0} ms", f.latency_ms)),
            ("JITTER", DATA, f.jitter_ms, 0.0, 100.0, 1.0, format!("±{:.0} ms", f.jitter_ms)),
            ("CORRUPT", CRC, f.corruption_pct, 0.0, 20.0, 0.5, format!("{:.1}%", f.corruption_pct)),
            ("BANDWIDTH", ACK, f.bandwidth_kbps, 0.0, 20_000.0, 250.0, if f.bandwidth_kbps <= 0.0 { "unlimited".to_string() } else { bw_text(f.bandwidth_kbps) }),
        ];
        let mut out = [f.loss_pct, f.latency_ms, f.jitter_ms, f.corruption_pct, f.bandwidth_kbps];
        for (i, (l, col, val, lo, hi, step, rd)) in specs.iter().enumerate() {
            let c = pos2(cols[i % 3], ky + (i / 3) as f32 * 108.0);
            let mut v = ((*val - lo) / (hi - lo)) as f32;
            if knob(ui, c, 22.0, &mut v, l, rd, *col) {
                out[i] = (lo + v as f64 * (hi - lo) / step).round() * step;
                changed = true;
            }
        }
        f.loss_pct = out[0];
        f.latency_ms = out[1];
        f.jitter_ms = out[2];
        f.corruption_pct = out[3];
        f.bandwidth_kbps = out[4];
        if changed {
            self.push_netem_live();
        }

        // RECEIVER + derived
        let y3 = m2.bottom() + S2;
        let m3 = Rect::from_min_max(pos2(r.left(), y3), r.max);
        if m3.height() > 120.0 {
            let b = module(&p, m3, "RECEIVER  ·  DERIVED", None);
            let mut v = (self.t_cfg.rx_buffer_capacity as f32 - 4.0) / 60.0;
            let rd = format!("{} pkts", self.t_cfg.rx_buffer_capacity);
            if knob(ui, pos2(b.left() + 52.0, b.top() + 44.0), 20.0, &mut v, "RX BUFFER", &rd, DATA) {
                self.t_cfg.rx_buffer_capacity = (4.0 + v * 60.0).round() as usize;
            }
            let mut v = self.t_cfg.rx_app_read_rate_pps as f32 / 1000.0;
            let rd = format!("{}/s", self.t_cfg.rx_app_read_rate_pps);
            if knob(ui, pos2(b.center().x, b.top() + 44.0), 20.0, &mut v, "READ RATE", &rd, DATA) {
                self.t_cfg.rx_app_read_rate_pps = ((v * 100.0).round() as u32) * 10;
            }
            let n = &self.netem_cfg;
            let rtt_min = n.forward.latency_ms * 2.0;
            let bw = n.forward.bandwidth_kbps;
            let ser_ms = if bw > 0.0 { 1052.0 * 8.0 / bw } else { 0.0 };
            let bdp = if bw > 0.0 { (rtt_min / ser_ms).max(1.0) } else { 1.0 };
            let p_ok = (1.0 - n.forward.loss_pct / 100.0) * (1.0 - n.reverse.loss_pct / 100.0) * 100.0;
            let rows = [
                ("RTT MIN", format!("{rtt_min:.0} ms")),
                ("BDP", format!("{bdp:.1} pkts")),
                ("OPTIMAL N", format!("{}", (bdp.ceil() as usize).clamp(1, 64))),
                ("P(PKT+ACK OK)", format!("{p_ok:.1}%")),
                ("SEED", format!("0x{:X}", n.seed)),
            ];
            for (i, (k, v)) in rows.iter().enumerate() {
                let yy = b.top() + 112.0 + i as f32 * 22.0;
                if yy + 10.0 > b.bottom() {
                    break;
                }
                caps(&p, pos2(b.left() + S3, yy), Align2::LEFT_CENTER, k, 8.5, MUTE, 1.3);
                num(&p, pos2(b.right() - S3, yy), Align2::RIGHT_CENTER, v, 11.0, TEXT);
            }
        }
    }

    /// Borderless-window resize handles (the top bar draws the window controls).
    fn resize_edges(&self, ctx: &Context) {
        use viewport::ResizeDirection as D;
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
                ctx.send_viewport_cmd(ViewportCommand::BeginResize(d));
            }
        }
    }
}

impl eframe::App for App {
    fn update(&mut self, ctx: &Context, _: &mut eframe::Frame) {
        // Borderless windows on Windows ignore the builder flag, so maximise on the first frame.
        if !std::mem::replace(&mut self.did_maximize, true) {
            ctx.send_viewport_cmd(ViewportCommand::Maximized(true));
        }
        self.engine.poll();
        self.refresh_data();
        if self.replaying {
            let dt = f64::from(ctx.input(|i| i.stable_dt).min(0.1));
            (self.now, self.replaying) = replay_step(self.now, self.d.end, dt, SPEEDS[self.speed]);
            self.follow = !self.replaying;
        }
        if self.replaying || self.engine.running || self.engine.bench_running {
            ctx.request_repaint();
        }
        if !ctx.wants_keyboard_input() {
            let (keys, toggle_run, rack) = ctx.input(|i| {
                let mut k = None;
                for (key, n) in [(Key::Num1, 0), (Key::Num2, 1), (Key::Num3, 2), (Key::Num4, 3), (Key::Num5, 4)] {
                    if i.key_pressed(key) {
                        k = Some(n);
                    }
                }
                (k, i.key_pressed(Key::Space), i.modifiers.command && i.key_pressed(Key::B))
            });
            if let Some(n) = keys {
                self.tab = n;
            }
            if toggle_run {
                self.toggle_run();
            }
            if rack {
                self.rack = !self.rack;
            }
        }
        let prev = self.hov;
        self.hov = self.hov_next.take();
        if self.hov != prev {
            ctx.request_repaint();
        }
        let before = self.sel;
        CentralPanel::default().frame(Frame::none().fill(BG)).show(ctx, |ui| self.frame(ui));
        if self.sel != before {
            self.sel_id = self.d.pk.get(self.sel).map(|k| k.id);
        }
        self.resize_edges(ctx);
    }
}

#[cfg(test)]
mod tests {
    use super::replay_step;

    #[test]
    fn replay_is_scaled_and_stops_at_the_end() {
        assert_eq!(replay_step(1.0, 10.0, 0.5, 0.5), (1.25, true));
        assert_eq!(replay_step(9.9, 10.0, 0.5, 1.0), (10.0, false));
    }
}
