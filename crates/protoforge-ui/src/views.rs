use crate::engine::LabEngine;
use crate::theme::{
    draw_panel_frame, BG, BLUE, DIM, EMBER, GREEN, HAIRLINE, LILAC, PANEL_ALT, RED, TEXT, YELLOW,
};
use egui::{Align2, FontId, Pos2, Rect, RichText, Stroke, Ui, Vec2};
use egui_plot::{Legend, Line, Plot, PlotPoints};
use protoforge_core::{PacketDirection, PacketEvent, PacketStatus, TransportConfig};
use protoforge_lab::export_results;
use protoforge_netem::NetemConfig;
use protoforge_wire::{format_hex_dump, PacketFlags, PacketType};
use std::path::PathBuf;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NavTab {
    Lab,
    Transfer,
    Packets,
    Metrics,
    Benchmarks,
    Spec,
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

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BenchMetric {
    Goodput,
    Completion,
    RetxRatio,
}

/// Renders the right-hand Packet Inspector panel (shared by Lab and Packets views).
pub fn render_packet_inspector(ui: &mut Ui, selected: Option<&PacketEvent>) {
    draw_panel_frame(ui, selected.is_some(), |ui| {
        ui.label(
            RichText::new("PACKET INSPECTOR")
                .size(11.0)
                .color(DIM)
                .strong(),
        );
        ui.separator();

        let Some(ev) = selected else {
            ui.add_space(16.0);
            ui.label(
                RichText::new("Select a packet from the diagram or capture table to inspect its PFv1 wire format and hex dump.")
                    .size(11.0)
                    .color(DIM),
            );
            return;
        };

        let pkt = &ev.packet;
        let status_color = match ev.status {
            PacketStatus::Delivered => BLUE,
            PacketStatus::Acked => GREEN,
            PacketStatus::Retransmitted => YELLOW,
            PacketStatus::Dropped => RED,
            PacketStatus::Corrupted => LILAC,
            PacketStatus::OutOfOrder | PacketStatus::Duplicate => YELLOW,
        };

        let title = if ev.rtx_attempt > 0 {
            format!("{} seq {} · rtx #{}", pkt.pkt_type, pkt.seq, ev.rtx_attempt)
        } else {
            format!("{} seq {}", pkt.pkt_type, pkt.seq)
        };
        ui.label(RichText::new(title).size(14.0).color(BLUE).strong());
        ui.colored_label(status_color, format!("[{}]", ev.status.label()));
        ui.add_space(6.0);

        egui::Grid::new("insp_meta")
            .num_columns(2)
            .spacing([12.0, 3.0])
            .show(ui, |ui| {
                ui.label(RichText::new("direction").size(10.0).color(DIM));
                ui.label(
                    RichText::new(match ev.direction {
                        PacketDirection::SenderToReceiver => "sender -> receiver",
                        PacketDirection::ReceiverToSender => "receiver -> sender",
                    })
                    .size(10.0)
                    .color(TEXT),
                );
                ui.end_row();

                ui.label(RichText::new("t(send)").size(10.0).color(DIM));
                ui.label(
                    RichText::new(format!("{:.2} ms", ev.send_time_ms))
                        .size(10.0)
                        .color(TEXT),
                );
                ui.end_row();

                ui.label(RichText::new("t(arrive)").size(10.0).color(DIM));
                ui.label(
                    RichText::new(format!("{:.2} ms", ev.arrive_time_ms))
                        .size(10.0)
                        .color(TEXT),
                );
                ui.end_row();

                ui.label(RichText::new("wire size").size(10.0).color(DIM));
                ui.label(
                    RichText::new(format!(
                        "{} B (24 + {} + 4)",
                        pkt.wire_len(),
                        pkt.payload.len()
                    ))
                    .size(10.0)
                    .color(TEXT),
                );
                ui.end_row();
            });

        ui.add_space(8.0);
        ui.label(
            RichText::new("WIRE FORMAT · 32-BIT ROWS")
                .size(10.0)
                .color(DIM),
        );
        ui.separator();

        egui::Grid::new("wire_rows")
            .num_columns(3)
            .spacing([8.0, 4.0])
            .striped(true)
            .show(ui, |ui| {
                ui.label(RichText::new("magic\n0x5046").size(10.0).color(BLUE));
                ui.label(
                    RichText::new(format!("ver|type\nv{} · {}", pkt.version, pkt.pkt_type))
                        .size(10.0)
                        .color(BLUE),
                );
                ui.label(
                    RichText::new(format!(
                        "flags\n0x{:02X} ({})",
                        pkt.flags.0,
                        pkt.flags.label()
                    ))
                    .size(10.0)
                    .color(TEXT),
                );
                ui.end_row();

                ui.label(
                    RichText::new(format!("conn_id\n0x{:08X}", pkt.conn_id))
                        .size(10.0)
                        .color(TEXT),
                );
                ui.label(
                    RichText::new(format!("seq\n{}", pkt.seq))
                        .size(10.0)
                        .color(BLUE),
                );
                ui.label(
                    RichText::new(format!("ack\n{}", pkt.ack))
                        .size(10.0)
                        .color(GREEN),
                );
                ui.end_row();

                ui.label(
                    RichText::new(format!("wnd\n{}", pkt.wnd))
                        .size(10.0)
                        .color(TEXT),
                );
                ui.label(
                    RichText::new(format!("len\n{}", pkt.payload.len()))
                        .size(10.0)
                        .color(TEXT),
                );
                ui.label(
                    RichText::new(format!("ts\n{} ms", pkt.ts))
                        .size(10.0)
                        .color(TEXT),
                );
                ui.end_row();
            });

        ui.add_space(8.0);
        ui.label(
            RichText::new("HEX DUMP (HEADER + HEAD)")
                .size(10.0)
                .color(DIM),
        );
        ui.separator();
        let dump = format_hex_dump(&ev.raw_bytes, 64);
        egui::ScrollArea::vertical()
            .max_height(150.0)
            .show(ui, |ui| {
                ui.label(RichText::new(dump).size(10.0).color(YELLOW));
            });
    });
}

/// View 1: Live Network Laboratory (Time-Space Diagram + Window Strips + In-Flight Chart).
#[allow(clippy::too_many_arguments)]
pub fn render_lab_view(
    ui: &mut Ui,
    engine: &mut LabEngine,
    t_cfg: &TransportConfig,
    netem_cfg: &NetemConfig,
    playback_speed: &mut f32,
    selected_pkt_id: &mut Option<u64>,
    synthetic_segments: usize,
) {
    // Top control bar
    ui.horizontal(|ui| {
        if engine.running {
            if ui.button(RichText::new("■ ABORT").color(RED)).clicked() {
                engine.abort();
            }
        } else if ui
            .button(RichText::new("▶ START LAB").color(EMBER).strong())
            .clicked()
        {
            engine.start_session(t_cfg.clone(), netem_cfg.clone(), None, synthetic_segments);
        }

        if ui.button("↻ RESET").clicked() {
            engine.reset();
            *selected_pkt_id = None;
        }

        ui.separator();
        ui.label(RichText::new("SPEED").size(10.0).color(DIM));
        for &(label, spd) in &[
            ("0.1x", 0.1_f32),
            ("0.25x", 0.25),
            ("0.5x", 0.5),
            ("1.0x", 1.0),
        ] {
            if ui
                .selectable_label((*playback_speed - spd).abs() < 0.01, label)
                .clicked()
            {
                *playback_speed = spd;
            }
        }

        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.label(
                RichText::new(format!("LAB > {}", t_cfg.mode.label()))
                    .size(10.0)
                    .color(DIM),
            );
        });
    });

    ui.add_space(6.0);

    // Time-Space Diagram Canvas
    draw_panel_frame(ui, true, |ui| {
        ui.horizontal(|ui| {
            ui.label(
                RichText::new("SENDER (UDP)")
                    .size(10.0)
                    .color(EMBER)
                    .strong(),
            );
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.label(
                    RichText::new("RECEIVER (UDP)")
                        .size(10.0)
                        .color(EMBER)
                        .strong(),
                );
            });
        });

        let avail = ui.available_size();
        let diagram_h = (avail.y * 0.56).clamp(180.0, 380.0);
        let (rect, response) =
            ui.allocate_exact_size(Vec2::new(avail.x, diagram_h), egui::Sense::click());
        let p = ui.painter_at(rect);
        p.rect_filled(rect, 0.0, BG);

        let left_x = rect.left() + 48.0;
        let right_x = rect.right() - 48.0;
        p.line_segment(
            [
                Pos2::new(left_x, rect.top()),
                Pos2::new(left_x, rect.bottom()),
            ],
            Stroke::new(1.0_f32, HAIRLINE),
        );
        p.line_segment(
            [
                Pos2::new(right_x, rect.top()),
                Pos2::new(right_x, rect.bottom()),
            ],
            Stroke::new(1.0_f32, HAIRLINE),
        );

        let visible_pkts: Vec<&PacketEvent> = engine.packets.iter().rev().take(48).collect();
        let n = visible_pkts.len().max(1);
        let row_step = (rect.height() - 24.0) / (n as f32).max(12.0);
        let click_pos = response
            .clicked()
            .then(|| response.interact_pointer_pos())
            .flatten();

        for (idx, ev) in visible_pkts.iter().rev().enumerate() {
            let y1 = rect.top() + 12.0 + idx as f32 * row_step;
            let y2 = (y1 + row_step * 0.85).min(rect.bottom() - 8.0);
            let (x1, x2) = match ev.direction {
                PacketDirection::SenderToReceiver => (left_x, right_x),
                PacketDirection::ReceiverToSender => (right_x, left_x),
            };
            let color = match ev.status {
                PacketStatus::Delivered => BLUE,
                PacketStatus::Acked => GREEN,
                PacketStatus::Retransmitted => YELLOW,
                PacketStatus::Dropped => RED,
                PacketStatus::Corrupted => LILAC,
                PacketStatus::OutOfOrder | PacketStatus::Duplicate => YELLOW,
            };

            let is_sel = *selected_pkt_id == Some(ev.id);
            let stroke_w = if is_sel { 2.4 } else { 1.2_f32 };
            let p1 = Pos2::new(x1, y1);
            let p2 = Pos2::new(x2, y2);
            p.line_segment([p1, p2], Stroke::new(stroke_w, color));

            let label = match ev.packet.pkt_type {
                PacketType::Data => format!("#{}", ev.packet.seq),
                PacketType::Ack => format!("A{}", ev.packet.ack),
                other => other.as_str().to_string(),
            };
            p.text(
                Pos2::new(if x1 < x2 { x1 - 4.0 } else { x1 + 4.0 }, y1),
                if x1 < x2 {
                    Align2::RIGHT_CENTER
                } else {
                    Align2::LEFT_CENTER
                },
                label,
                FontId::monospace(9.0),
                color,
            );

            if let Some(cp) = click_pos {
                // Simple bounding-box hit test near the line segment
                let mid_y = (y1 + y2) * 0.5;
                if (cp.y - mid_y).abs() <= (row_step * 0.6).max(6.0) {
                    *selected_pkt_id = Some(ev.id);
                }
            }
        }

        if engine.packets.is_empty() {
            p.text(
                rect.center(),
                Align2::CENTER_CENTER,
                "Press ▶ START LAB to run a live UDP session through protoforge-netem",
                FontId::monospace(12.0),
                DIM,
            );
        }
    });

    ui.add_space(6.0);

    // Sender Window & Receiver Buffer Strip
    draw_panel_frame(ui, false, |ui| {
        let last_m = engine.metrics.back();
        let in_flight = last_m.map_or(0, |m| m.in_flight);
        let eff_win = last_m.map_or(t_cfg.window_size, |m| m.effective_window);
        let acked = engine.stats.segments_acked as usize;

        ui.horizontal(|ui| {
            ui.label(RichText::new("SENDER WINDOW").size(10.0).color(DIM));
            ui.label(
                RichText::new(format!(
                    "acked {acked} · in-flight {in_flight} · eff_win {eff_win}"
                ))
                .size(10.0)
                .color(TEXT),
            );
        });

        let (strip_rect, _) =
            ui.allocate_exact_size(Vec2::new(ui.available_width(), 22.0), egui::Sense::hover());
        let p = ui.painter_at(strip_rect);
        let cells = 32_usize;
        let cell_w = (strip_rect.width() / cells as f32).max(6.0);
        for i in 0..cells {
            let r = Rect::from_min_size(
                Pos2::new(
                    strip_rect.left() + i as f32 * cell_w + 1.0,
                    strip_rect.top() + 2.0,
                ),
                Vec2::new((cell_w - 2.0).max(2.0), 16.0),
            );
            let fill = if i < in_flight {
                YELLOW
            } else if i < eff_win {
                PANEL_ALT
            } else {
                BG
            };
            let stroke = if i < eff_win { EMBER } else { HAIRLINE };
            p.rect_filled(r, 0.0, fill);
            p.rect_stroke(r, 0.0, Stroke::new(1.0_f32, stroke));
        }
    });

    ui.add_space(6.0);

    // Packets in flight vs window limit chart
    draw_panel_frame(ui, false, |ui| {
        ui.label(
            RichText::new("PACKETS IN FLIGHT vs WINDOW LIMIT")
                .size(10.0)
                .color(DIM),
        );
        let flight_pts: PlotPoints = engine
            .metrics
            .iter()
            .map(|m| [m.time_s, m.in_flight as f64])
            .collect();
        let limit_pts: PlotPoints = engine
            .metrics
            .iter()
            .map(|m| [m.time_s, m.effective_window as f64])
            .collect();

        Plot::new("lab_inflight_plot")
            .height(110.0)
            .show_axes([true, true])
            .legend(Legend::default())
            .show(ui, |plot_ui| {
                plot_ui.line(Line::new(flight_pts).name("IN-FLIGHT").color(BLUE));
                plot_ui.line(Line::new(limit_pts).name("LIMIT").color(YELLOW));
            });
    });
}

/// View 2: File Transfer (Queue, Integrity SHA-256, Segment Map).
pub fn render_transfer_view(
    ui: &mut Ui,
    engine: &mut LabEngine,
    t_cfg: &TransportConfig,
    netem_cfg: &NetemConfig,
    selected_file: &mut Option<PathBuf>,
    custom_path_input: &mut String,
) {
    let samples = [
        ("samples/sample_text.txt", "TXT"),
        ("samples/sample_binary.bin", "BIN"),
        ("samples/sample_telemetry.json", "JSON"),
    ];

    ui.columns(2, |cols| {
        // Left column: Outbound Queue + Integrity
        draw_panel_frame(&mut cols[0], true, |ui| {
            ui.label(RichText::new("OUTBOUND FILE QUEUE").size(10.0).color(DIM));
            ui.separator();

            for (path_str, kind) in &samples {
                let p = PathBuf::from(path_str);
                let exists = p.exists();
                let is_sel = selected_file.as_ref() == Some(&p);
                ui.horizontal(|ui| {
                    ui.colored_label(EMBER, format!("[{kind}]"));
                    let label = if exists {
                        (*path_str).to_string()
                    } else {
                        format!("{path_str} (not found)")
                    };
                    if ui.selectable_label(is_sel, label).clicked() && exists {
                        *selected_file = Some(p);
                    }
                });
            }

            ui.add_space(6.0);
            ui.horizontal(|ui| {
                ui.label(RichText::new("Custom path:").size(10.0).color(DIM));
                ui.text_edit_singleline(custom_path_input);
                if ui.button("Select").clicked() && !custom_path_input.trim().is_empty() {
                    *selected_file = Some(PathBuf::from(custom_path_input.trim()));
                }
            });

            ui.add_space(10.0);
            ui.horizontal(|ui| {
                if engine.running {
                    if ui.button(RichText::new("■ ABORT").color(RED)).clicked() {
                        engine.abort();
                    }
                } else {
                    let can_start = selected_file.as_ref().is_some_and(|p| p.exists());
                    if ui
                        .add_enabled(
                            can_start,
                            egui::Button::new(
                                RichText::new("▶ START TRANSFER").color(EMBER).strong(),
                            ),
                        )
                        .clicked()
                    {
                        engine.start_session(
                            t_cfg.clone(),
                            netem_cfg.clone(),
                            selected_file.clone(),
                            0,
                        );
                    }
                }
            });
        });

        cols[0].add_space(6.0);

        draw_panel_frame(&mut cols[0], false, |ui| {
            ui.label(RichText::new("INTEGRITY (SHA-256)").size(10.0).color(DIM));
            ui.separator();
            let st = &engine.stats;
            ui.label(format!(
                "segments acked : {} / {}",
                st.segments_acked, st.segments_total
            ));
            ui.label(format!("crc32 failures : {}", st.crc_failures));
            let sha_status = if st.integrity_verified {
                RichText::new(format!(
                    "VERIFIED: {}",
                    st.sha256_actual.get(..16).unwrap_or(&st.sha256_actual)
                ))
                .color(GREEN)
            } else if engine.running {
                RichText::new("pending...").color(YELLOW)
            } else {
                RichText::new("idle").color(DIM)
            };
            ui.horizontal(|ui| {
                ui.label("reassembled sha256 :");
                ui.label(sha_status);
            });
            if let Some(err) = &engine.last_error {
                ui.colored_label(RED, format!("Error: {err}"));
            }
        });

        // Right column: KPI Summary + Segment Map
        draw_panel_frame(&mut cols[1], false, |ui| {
            let st = &engine.stats;
            let pct = if st.segments_total > 0 {
                (f64::from(st.segments_acked) / f64::from(st.segments_total)) * 100.0
            } else {
                0.0
            };
            let retx_pct = if st.packets_sent > 0 {
                (st.retransmissions as f64 / st.packets_sent as f64) * 100.0
            } else {
                0.0
            };
            egui::Grid::new("xfer_kpis")
                .num_columns(3)
                .spacing([18.0, 8.0])
                .show(ui, |ui| {
                    ui.vertical(|ui| {
                        ui.label(RichText::new("PROGRESS").size(10.0).color(DIM));
                        ui.label(
                            RichText::new(format!("{pct:.1} %"))
                                .size(18.0)
                                .color(TEXT)
                                .strong(),
                        );
                    });
                    ui.vertical(|ui| {
                        ui.label(RichText::new("GOODPUT").size(10.0).color(DIM));
                        ui.label(
                            RichText::new(format!("{:.0} kbit/s", st.goodput_kbps))
                                .size(18.0)
                                .color(TEXT)
                                .strong(),
                        );
                    });
                    ui.vertical(|ui| {
                        ui.label(RichText::new("ELAPSED").size(10.0).color(DIM));
                        ui.label(
                            RichText::new(format!("{:.2} s", st.duration_s))
                                .size(18.0)
                                .color(TEXT)
                                .strong(),
                        );
                    });
                    ui.end_row();
                    ui.vertical(|ui| {
                        ui.label(RichText::new("SENT").size(10.0).color(DIM));
                        ui.label(
                            RichText::new(format!("{} pkts", st.packets_sent))
                                .size(18.0)
                                .color(TEXT)
                                .strong(),
                        );
                    });
                    ui.vertical(|ui| {
                        ui.label(RichText::new("RETRANSMITS").size(10.0).color(DIM));
                        ui.label(
                            RichText::new(format!("{} ({retx_pct:.1}%)", st.retransmissions))
                                .size(18.0)
                                .color(YELLOW)
                                .strong(),
                        );
                    });
                    ui.vertical(|ui| {
                        ui.label(RichText::new("FILE SIZE").size(10.0).color(DIM));
                        ui.label(
                            RichText::new(format!("{} B", st.bytes_total))
                                .size(18.0)
                                .color(TEXT)
                                .strong(),
                        );
                    });
                    ui.end_row();
                });
        });

        cols[1].add_space(6.0);

        draw_panel_frame(&mut cols[1], false, |ui| {
            let total = engine.stats.segments_total.max(1) as usize;
            let acked = engine.stats.segments_acked as usize;
            ui.label(
                RichText::new(format!("SEGMENT MAP ({total} segments)"))
                    .size(10.0)
                    .color(DIM),
            );
            let display_cells = total.min(400);
            let cols_n = 25;
            let rows_n = display_cells.div_ceil(cols_n).max(1);
            let (rect, _) = ui.allocate_exact_size(
                Vec2::new(
                    ui.available_width(),
                    (rows_n as f32 * 14.0).clamp(60.0, 220.0),
                ),
                egui::Sense::hover(),
            );
            let p = ui.painter_at(rect);
            let cw = (rect.width() / cols_n as f32).max(6.0);
            for i in 0..display_cells {
                let r_idx = i / cols_n;
                let c_idx = i % cols_n;
                let cell_rect = Rect::from_min_size(
                    Pos2::new(
                        rect.left() + c_idx as f32 * cw + 1.0,
                        rect.top() + r_idx as f32 * 14.0 + 1.0,
                    ),
                    Vec2::new((cw - 2.0).max(3.0), 11.0),
                );
                let fill = if i < acked { BLUE } else { PANEL_ALT };
                p.rect_filled(cell_rect, 0.0, fill);
                p.rect_stroke(cell_rect, 0.0, Stroke::new(1.0_f32, HAIRLINE));
            }
        });
    });
}

/// View 3: Packet Capture Table.
pub fn render_packets_view(
    ui: &mut Ui,
    engine: &LabEngine,
    filter: &mut PacketFilter,
    search_query: &str,
    selected_pkt_id: &mut Option<u64>,
) {
    ui.horizontal(|ui| {
        ui.label(RichText::new("FILTER").size(10.0).color(DIM));
        for &(label, f) in &[
            ("ALL", PacketFilter::All),
            ("DATA", PacketFilter::Data),
            ("ACK", PacketFilter::Ack),
            ("RETX", PacketFilter::Retx),
            ("LOST", PacketFilter::Lost),
            ("CRC", PacketFilter::Crc),
        ] {
            if ui.selectable_label(*filter == f, label).clicked() {
                *filter = f;
            }
        }
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.label(
                RichText::new(format!("{} captured", engine.packets.len()))
                    .size(10.0)
                    .color(DIM),
            );
        });
    });

    ui.separator();

    let q = search_query.to_lowercase();
    let filtered: Vec<&PacketEvent> = engine
        .packets
        .iter()
        .filter(|ev| {
            let pass_filter = match *filter {
                PacketFilter::All => true,
                PacketFilter::Data => ev.packet.pkt_type == PacketType::Data,
                PacketFilter::Ack => ev.packet.pkt_type == PacketType::Ack,
                PacketFilter::Retx => {
                    ev.status == PacketStatus::Retransmitted
                        || ev.packet.flags.contains(PacketFlags::RTX)
                }
                PacketFilter::Lost => ev.status == PacketStatus::Dropped,
                PacketFilter::Crc => ev.status == PacketStatus::Corrupted,
            };
            if !pass_filter {
                return false;
            }
            if q.is_empty() {
                true
            } else {
                ev.info.to_lowercase().contains(&q)
                    || ev.packet.pkt_type.as_str().to_lowercase().contains(&q)
                    || ev.packet.seq.to_string().contains(&q)
            }
        })
        .collect();

    egui::ScrollArea::vertical()
        .auto_shrink([false, false])
        .show(ui, |ui| {
            egui::Grid::new("pkt_capture_table")
                .num_columns(7)
                .spacing([10.0, 3.0])
                .striped(true)
                .show(ui, |ui| {
                    for h in ["NO.", "TIME MS", "TYPE", "SEQ", "ACK", "LEN", "INFO"] {
                        ui.label(RichText::new(h).size(10.0).color(DIM).strong());
                    }
                    ui.end_row();

                    for ev in filtered.iter().rev().take(250) {
                        let color = match ev.status {
                            PacketStatus::Delivered => BLUE,
                            PacketStatus::Acked => GREEN,
                            PacketStatus::Retransmitted => YELLOW,
                            PacketStatus::Dropped => RED,
                            PacketStatus::Corrupted => LILAC,
                            PacketStatus::OutOfOrder | PacketStatus::Duplicate => YELLOW,
                        };
                        let is_sel = *selected_pkt_id == Some(ev.id);
                        if ui
                            .selectable_label(
                                is_sel,
                                RichText::new(format!("{}", ev.id)).size(10.0),
                            )
                            .clicked()
                        {
                            *selected_pkt_id = Some(ev.id);
                        }
                        ui.label(RichText::new(format!("{:.1}", ev.send_time_ms)).size(10.0));
                        ui.label(
                            RichText::new(ev.packet.pkt_type.as_str())
                                .size(10.0)
                                .color(color),
                        );
                        ui.label(RichText::new(format!("{}", ev.packet.seq)).size(10.0));
                        ui.label(RichText::new(format!("{}", ev.packet.ack)).size(10.0));
                        ui.label(RichText::new(format!("{}", ev.packet.payload.len())).size(10.0));
                        ui.label(RichText::new(&ev.info).size(10.0).color(color));
                        ui.end_row();
                    }
                });
        });
}

/// View 4: Performance Analytics (6 KPI Cards + 4 Live Charts).
pub fn render_metrics_view(ui: &mut Ui, engine: &LabEngine) {
    let last = engine.metrics.back();
    let goodput = last.map_or(engine.stats.goodput_kbps, |m| m.goodput_kbps);
    let srtt = last.map_or(0.0, |m| m.srtt_ms);
    let rto = last.map_or(0.0, |m| m.rto_ms);
    let cwnd = last.map_or(0.0, |m| m.cwnd);
    let retx = last.map_or(0.0, |m| m.retx_rate_pct);
    let drops = last.map_or(engine.stats.drops, |m| m.drops_total);

    draw_panel_frame(ui, false, |ui| {
        ui.columns(6, |cols| {
            let cards = [
                ("GOODPUT", format!("{goodput:.0} kbit/s"), TEXT),
                ("SRTT", format!("{srtt:.1} ms"), GREEN),
                ("RTO", format!("{rto:.0} ms"), YELLOW),
                ("CWND", format!("{cwnd:.1} pkts"), BLUE),
                ("RETX RATE", format!("{retx:.1} %"), RED),
                ("DROPS", format!("{drops} pkts"), RED),
            ];
            for (idx, (title, val, col)) in cards.iter().enumerate() {
                cols[idx].label(RichText::new(*title).size(10.0).color(DIM));
                cols[idx].label(RichText::new(val).size(15.0).color(*col).strong());
            }
        });
    });

    ui.add_space(6.0);

    let tp_pts: PlotPoints = engine
        .metrics
        .iter()
        .map(|m| [m.time_s, m.goodput_kbps])
        .collect();
    let srtt_pts: PlotPoints = engine
        .metrics
        .iter()
        .map(|m| [m.time_s, m.srtt_ms])
        .collect();
    let rto_pts: PlotPoints = engine
        .metrics
        .iter()
        .map(|m| [m.time_s, m.rto_ms])
        .collect();
    let cwnd_pts: PlotPoints = engine.metrics.iter().map(|m| [m.time_s, m.cwnd]).collect();
    let ssthresh_pts: PlotPoints = engine
        .metrics
        .iter()
        .map(|m| [m.time_s, m.ssthresh])
        .collect();
    let inflight_pts: PlotPoints = engine
        .metrics
        .iter()
        .map(|m| [m.time_s, m.in_flight as f64])
        .collect();
    let retx_pts: PlotPoints = engine
        .metrics
        .iter()
        .map(|m| [m.time_s, m.retx_rate_pct])
        .collect();

    ui.columns(2, |cols| {
        draw_panel_frame(&mut cols[0], false, |ui| {
            ui.label(
                RichText::new("THROUGHPUT (GOODPUT kbit/s)")
                    .size(10.0)
                    .color(DIM),
            );
            Plot::new("m_tp")
                .height(170.0)
                .legend(Legend::default())
                .show(ui, |p| {
                    p.line(Line::new(tp_pts).name("GOODPUT").color(BLUE));
                });
        });

        draw_panel_frame(&mut cols[1], false, |ui| {
            ui.label(
                RichText::new("ROUND-TRIP TIME & RTO (ms)")
                    .size(10.0)
                    .color(DIM),
            );
            Plot::new("m_rtt")
                .height(170.0)
                .legend(Legend::default())
                .show(ui, |p| {
                    p.line(Line::new(rto_pts).name("RTO").color(YELLOW));
                    p.line(Line::new(srtt_pts).name("SRTT").color(GREEN));
                });
        });
    });

    ui.add_space(6.0);

    ui.columns(2, |cols| {
        draw_panel_frame(&mut cols[0], false, |ui| {
            ui.label(
                RichText::new("SENDER WINDOW (CWND / SSTHRESH / IN-FLIGHT)")
                    .size(10.0)
                    .color(DIM),
            );
            Plot::new("m_win")
                .height(170.0)
                .legend(Legend::default())
                .show(ui, |p| {
                    p.line(Line::new(cwnd_pts).name("CWND").color(BLUE));
                    p.line(Line::new(ssthresh_pts).name("SSTHRESH").color(YELLOW));
                    p.line(Line::new(inflight_pts).name("IN-FLIGHT").color(GREEN));
                });
        });

        draw_panel_frame(&mut cols[1], false, |ui| {
            ui.label(
                RichText::new("RETRANSMISSION RATE (%)")
                    .size(10.0)
                    .color(DIM),
            );
            Plot::new("m_retx")
                .height(170.0)
                .legend(Legend::default())
                .show(ui, |p| {
                    p.line(Line::new(retx_pts).name("RETX %").color(RED));
                });
        });
    });
}

/// View 5: Protocol Comparison Benchmarks Matrix.
pub fn render_benchmarks_view(
    ui: &mut Ui,
    engine: &mut LabEngine,
    t_cfg: &TransportConfig,
    netem_cfg: &NetemConfig,
    metric: &mut BenchMetric,
    export_status: &mut String,
) {
    ui.horizontal(|ui| {
        if engine.bench_running {
            ui.label(
                RichText::new("⏳ RUNNING BENCHMARKS...")
                    .color(YELLOW)
                    .strong(),
            );
        } else if ui
            .button(
                RichText::new("▶ RUN BENCHMARK MATRIX")
                    .color(EMBER)
                    .strong(),
            )
            .clicked()
        {
            engine.start_benchmarks(
                t_cfg.window_size,
                netem_cfg.forward.latency_ms,
                netem_cfg.seed,
            );
        }

        if ui.button("EXPORT CSV").clicked() && !engine.benchmark_results.is_empty() {
            let out_dir = PathBuf::from("experiments/gui_export");
            match export_results(&out_dir, &engine.benchmark_results) {
                Ok(()) => *export_status = format!("Exported to {}/results.csv", out_dir.display()),
                Err(e) => *export_status = format!("Export failed: {e}"),
            }
        }

        if !export_status.is_empty() {
            ui.label(
                RichText::new(export_status.as_str())
                    .size(10.0)
                    .color(GREEN),
            );
        }

        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            for &(label, m) in &[
                ("RETX RATIO", BenchMetric::RetxRatio),
                ("COMPLETION", BenchMetric::Completion),
                ("GOODPUT", BenchMetric::Goodput),
            ] {
                if ui.selectable_label(*metric == m, label).clicked() {
                    *metric = m;
                }
            }
        });
    });

    ui.add_space(6.0);

    ui.columns(2, |cols| {
        draw_panel_frame(&mut cols[0], false, |ui| {
            let title = match metric {
                BenchMetric::Goodput => "GOODPUT (kbit/s) vs PACKET LOSS (%)",
                BenchMetric::Completion => "COMPLETION TIME (s) vs PACKET LOSS (%)",
                BenchMetric::RetxRatio => "RETRANSMISSION RATIO (%) vs PACKET LOSS (%)",
            };
            ui.label(RichText::new(title).size(10.0).color(DIM));

            let series_defs = [
                ("STOP-AND-WAIT", LILAC),
                ("GO-BACK-N", YELLOW),
                ("SELECTIVE REPEAT", BLUE),
                ("SR + RENO CC", GREEN),
            ];

            Plot::new("bench_plot")
                .height(320.0)
                .legend(Legend::default())
                .show(ui, |p| {
                    for &(label, color) in &series_defs {
                        let pts: PlotPoints = engine
                            .benchmark_results
                            .iter()
                            .filter(|r| r.protocol_label == label && r.success)
                            .map(|r| {
                                let y = match metric {
                                    BenchMetric::Goodput => r.goodput_kbps,
                                    BenchMetric::Completion => r.duration_s,
                                    BenchMetric::RetxRatio => r.retx_ratio_pct,
                                };
                                [r.loss_pct, y]
                            })
                            .collect();
                        p.line(Line::new(pts).name(label).color(color));
                    }
                });
        });

        draw_panel_frame(&mut cols[1], false, |ui| {
            ui.label(RichText::new("RESULT MATRIX").size(10.0).color(DIM));
            ui.separator();
            let losses = [0.0, 1.0, 2.0, 5.0, 10.0, 20.0];
            let protos = [
                "STOP-AND-WAIT",
                "GO-BACK-N",
                "SELECTIVE REPEAT",
                "SR + RENO CC",
            ];

            egui::Grid::new("bench_matrix")
                .num_columns(7)
                .spacing([10.0, 6.0])
                .striped(true)
                .show(ui, |ui| {
                    ui.label(RichText::new("PROTOCOL").size(10.0).color(DIM).strong());
                    for l in losses {
                        ui.label(
                            RichText::new(format!("{l:.0}%"))
                                .size(10.0)
                                .color(DIM)
                                .strong(),
                        );
                    }
                    ui.end_row();

                    for proto in protos {
                        ui.label(RichText::new(proto).size(10.0).color(TEXT));
                        for l in losses {
                            let cell = engine.benchmark_results.iter().find(|r| {
                                r.protocol_label == proto && (r.loss_pct - l).abs() < 0.01
                            });
                            let txt = match cell {
                                Some(r) if r.success => match metric {
                                    BenchMetric::Goodput => format!("{:.0}", r.goodput_kbps),
                                    BenchMetric::Completion => format!("{:.2}s", r.duration_s),
                                    BenchMetric::RetxRatio => format!("{:.1}%", r.retx_ratio_pct),
                                },
                                Some(_) => "FAIL".to_string(),
                                None => "—".to_string(),
                            };
                            ui.label(RichText::new(txt).size(10.0).color(TEXT));
                        }
                        ui.end_row();
                    }
                });
        });
    });
}

/// View 6: Design Spec & Protocol Reference.
pub fn render_spec_view(ui: &mut Ui) {
    ui.columns(2, |cols| {
        draw_panel_frame(&mut cols[0], false, |ui| {
            ui.label(RichText::new("COLOUR = PROTOCOL SEMANTICS").size(10.0).color(DIM));
            ui.separator();
            let swatches = [
                ("ember · UI", EMBER),
                ("blue · DATA", BLUE),
                ("green · ACK", GREEN),
                ("yellow · RETX / TIMERS", YELLOW),
                ("red · LOST / DROP", RED),
                ("lilac · CRC CORRUPTION", LILAC),
            ];
            for (name, col) in swatches {
                ui.horizontal(|ui| {
                    let (r, _) = ui.allocate_exact_size(Vec2::new(14.0, 14.0), egui::Sense::hover());
                    ui.painter().rect_filled(r, 0.0, col);
                    ui.label(RichText::new(name).size(11.0).color(TEXT));
                });
            }
        });

        draw_panel_frame(&mut cols[1], false, |ui| {
            ui.label(RichText::new("CRATES & PFv1 WIRE FORMAT").size(10.0).color(DIM));
            ui.separator();
            ui.label("protoforge-wire  : PFv1 codec, CRC-32, seq arithmetic");
            ui.label("protoforge-core  : SW, GBN, SR, Reno AIMD, RFC 6298 RTO");
            ui.label("protoforge-netem : bidirectional UDP impairment relay");
            ui.label("protoforge-lab   : automated experiment matrix & CSV/JSON");
            ui.label("protoforge-ui    : native eframe/egui + egui_plot lab");
            ui.add_space(8.0);
            ui.label(
                RichText::new("magic u16 | ver:4 type:4 | flags u8 | conn_id u32 | seq u32 | ack u32 | wnd u16 | len u16 | ts u32 | payload | crc32 u32")
                    .size(10.0)
                    .color(BLUE),
            );
        });
    });
}
