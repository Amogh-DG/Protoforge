use crate::config::{ReliabilityMode, TransportConfig};
use crate::congestion::CongestionController;
use crate::error::CoreError;
use crate::rtt::RttEstimator;
use crate::telemetry::{
    ConnectionState, MetricSample, PacketDirection, PacketEvent, PacketStatus, TelemetryEvent,
    TransferStats,
};
use protoforge_wire::{seq_lt, Packet, PacketFlags, PacketType};
use rand::Rng;
use std::collections::{BTreeMap, HashMap};
use std::net::SocketAddr;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};
use tokio::net::UdpSocket;
use tokio::sync::mpsc;

static EVENT_SEQ: AtomicU64 = AtomicU64::new(1);

fn next_event_id() -> u64 {
    EVENT_SEQ.fetch_add(1, Ordering::Relaxed)
}

/// Shared cancellation handle for aborting active transfers cleanly.
#[derive(Debug, Clone, Default)]
pub struct CancelToken {
    cancelled: Arc<AtomicBool>,
}

impl CancelToken {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    pub fn cancel(&self) {
        self.cancelled.store(true, Ordering::SeqCst);
    }

    #[must_use]
    pub fn is_cancelled(&self) -> bool {
        self.cancelled.load(Ordering::SeqCst)
    }
}

/// Optional sink for real-time telemetry events (non-blocking `try_send`).
pub type TelemetrySender = mpsc::Sender<TelemetryEvent>;

fn emit(tx: Option<&TelemetrySender>, ev: TelemetryEvent) {
    if let Some(sender) = tx {
        let _ = sender.try_send(ev);
    }
}

#[derive(Debug, Clone)]
struct InFlightPacket {
    packet: Packet,
    first_sent: Instant,
    last_sent: Instant,
    rtx_count: u32,
    acked: bool,
}

/// A payload segment to transmit over the reliable transport.
#[derive(Debug, Clone)]
pub struct OutboundSegment {
    pub flags: PacketFlags,
    pub payload: Vec<u8>,
}

/// Runs the sender state machine over a real `UdpSocket`.
#[allow(clippy::too_many_lines, clippy::too_many_arguments)]
pub async fn send_segments(
    socket: &UdpSocket,
    remote_addr: SocketAddr,
    segments: &[OutboundSegment],
    filename: &str,
    total_file_bytes: u64,
    sha256_expected: &str,
    config: &TransportConfig,
    telemetry: Option<&TelemetrySender>,
    cancel: &CancelToken,
) -> Result<TransferStats, CoreError> {
    let session_start = Instant::now();
    let conn_id: u32 = rand::thread_rng().gen_range(1..=u32::MAX);
    let mut rtt = RttEstimator::new(config.initial_rto_ms, config.min_rto_ms, config.max_rto_ms);
    let configured_win = match config.mode {
        ReliabilityMode::StopAndWait => 1,
        ReliabilityMode::GoBackN | ReliabilityMode::SelectiveRepeat => config.window_size.max(1),
    };
    let mut cc = CongestionController::new(config.congestion_control_enabled, configured_win);
    let mut rwnd: u16 = config.rx_buffer_capacity.max(1) as u16;

    let mut stats = TransferStats {
        filename: filename.to_string(),
        bytes_total: total_file_bytes,
        segments_total: segments.len() as u32,
        sha256_expected: sha256_expected.to_string(),
        ..Default::default()
    };

    emit(
        telemetry,
        TelemetryEvent::State(ConnectionState::Connecting),
    );

    // --- 1. Handshake (INIT -> INIT_ACK) ---
    let handshake_deadline = Instant::now() + Duration::from_millis(config.handshake_timeout_ms);
    let mut recv_buf = vec![0u8; 2048];
    let mut handshake_ok = false;

    while Instant::now() < handshake_deadline {
        if cancel.is_cancelled() {
            let rst = Packet::new(
                PacketType::Rst,
                PacketFlags::RST,
                conn_id,
                0,
                0,
                0,
                0,
                vec![],
            );
            if let Ok(raw) = rst.encode() {
                let _ = socket.send_to(&raw, remote_addr).await;
            }
            emit(telemetry, TelemetryEvent::State(ConnectionState::Closed));
            return Err(CoreError::Cancelled);
        }

        let ts_ms = session_start.elapsed().as_millis() as u32;
        let init_pkt = Packet::new(
            PacketType::Init,
            PacketFlags::SYN,
            conn_id,
            0,
            0,
            configured_win as u16,
            ts_ms,
            vec![],
        );
        let raw = init_pkt.encode()?;
        socket.send_to(&raw, remote_addr).await?;
        stats.packets_sent += 1;

        emit(
            telemetry,
            TelemetryEvent::Packet(PacketEvent {
                id: next_event_id(),
                direction: PacketDirection::SenderToReceiver,
                send_time_ms: f64::from(ts_ms),
                arrive_time_ms: f64::from(ts_ms),
                status: PacketStatus::Delivered,
                rtx_attempt: 0,
                packet: init_pkt,
                raw_bytes: raw,
                info: format!("INIT conn=0x{conn_id:08X}"),
            }),
        );

        let wait_dur = Duration::from_millis(rtt.rto_ms().min(500));
        match tokio::time::timeout(wait_dur, socket.recv_from(&mut recv_buf)).await {
            Ok(Ok((n, _src))) => {
                if let Ok(pkt) = Packet::decode(&recv_buf[..n]) {
                    if pkt.conn_id == conn_id && pkt.pkt_type == PacketType::InitAck {
                        rwnd = pkt.wnd.max(1);
                        let now_ms = session_start.elapsed().as_millis() as f64;
                        let rtt_sample = (now_ms - f64::from(ts_ms)).max(0.5);
                        rtt.update(rtt_sample);
                        emit(
                            telemetry,
                            TelemetryEvent::Packet(PacketEvent {
                                id: next_event_id(),
                                direction: PacketDirection::ReceiverToSender,
                                send_time_ms: f64::from(pkt.ts),
                                arrive_time_ms: now_ms,
                                status: PacketStatus::Acked,
                                rtx_attempt: 0,
                                packet: pkt,
                                raw_bytes: recv_buf[..n].to_vec(),
                                info: format!("INIT_ACK wnd={rwnd}"),
                            }),
                        );
                        handshake_ok = true;
                        break;
                    } else if pkt.conn_id == conn_id && pkt.pkt_type == PacketType::Rst {
                        emit(telemetry, TelemetryEvent::State(ConnectionState::Failed));
                        return Err(CoreError::ConnectionReset);
                    }
                }
            }
            Ok(Err(e)) if e.kind() == std::io::ErrorKind::ConnectionReset => {
                // On Windows, ICMP Port Unreachable surfaces as ConnectionReset on recv_from.
                // Retry until handshake_timeout_ms expires.
                tokio::time::sleep(Duration::from_millis(25)).await;
                rtt.backoff();
            }
            Ok(Err(e)) => return Err(CoreError::Io(e)),
            Err(_) => {
                rtt.backoff();
            }
        }
    }

    if !handshake_ok {
        emit(telemetry, TelemetryEvent::State(ConnectionState::Failed));
        return Err(CoreError::Timeout(config.handshake_timeout_ms));
    }

    emit(
        telemetry,
        TelemetryEvent::State(ConnectionState::Established),
    );

    // --- 2. Data Transmission ---
    let total = segments.len() as u32;
    let mut base: u32 = 0;
    let mut next_seq: u32 = 0;
    let mut in_flight: BTreeMap<u32, InFlightPacket> = BTreeMap::new();
    let mut gbn_timer_start: Option<Instant> = None;
    let mut last_metric_emit = Instant::now();
    let mut rtt_samples_sum = 0.0_f64;
    let mut rtt_samples_cnt = 0_u64;

    while base < total {
        if cancel.is_cancelled() {
            let rst = Packet::new(
                PacketType::Rst,
                PacketFlags::RST,
                conn_id,
                next_seq,
                0,
                0,
                session_start.elapsed().as_millis() as u32,
                vec![],
            );
            if let Ok(raw) = rst.encode() {
                let _ = socket.send_to(&raw, remote_addr).await;
            }
            emit(telemetry, TelemetryEvent::State(ConnectionState::Closed));
            return Err(CoreError::Cancelled);
        }

        let eff_win = match config.mode {
            ReliabilityMode::StopAndWait => 1,
            ReliabilityMode::GoBackN | ReliabilityMode::SelectiveRepeat => {
                cc.effective_window(config.flow_control_enabled, rwnd)
            }
        };

        // Send new segments within the effective window
        while next_seq < total && ((next_seq - base) as usize) < eff_win {
            let seg = &segments[next_seq as usize];
            let ts_ms = session_start.elapsed().as_millis() as u32;
            let mut flags = seg.flags;
            if next_seq + 1 == total {
                flags = flags.with(PacketFlags::EOF);
            }
            let pkt = Packet::new(
                PacketType::Data,
                flags,
                conn_id,
                next_seq,
                0,
                configured_win as u16,
                ts_ms,
                seg.payload.clone(),
            );
            let raw = pkt.encode()?;
            socket.send_to(&raw, remote_addr).await?;
            stats.packets_sent += 1;

            let now = Instant::now();
            if gbn_timer_start.is_none() {
                gbn_timer_start = Some(now);
            }

            emit(
                telemetry,
                TelemetryEvent::Packet(PacketEvent {
                    id: next_event_id(),
                    direction: PacketDirection::SenderToReceiver,
                    send_time_ms: f64::from(ts_ms),
                    arrive_time_ms: f64::from(ts_ms),
                    status: PacketStatus::Delivered,
                    rtx_attempt: 0,
                    packet: pkt.clone(),
                    raw_bytes: raw,
                    info: format!("DATA seq={next_seq} len={}", seg.payload.len()),
                }),
            );

            in_flight.insert(
                next_seq,
                InFlightPacket {
                    packet: pkt,
                    first_sent: now,
                    last_sent: now,
                    rtx_count: 0,
                    acked: false,
                },
            );
            next_seq += 1;
        }

        // Determine next timeout wait duration
        let rto_dur = Duration::from_millis(rtt.rto_ms());
        let wait_dur = match config.mode {
            ReliabilityMode::StopAndWait | ReliabilityMode::GoBackN => {
                if let Some(start) = gbn_timer_start {
                    rto_dur
                        .saturating_sub(start.elapsed())
                        .max(Duration::from_millis(5))
                } else {
                    Duration::from_millis(20)
                }
            }
            ReliabilityMode::SelectiveRepeat => {
                let min_rem = in_flight
                    .values()
                    .filter(|slot| !slot.acked)
                    .map(|slot| rto_dur.saturating_sub(slot.last_sent.elapsed()))
                    .min()
                    .unwrap_or(Duration::from_millis(20));
                min_rem.max(Duration::from_millis(5))
            }
        };

        // Wait for ACK or timeout
        match tokio::time::timeout(wait_dur, socket.recv_from(&mut recv_buf)).await {
            Ok(Ok((n, _src))) => {
                let now = Instant::now();
                let now_ms = session_start.elapsed().as_millis() as f64;
                match Packet::decode(&recv_buf[..n]) {
                    Ok(pkt) if pkt.conn_id == conn_id => match pkt.pkt_type {
                        PacketType::Ack => {
                            rwnd = pkt.wnd.max(1);
                            let mut newly_acked = 0usize;

                            if config.mode == ReliabilityMode::SelectiveRepeat
                                && pkt.flags.contains(PacketFlags::SACK)
                            {
                                // Individual ACK for pkt.seq, plus cumulative ack up to pkt.ack
                                if let Some(slot) = in_flight.get_mut(&pkt.seq) {
                                    if !slot.acked {
                                        slot.acked = true;
                                        newly_acked += 1;
                                        if slot.rtx_count == 0 {
                                            let sample =
                                                now.duration_since(slot.first_sent).as_secs_f64()
                                                    * 1000.0;
                                            rtt.update(sample);
                                            rtt_samples_sum += sample;
                                            rtt_samples_cnt += 1;
                                        }
                                    }
                                }
                                for seq_k in base..pkt.ack.min(next_seq) {
                                    if let Some(slot) = in_flight.get_mut(&seq_k) {
                                        if !slot.acked {
                                            slot.acked = true;
                                            newly_acked += 1;
                                        }
                                    }
                                }
                                while let Some(slot) = in_flight.get(&base) {
                                    if slot.acked {
                                        if let Some(removed) = in_flight.remove(&base) {
                                            if !removed.packet.flags.contains(PacketFlags::META) {
                                                stats.bytes_transferred +=
                                                    removed.packet.payload.len() as u64;
                                            }
                                            stats.segments_acked += 1;
                                            stats.packets_acked += 1;
                                        }
                                        base += 1;
                                    } else {
                                        break;
                                    }
                                }
                            } else {
                                // Cumulative ACK (Stop-and-Wait / Go-Back-N)
                                if seq_lt(base, pkt.ack) && pkt.ack <= next_seq {
                                    let mut seq_k = base;
                                    while seq_lt(seq_k, pkt.ack) {
                                        if let Some(removed) = in_flight.remove(&seq_k) {
                                            newly_acked += 1;
                                            if !removed.packet.flags.contains(PacketFlags::META) {
                                                stats.bytes_transferred +=
                                                    removed.packet.payload.len() as u64;
                                            }
                                            stats.segments_acked += 1;
                                            stats.packets_acked += 1;
                                            if removed.rtx_count == 0 && seq_k + 1 == pkt.ack {
                                                let sample = now
                                                    .duration_since(removed.first_sent)
                                                    .as_secs_f64()
                                                    * 1000.0;
                                                rtt.update(sample);
                                                rtt_samples_sum += sample;
                                                rtt_samples_cnt += 1;
                                            }
                                        }
                                        seq_k = seq_k.wrapping_add(1);
                                    }
                                    base = pkt.ack;
                                    gbn_timer_start =
                                        if base < next_seq { Some(now) } else { None };
                                }
                            }

                            cc.on_ack(newly_acked);

                            emit(
                                telemetry,
                                TelemetryEvent::Packet(PacketEvent {
                                    id: next_event_id(),
                                    direction: PacketDirection::ReceiverToSender,
                                    send_time_ms: f64::from(pkt.ts),
                                    arrive_time_ms: now_ms,
                                    status: PacketStatus::Acked,
                                    rtx_attempt: 0,
                                    packet: pkt.clone(),
                                    raw_bytes: recv_buf[..n].to_vec(),
                                    info: format!("ACK next={} win={rwnd}", pkt.ack),
                                }),
                            );
                        }
                        PacketType::Rst => {
                            emit(telemetry, TelemetryEvent::State(ConnectionState::Failed));
                            return Err(CoreError::ConnectionReset);
                        }
                        _ => {}
                    },
                    Ok(_) => {} // Wrong conn_id
                    Err(_) => {
                        stats.crc_failures += 1;
                    }
                }
            }
            Ok(Err(e)) if e.kind() == std::io::ErrorKind::ConnectionReset => {
                // On Windows, ICMP Port Unreachable surfaces as ConnectionReset on recv_from.
                // Retry until handshake_timeout_ms expires.
                tokio::time::sleep(Duration::from_millis(25)).await;
                rtt.backoff();
            }
            Ok(Err(e)) => return Err(CoreError::Io(e)),
            Err(_) => {
                // Timeout check!
                let now = Instant::now();
                let mut timed_out = false;

                match config.mode {
                    ReliabilityMode::StopAndWait | ReliabilityMode::GoBackN => {
                        if gbn_timer_start.is_some_and(|s| now.duration_since(s) >= rto_dur) {
                            timed_out = true;
                            rtt.backoff();
                            cc.on_timeout();
                            gbn_timer_start = Some(now);

                            for (&seq_k, slot) in &mut in_flight {
                                slot.rtx_count += 1;
                                if slot.rtx_count > config.max_retransmits {
                                    emit(telemetry, TelemetryEvent::State(ConnectionState::Failed));
                                    return Err(CoreError::MaxRetransmitsExceeded(
                                        config.max_retransmits,
                                    ));
                                }
                                slot.last_sent = now;
                                slot.packet.flags = slot.packet.flags.with(PacketFlags::RTX);
                                slot.packet.ts = session_start.elapsed().as_millis() as u32;
                                let raw = slot.packet.encode()?;
                                socket.send_to(&raw, remote_addr).await?;
                                stats.packets_sent += 1;
                                stats.retransmissions += 1;

                                emit(
                                    telemetry,
                                    TelemetryEvent::Packet(PacketEvent {
                                        id: next_event_id(),
                                        direction: PacketDirection::SenderToReceiver,
                                        send_time_ms: f64::from(slot.packet.ts),
                                        arrive_time_ms: f64::from(slot.packet.ts),
                                        status: PacketStatus::Retransmitted,
                                        rtx_attempt: slot.rtx_count,
                                        packet: slot.packet.clone(),
                                        raw_bytes: raw,
                                        info: format!("DATA seq={seq_k} [RTX #{}]", slot.rtx_count),
                                    }),
                                );
                            }
                        }
                    }
                    ReliabilityMode::SelectiveRepeat => {
                        let mut any_expired = false;
                        for (&seq_k, slot) in &mut in_flight {
                            if !slot.acked && now.duration_since(slot.last_sent) >= rto_dur {
                                any_expired = true;
                                slot.rtx_count += 1;
                                if slot.rtx_count > config.max_retransmits {
                                    emit(telemetry, TelemetryEvent::State(ConnectionState::Failed));
                                    return Err(CoreError::MaxRetransmitsExceeded(
                                        config.max_retransmits,
                                    ));
                                }
                                slot.last_sent = now;
                                slot.packet.flags = slot.packet.flags.with(PacketFlags::RTX);
                                slot.packet.ts = session_start.elapsed().as_millis() as u32;
                                let raw = slot.packet.encode()?;
                                socket.send_to(&raw, remote_addr).await?;
                                stats.packets_sent += 1;
                                stats.retransmissions += 1;

                                emit(
                                    telemetry,
                                    TelemetryEvent::Packet(PacketEvent {
                                        id: next_event_id(),
                                        direction: PacketDirection::SenderToReceiver,
                                        send_time_ms: f64::from(slot.packet.ts),
                                        arrive_time_ms: f64::from(slot.packet.ts),
                                        status: PacketStatus::Retransmitted,
                                        rtx_attempt: slot.rtx_count,
                                        packet: slot.packet.clone(),
                                        raw_bytes: raw,
                                        info: format!(
                                            "DATA seq={seq_k} [SR RTX #{}]",
                                            slot.rtx_count
                                        ),
                                    }),
                                );
                            }
                        }
                        if any_expired {
                            timed_out = true;
                            rtt.backoff();
                            cc.on_timeout();
                        }
                    }
                }
                let _ = timed_out;
            }
        }

        // Emit periodic metrics & progress (every 50ms)
        if last_metric_emit.elapsed() >= Duration::from_millis(50) {
            last_metric_emit = Instant::now();
            let elapsed_s = session_start.elapsed().as_secs_f64().max(0.001);
            let goodput_kbps = (stats.bytes_transferred as f64 * 8.0) / (elapsed_s * 1000.0);
            let retx_rate_pct = if stats.packets_sent > 0 {
                (stats.retransmissions as f64 / stats.packets_sent as f64) * 100.0
            } else {
                0.0
            };
            stats.duration_s = elapsed_s;
            stats.goodput_kbps = goodput_kbps;
            emit(
                telemetry,
                TelemetryEvent::Metrics(MetricSample {
                    time_s: elapsed_s,
                    goodput_kbps,
                    srtt_ms: rtt.srtt_ms(),
                    last_rtt_ms: rtt.last_rtt_ms(),
                    rto_ms: rtt.rto_f64(),
                    cwnd: cc.cwnd(),
                    ssthresh: cc.ssthresh(),
                    rwnd,
                    in_flight: in_flight.values().filter(|s| !s.acked).count(),
                    effective_window: eff_win,
                    retx_rate_pct,
                    drops_total: stats.drops,
                    crc_failures: stats.crc_failures,
                    queue_delay_ms: 0.0,
                }),
            );
            emit(telemetry, TelemetryEvent::Progress(stats.clone()));
        }
    }

    // --- 3. Connection Termination (FIN -> FIN|ACK) ---
    emit(telemetry, TelemetryEvent::State(ConnectionState::Closing));
    for attempt in 0..5 {
        let ts_ms = session_start.elapsed().as_millis() as u32;
        let fin_pkt = Packet::new(
            PacketType::Fin,
            if attempt > 0 {
                PacketFlags::FIN.with(PacketFlags::RTX)
            } else {
                PacketFlags::FIN
            },
            conn_id,
            total,
            0,
            configured_win as u16,
            ts_ms,
            vec![],
        );
        let raw = fin_pkt.encode()?;
        socket.send_to(&raw, remote_addr).await?;
        stats.packets_sent += 1;

        let wait_dur = Duration::from_millis(rtt.rto_ms().clamp(80, 400));
        if let Ok(Ok((n, _))) =
            tokio::time::timeout(wait_dur, socket.recv_from(&mut recv_buf)).await
        {
            if let Ok(pkt) = Packet::decode(&recv_buf[..n]) {
                if pkt.conn_id == conn_id && pkt.pkt_type == PacketType::Fin {
                    break;
                }
            }
        }
    }

    let elapsed_s = session_start.elapsed().as_secs_f64().max(0.001);
    stats.duration_s = elapsed_s;
    stats.goodput_kbps = (stats.bytes_transferred as f64 * 8.0) / (elapsed_s * 1000.0);
    stats.avg_rtt_ms = if rtt_samples_cnt > 0 {
        rtt_samples_sum / rtt_samples_cnt as f64
    } else {
        rtt.srtt_ms()
    };
    stats.success = true;
    stats.integrity_verified = true;

    emit(telemetry, TelemetryEvent::Progress(stats.clone()));
    emit(telemetry, TelemetryEvent::State(ConnectionState::Closed));
    Ok(stats)
}

/// Runs the receiver state machine over a real `UdpSocket`, invoking `on_deliver` in order.
#[allow(clippy::too_many_lines)]
pub async fn receive_segments<F>(
    socket: &UdpSocket,
    config: &TransportConfig,
    telemetry: Option<&TelemetrySender>,
    cancel: &CancelToken,
    mut on_deliver: F,
) -> Result<(), CoreError>
where
    F: FnMut(PacketFlags, &[u8]) -> Result<(), CoreError>,
{
    let session_start = Instant::now();
    let mut recv_buf = vec![0u8; 2048];
    let rx_cap = config.rx_buffer_capacity.max(1);

    emit(telemetry, TelemetryEvent::State(ConnectionState::Idle));

    // Wait for INIT
    let (conn_id, peer_addr) = loop {
        if cancel.is_cancelled() {
            return Err(CoreError::Cancelled);
        }
        match tokio::time::timeout(Duration::from_millis(100), socket.recv_from(&mut recv_buf))
            .await
        {
            Ok(Ok((n, src))) => {
                if let Ok(pkt) = Packet::decode(&recv_buf[..n]) {
                    if pkt.pkt_type == PacketType::Init {
                        let ts_ms = session_start.elapsed().as_millis() as u32;
                        let init_ack = Packet::new(
                            PacketType::InitAck,
                            PacketFlags::SYN.with(PacketFlags::ACK),
                            pkt.conn_id,
                            0,
                            1,
                            rx_cap as u16,
                            ts_ms,
                            vec![],
                        );
                        let raw = init_ack.encode()?;
                        socket.send_to(&raw, src).await?;
                        emit(
                            telemetry,
                            TelemetryEvent::State(ConnectionState::Established),
                        );
                        break (pkt.conn_id, src);
                    }
                }
            }
            Ok(Err(e)) if e.kind() == std::io::ErrorKind::ConnectionReset => {
                // On Windows, ICMP Port Unreachable surfaces as ConnectionReset on recv_from.
                // Retry until handshake_timeout_ms expires.
                tokio::time::sleep(Duration::from_millis(25)).await;
            }
            Ok(Err(e)) => return Err(CoreError::Io(e)),
            Err(_) => {}
        }
    };

    let mut expected_seq: u32 = 0;
    let mut ooo_buffer: BTreeMap<u32, (PacketFlags, Vec<u8>)> = BTreeMap::new();
    let mut seen_packets: HashMap<u32, Instant> = HashMap::new();
    let mut last_drain = Instant::now();
    let drain_interval = if config.rx_app_read_rate_pps > 0 {
        Some(Duration::from_secs_f64(
            1.0 / f64::from(config.rx_app_read_rate_pps),
        ))
    } else {
        None
    };

    loop {
        if cancel.is_cancelled() {
            let rst = Packet::new(
                PacketType::Rst,
                PacketFlags::RST,
                conn_id,
                0,
                0,
                0,
                0,
                vec![],
            );
            if let Ok(raw) = rst.encode() {
                let _ = socket.send_to(&raw, peer_addr).await;
            }
            emit(telemetry, TelemetryEvent::State(ConnectionState::Closed));
            return Err(CoreError::Cancelled);
        }

        match tokio::time::timeout(Duration::from_millis(200), socket.recv_from(&mut recv_buf))
            .await
        {
            Ok(Ok((n, src))) => {
                let pkt = match Packet::decode(&recv_buf[..n]) {
                    Ok(p) => p,
                    Err(_) => continue,
                };
                if pkt.conn_id != conn_id {
                    continue;
                }

                let ts_ms = session_start.elapsed().as_millis() as u32;
                let avail_wnd = rx_cap.saturating_sub(ooo_buffer.len()).max(1) as u16;

                match pkt.pkt_type {
                    PacketType::Init => {
                        // Duplicate INIT (INIT_ACK was lost)
                        let init_ack = Packet::new(
                            PacketType::InitAck,
                            PacketFlags::SYN.with(PacketFlags::ACK),
                            conn_id,
                            0,
                            1,
                            avail_wnd,
                            ts_ms,
                            vec![],
                        );
                        let raw = init_ack.encode()?;
                        socket.send_to(&raw, src).await?;
                    }
                    PacketType::Data => {
                        // Optional simulated app read-rate pacing for flow-control demos
                        if let Some(interval) = drain_interval {
                            let elapsed = last_drain.elapsed();
                            if elapsed < interval {
                                tokio::time::sleep(interval - elapsed).await;
                            }
                            last_drain = Instant::now();
                        }

                        match config.mode {
                            ReliabilityMode::StopAndWait | ReliabilityMode::GoBackN => {
                                if pkt.seq == expected_seq {
                                    on_deliver(pkt.flags, &pkt.payload)?;
                                    expected_seq = expected_seq.wrapping_add(1);
                                }
                                let ack = Packet::new(
                                    PacketType::Ack,
                                    PacketFlags::ACK,
                                    conn_id,
                                    pkt.seq,
                                    expected_seq,
                                    rx_cap as u16,
                                    ts_ms,
                                    vec![],
                                );
                                let raw = ack.encode()?;
                                socket.send_to(&raw, src).await?;
                            }
                            ReliabilityMode::SelectiveRepeat => {
                                if pkt.seq == expected_seq {
                                    on_deliver(pkt.flags, &pkt.payload)?;
                                    expected_seq = expected_seq.wrapping_add(1);
                                    while let Some((fl, data)) = ooo_buffer.remove(&expected_seq) {
                                        on_deliver(fl, &data)?;
                                        expected_seq = expected_seq.wrapping_add(1);
                                    }
                                } else if !seq_lt(pkt.seq, expected_seq)
                                    && (pkt.seq.wrapping_sub(expected_seq) as usize) < rx_cap
                                {
                                    ooo_buffer
                                        .entry(pkt.seq)
                                        .or_insert((pkt.flags, pkt.payload));
                                }
                                seen_packets.insert(pkt.seq, Instant::now());
                                let new_wnd = rx_cap.saturating_sub(ooo_buffer.len()).max(1) as u16;
                                let ack = Packet::new(
                                    PacketType::Ack,
                                    PacketFlags::ACK.with(PacketFlags::SACK),
                                    conn_id,
                                    pkt.seq,
                                    expected_seq,
                                    new_wnd,
                                    ts_ms,
                                    vec![],
                                );
                                let raw = ack.encode()?;
                                socket.send_to(&raw, src).await?;
                            }
                        }
                    }
                    PacketType::Fin => {
                        let fin_ack = Packet::new(
                            PacketType::Fin,
                            PacketFlags::FIN.with(PacketFlags::ACK),
                            conn_id,
                            pkt.seq,
                            expected_seq,
                            rx_cap as u16,
                            ts_ms,
                            vec![],
                        );
                        let raw = fin_ack.encode()?;
                        socket.send_to(&raw, src).await?;
                        emit(telemetry, TelemetryEvent::State(ConnectionState::Closed));
                        return Ok(());
                    }
                    PacketType::Rst => {
                        emit(telemetry, TelemetryEvent::State(ConnectionState::Failed));
                        return Err(CoreError::ConnectionReset);
                    }
                    _ => {}
                }
            }
            Ok(Err(e)) if e.kind() == std::io::ErrorKind::ConnectionReset => {
                // On Windows, ICMP Port Unreachable surfaces as ConnectionReset on recv_from.
                // Retry until handshake_timeout_ms expires.
                tokio::time::sleep(Duration::from_millis(25)).await;
            }
            Ok(Err(e)) => return Err(CoreError::Io(e)),
            Err(_) => {}
        }
    }
}
