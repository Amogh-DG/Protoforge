//! Native dark-engineering graphical network laboratory for ProtoForge.

mod engine;
mod theme;
mod views;

use crate::engine::LabEngine;
use crate::theme::{
    apply_protoforge_theme, BG, DIM, EMBER, GREEN, HAIRLINE, PANEL, RED, TEXT, YELLOW,
};
use crate::views::{
    render_benchmarks_view, render_lab_view, render_metrics_view, render_packet_inspector,
    render_packets_view, render_spec_view, render_transfer_view, BenchMetric, NavTab, PacketFilter,
};
use eframe::egui;
use egui::{RichText, Stroke};
use protoforge_core::{ConnectionState, ReliabilityMode, TransportConfig};
use protoforge_netem::{NetemConfig, NetemPreset};
use std::path::PathBuf;

/// Launches the ProtoForge native desktop application.
pub fn run_gui() -> Result<(), eframe::Error> {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([1380.0, 860.0])
            .with_min_inner_size([1024.0, 680.0])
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
    selected_file: Option<PathBuf>,
    custom_path_input: String,
    bench_metric: BenchMetric,
    export_status: String,
    synthetic_segments: usize,
}

impl Default for ProtoForgeApp {
    fn default() -> Self {
        let default_file = PathBuf::from("samples/sample_text.txt");
        Self {
            engine: LabEngine::default(),
            tab: NavTab::Lab,
            t_cfg: TransportConfig::default(),
            netem_cfg: NetemConfig::from_preset(NetemPreset::WiFi, 0xBEEF),
            playback_speed: 0.25,
            selected_pkt_id: None,
            packet_filter: PacketFilter::All,
            search_query: String::new(),
            selected_file: default_file.exists().then_some(default_file),
            custom_path_input: String::new(),
            bench_metric: BenchMetric::Goodput,
            export_status: String::new(),
            synthetic_segments: 48,
        }
    }
}

impl eframe::App for ProtoForgeApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.engine.poll();
        if self.engine.running || self.engine.bench_running {
            ctx.request_repaint_after(std::time::Duration::from_millis(16));
        }

        // Top Bar
        egui::TopBottomPanel::top("top_bar")
            .frame(
                egui::Frame::none()
                    .fill(PANEL)
                    .stroke(Stroke::new(1.0_f32, HAIRLINE))
                    .inner_margin(egui::Margin::symmetric(12.0, 6.0)),
            )
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.label(RichText::new("▶ PROTOFORGE 0.3.0").color(EMBER).strong());
                    ui.label(
                        RichText::new("|  SESSION udp-lab-001")
                            .color(DIM)
                            .size(11.0),
                    );
                    ui.add_space(20.0);
                    ui.add(
                        egui::TextEdit::singleline(&mut self.search_query)
                            .hint_text("Search packets, seq, type...")
                            .desired_width(260.0),
                    );
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let (lbl, col) = if self.engine.running {
                            ("LIVE", GREEN)
                        } else if self.engine.bench_running {
                            ("BENCHMARKING", YELLOW)
                        } else {
                            (self.engine.state.label(), DIM)
                        };
                        ui.label(
                            RichText::new(format!("■ {lbl}"))
                                .size(11.0)
                                .color(col)
                                .strong(),
                        );
                    });
                });
            });

        // Bottom Status Bar
        egui::TopBottomPanel::bottom("status_bar")
            .frame(egui::Frame::none().fill(PANEL).stroke(Stroke::new(1.0_f32, HAIRLINE)).inner_margin(egui::Margin::symmetric(0.0, 0.0)))
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    let state_col = match self.engine.state {
                        ConnectionState::Established => EMBER,
                        ConnectionState::Closed => GREEN,
                        ConnectionState::Failed => RED,
                        _ => HAIRLINE,
                    };
                    egui::Frame::none()
                        .fill(state_col)
                        .inner_margin(egui::Margin::symmetric(10.0, 4.0))
                        .show(ui, |ui| {
                            ui.label(RichText::new(self.engine.state.label()).size(10.0).color(BG).strong());
                        });
                    ui.add_space(8.0);
                    ui.label(RichText::new(self.t_cfg.mode.label()).size(10.0).color(TEXT));
                    ui.label(RichText::new("│").color(HAIRLINE));
                    ui.label(
                        RichText::new(format!(
                            "NETEM loss {:.1}% · delay {:.0}±{:.0} ms · bw {:.0} kbps · flip {:.1}%",
                            self.netem_cfg.forward.loss_pct,
                            self.netem_cfg.forward.latency_ms,
                            self.netem_cfg.forward.jitter_ms,
                            self.netem_cfg.forward.bandwidth_kbps,
                            self.netem_cfg.forward.corruption_pct
                        ))
                        .size(10.0)
                        .color(DIM),
                    );
                });
            });

        // Left Navigation Rail
        egui::SidePanel::left("nav_rail")
            .exact_width(54.0)
            .resizable(false)
            .frame(
                egui::Frame::none()
                    .fill(PANEL)
                    .stroke(Stroke::new(1.0_f32, HAIRLINE))
                    .inner_margin(egui::Margin::same(4.0)),
            )
            .show(ctx, |ui| {
                ui.vertical_centered(|ui| {
                    for (icon, tab, tip) in [
                        ("LAB", NavTab::Lab, "Time-Space Laboratory"),
                        ("XFER", NavTab::Transfer, "Reliable File Transfer"),
                        ("PKT", NavTab::Packets, "Packet Capture & Inspector"),
                        ("MET", NavTab::Metrics, "Live Performance Metrics"),
                        ("BNC", NavTab::Benchmarks, "Protocol Benchmark Matrix"),
                        ("</>", NavTab::Spec, "Design & Wire Spec"),
                    ] {
                        let active = self.tab == tab;
                        let btn = egui::Button::new(
                            RichText::new(icon)
                                .size(10.0)
                                .color(if active { EMBER } else { DIM })
                                .strong(),
                        )
                        .min_size(egui::vec2(42.0, 34.0));
                        if ui.add(btn).on_hover_text(tip).clicked() {
                            self.tab = tab;
                        }
                    }
                });
            });

        // Configuration Sidebar
        egui::SidePanel::left("config_sidebar")
            .default_width(256.0)
            .resizable(false)
            .frame(
                egui::Frame::none()
                    .fill(PANEL)
                    .stroke(Stroke::new(1.0_f32, HAIRLINE))
                    .inner_margin(egui::Margin::same(10.0)),
            )
            .show(ctx, |ui| {
                egui::ScrollArea::vertical().show(ui, |ui| {
                    ui.label(
                        RichText::new("CONFIGURATION")
                            .size(11.0)
                            .color(TEXT)
                            .strong(),
                    );
                    ui.separator();

                    ui.label(RichText::new("TRANSPORT PROTOCOL").size(10.0).color(EMBER));
                    ui.horizontal(|ui| {
                        for (lbl, m) in [
                            ("S&W", ReliabilityMode::StopAndWait),
                            ("GBN", ReliabilityMode::GoBackN),
                            ("SR", ReliabilityMode::SelectiveRepeat),
                        ] {
                            if ui.selectable_label(self.t_cfg.mode == m, lbl).clicked() {
                                self.t_cfg.mode = m;
                            }
                        }
                    });

                    ui.add_space(4.0);
                    ui.add(egui::Slider::new(&mut self.t_cfg.window_size, 1..=32).text("WINDOW N"));
                    ui.checkbox(&mut self.t_cfg.flow_control_enabled, "Flow control (rwnd)");
                    ui.checkbox(
                        &mut self.t_cfg.congestion_control_enabled,
                        "Congestion control (Reno)",
                    );
                    ui.add(
                        egui::Slider::new(&mut self.t_cfg.rx_buffer_capacity, 4..=64)
                            .text("RX BUF"),
                    );
                    ui.add(
                        egui::Slider::new(&mut self.t_cfg.rx_app_read_rate_pps, 0..=1000)
                            .text("RX RATE"),
                    );

                    ui.add_space(8.0);
                    ui.label(RichText::new("NETWORK IMPAIRMENT").size(10.0).color(EMBER));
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
                            if ui
                                .selectable_label(self.netem_cfg.preset == preset, preset.label())
                                .clicked()
                            {
                                self.netem_cfg =
                                    NetemConfig::from_preset(preset, self.netem_cfg.seed);
                            }
                        }
                    });

                    let mut changed = false;
                    changed |= ui
                        .add(
                            egui::Slider::new(&mut self.netem_cfg.forward.loss_pct, 0.0..=50.0)
                                .text("LOSS %"),
                        )
                        .changed();
                    changed |= ui
                        .add(
                            egui::Slider::new(&mut self.netem_cfg.forward.latency_ms, 0.0..=300.0)
                                .text("LAT ms"),
                        )
                        .changed();
                    changed |= ui
                        .add(
                            egui::Slider::new(&mut self.netem_cfg.forward.jitter_ms, 0.0..=100.0)
                                .text("JIT ms"),
                        )
                        .changed();
                    changed |= ui
                        .add(
                            egui::Slider::new(
                                &mut self.netem_cfg.forward.corruption_pct,
                                0.0..=20.0,
                            )
                            .text("FLIP %"),
                        )
                        .changed();
                    changed |= ui
                        .add(
                            egui::Slider::new(
                                &mut self.netem_cfg.forward.bandwidth_kbps,
                                0.0..=20_000.0,
                            )
                            .text("BW kbps"),
                        )
                        .changed();

                    if changed {
                        self.netem_cfg.preset = NetemPreset::Custom;
                        self.netem_cfg.reverse.loss_pct = self.netem_cfg.forward.loss_pct * 0.5;
                        self.netem_cfg.reverse.latency_ms = self.netem_cfg.forward.latency_ms;
                        self.netem_cfg.reverse.jitter_ms = self.netem_cfg.forward.jitter_ms;
                        self.netem_cfg.reverse.bandwidth_kbps =
                            self.netem_cfg.forward.bandwidth_kbps;
                        if let Some(h) = &self.engine.netem_handle {
                            let cfg_clone = self.netem_cfg.clone();
                            let h_clone = h.clone();
                            std::thread::spawn(move || {
                                let rt = tokio::runtime::Builder::new_current_thread()
                                    .build()
                                    .unwrap();
                                rt.block_on(async {
                                    *h_clone.config.write().await = cfg_clone;
                                });
                            });
                        }
                    }

                    ui.add_space(8.0);
                    ui.label(RichText::new("DERIVED").size(10.0).color(DIM));
                    ui.separator();
                    let rtt_min = self.netem_cfg.forward.latency_ms * 2.0;
                    let bw = self.netem_cfg.forward.bandwidth_kbps.max(1.0);
                    let ser_ms = (1052.0 * 8.0) / bw;
                    let bdp_pkts = if self.netem_cfg.forward.bandwidth_kbps > 0.0 {
                        (rtt_min / ser_ms).max(1.0)
                    } else {
                        1.0
                    };
                    let p_ok = (1.0 - self.netem_cfg.forward.loss_pct / 100.0)
                        * (1.0 - self.netem_cfg.reverse.loss_pct / 100.0)
                        * 100.0;
                    ui.label(RichText::new(format!("RTT (min)     : {rtt_min:.0} ms")).size(10.0));
                    ui.label(
                        RichText::new(format!("serialisation : {ser_ms:.2} ms/pkt")).size(10.0),
                    );
                    ui.label(
                        RichText::new(format!("BDP           : {bdp_pkts:.1} pkts")).size(10.0),
                    );
                    ui.label(RichText::new(format!("P(pkt+ack ok) : {p_ok:.1} %")).size(10.0));
                });
            });

        // Right Packet Inspector on Lab & Packets tabs
        if matches!(self.tab, NavTab::Lab | NavTab::Packets) {
            egui::SidePanel::right("packet_inspector")
                .default_width(290.0)
                .resizable(true)
                .frame(
                    egui::Frame::none()
                        .fill(BG)
                        .inner_margin(egui::Margin::same(8.0)),
                )
                .show(ctx, |ui| {
                    // Align top edge of Packet Inspector with the SENDER (UDP) / Capture Table box
                    ui.add_space(31.0);
                    let selected = self
                        .selected_pkt_id
                        .and_then(|id| self.engine.packets.iter().find(|p| p.id == id))
                        .or_else(|| self.engine.packets.back());
                    render_packet_inspector(ui, selected);
                });
        }

        // Central Main View
        egui::CentralPanel::default()
            .frame(
                egui::Frame::none()
                    .fill(BG)
                    .inner_margin(egui::Margin::same(8.0)),
            )
            .show(ctx, |ui| match self.tab {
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
                    &self.search_query,
                    &mut self.selected_pkt_id,
                ),
                NavTab::Metrics => render_metrics_view(ui, &self.engine),
                NavTab::Benchmarks => render_benchmarks_view(
                    ui,
                    &mut self.engine,
                    &self.t_cfg,
                    &self.netem_cfg,
                    &mut self.bench_metric,
                    &mut self.export_status,
                ),
                NavTab::Spec => render_spec_view(ui),
            });
    }
}
