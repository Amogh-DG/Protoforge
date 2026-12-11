//! Automated experiment runner for ProtoForge reliability and congestion control evaluation.

use protoforge_core::{
    receive_segments, run_raw_udp_baseline, run_tcp_baseline, send_segments, CancelToken,
    OutboundSegment, ReliabilityMode, TransportConfig,
};
use protoforge_netem::{run_relay, DirectionImpairment, NetemConfig, NetemHandle, NetemPreset};
use protoforge_wire::PacketFlags;
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::Path;
use std::sync::Arc;
use thiserror::Error;
use tokio::net::UdpSocket;

#[derive(Debug, Error)]
pub enum LabError {
    #[error("core error: {0}")]
    Core(#[from] protoforge_core::CoreError),
    #[error("netem error: {0}")]
    Netem(#[from] protoforge_netem::NetemError),
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),
    #[error("CSV error: {0}")]
    Csv(#[from] csv::Error),
    #[error("JSON error: {0}")]
    Json(#[from] serde_json::Error),
}

/// Configuration for a single experimental trial.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ExperimentTrialConfig {
    pub suite: String,
    pub protocol_label: String,
    pub mode: ReliabilityMode,
    pub congestion_control: bool,
    pub flow_control: bool,
    pub window_size: usize,
    pub payload_bytes: usize,
    pub total_bytes: usize,
    pub loss_pct: f64,
    pub latency_ms: f64,
    pub jitter_ms: f64,
    pub corruption_pct: f64,
    pub bandwidth_kbps: f64,
    pub seed: u64,
    pub trial_index: u32,
}

/// Recorded outcome of a single experimental trial (including failures/timeouts).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ExperimentResult {
    pub suite: String,
    pub protocol_label: String,
    pub mode: String,
    pub congestion_control: bool,
    pub window_size: usize,
    pub total_bytes: usize,
    pub loss_pct: f64,
    pub latency_ms: f64,
    pub bandwidth_kbps: f64,
    pub seed: u64,
    pub trial_index: u32,
    pub success: bool,
    pub integrity_ok: bool,
    pub duration_s: f64,
    pub goodput_kbps: f64,
    pub packets_sent: u64,
    pub packets_acked: u64,
    pub retransmissions: u64,
    pub retx_ratio_pct: f64,
    pub avg_rtt_ms: f64,
    pub error: Option<String>,
}

/// Runs a single ProtoForge trial over real localhost UDP sockets + `protoforge-netem`.
pub async fn run_single_trial(cfg: &ExperimentTrialConfig) -> ExperimentResult {
    let rx_sock = match UdpSocket::bind("127.0.0.1:0").await {
        Ok(s) => s,
        Err(e) => return failed_result(cfg, e.to_string()),
    };
    let rx_addr = match rx_sock.local_addr() {
        Ok(a) => a,
        Err(e) => return failed_result(cfg, e.to_string()),
    };
    let relay_sock = match UdpSocket::bind("127.0.0.1:0").await {
        Ok(s) => Arc::new(s),
        Err(e) => return failed_result(cfg, e.to_string()),
    };
    let relay_addr = match relay_sock.local_addr() {
        Ok(a) => a,
        Err(e) => return failed_result(cfg, e.to_string()),
    };
    let tx_sock = match UdpSocket::bind("127.0.0.1:0").await {
        Ok(s) => s,
        Err(e) => return failed_result(cfg, e.to_string()),
    };

    let imp = DirectionImpairment {
        loss_pct: cfg.loss_pct,
        latency_ms: cfg.latency_ms,
        jitter_ms: cfg.jitter_ms,
        corruption_pct: cfg.corruption_pct,
        duplication_pct: 0.0,
        reordering_pct: 0.0,
        bandwidth_kbps: cfg.bandwidth_kbps,
        queue_capacity: 256,
    };
    let netem_cfg = NetemConfig {
        preset: NetemPreset::Custom,
        forward: imp.clone(),
        reverse: DirectionImpairment {
            loss_pct: cfg.loss_pct * 0.5,
            latency_ms: cfg.latency_ms,
            jitter_ms: cfg.jitter_ms,
            corruption_pct: 0.0,
            duplication_pct: 0.0,
            reordering_pct: 0.0,
            bandwidth_kbps: cfg.bandwidth_kbps,
            queue_capacity: 256,
        },
        seed: cfg.seed,
    };
    let netem_handle = NetemHandle::new(netem_cfg);
    let relay_h = netem_handle.clone();
    let relay_task = tokio::spawn(async move {
        let _ = run_relay(relay_sock, rx_addr, relay_h, None).await;
    });

    let init_rto = ((cfg.latency_ms * 2.0) + 80.0).max(80.0) as u64;
    let t_cfg = TransportConfig {
        mode: cfg.mode,
        window_size: cfg.window_size,
        payload_size: cfg.payload_bytes,
        rx_buffer_capacity: (cfg.window_size * 2).max(32),
        rx_app_read_rate_pps: 0,
        flow_control_enabled: cfg.flow_control,
        congestion_control_enabled: cfg.congestion_control,
        initial_rto_ms: init_rto,
        min_rto_ms: 40,
        max_rto_ms: 3000,
        max_retransmits: 20,
        handshake_timeout_ms: 4000,
    };
    let rx_cfg = t_cfg.clone();

    let chunk_size = cfg.payload_bytes.max(64);
    let num_chunks = cfg.total_bytes.div_ceil(chunk_size);
    let mut expected_bytes = Vec::with_capacity(cfg.total_bytes);
    let mut segs = Vec::with_capacity(num_chunks);
    for i in 0..num_chunks {
        let remaining = cfg.total_bytes - i * chunk_size;
        let len = remaining.min(chunk_size);
        let data = vec![((i * 13 + 7) & 0xFF) as u8; len];
        expected_bytes.extend_from_slice(&data);
        segs.push(OutboundSegment {
            flags: PacketFlags::NONE,
            payload: data,
        });
    }

    let cancel_rx = CancelToken::new();
    let cancel_rx_task = cancel_rx.clone();
    let cancel_tx = CancelToken::new();
    let rx_task = tokio::spawn(async move {
        let mut out = Vec::new();
        let res = receive_segments(&rx_sock, &rx_cfg, None, &cancel_rx_task, |_, d| {
            out.extend_from_slice(d);
            Ok(())
        })
        .await;
        res.map(|()| out)
    });

    let send_res = match tokio::time::timeout(
        std::time::Duration::from_secs(25),
        send_segments(
            &tx_sock,
            relay_addr,
            &segs,
            "bench.bin",
            cfg.total_bytes as u64,
            "bench",
            &t_cfg,
            None,
            &cancel_tx,
        ),
    )
    .await
    {
        Ok(res) => res,
        Err(_) => {
            cancel_tx.cancel();
            Err(protoforge_core::CoreError::Timeout(25_000))
        }
    };

    netem_handle.shutdown();
    let _ = relay_task.await;

    match send_res {
        Ok(stats) => {
            let integrity_ok = match rx_task.await {
                Ok(Ok(received)) => received == expected_bytes,
                _ => false,
            };
            let retx_ratio_pct = if stats.packets_sent > 0 {
                (stats.retransmissions as f64 / stats.packets_sent as f64) * 100.0
            } else {
                0.0
            };
            ExperimentResult {
                suite: cfg.suite.clone(),
                protocol_label: cfg.protocol_label.clone(),
                mode: cfg.mode.short_label().to_string(),
                congestion_control: cfg.congestion_control,
                window_size: cfg.window_size,
                total_bytes: cfg.total_bytes,
                loss_pct: cfg.loss_pct,
                latency_ms: cfg.latency_ms,
                bandwidth_kbps: cfg.bandwidth_kbps,
                seed: cfg.seed,
                trial_index: cfg.trial_index,
                success: stats.success && integrity_ok,
                integrity_ok,
                duration_s: stats.duration_s,
                goodput_kbps: stats.goodput_kbps,
                packets_sent: stats.packets_sent,
                packets_acked: stats.packets_acked,
                retransmissions: stats.retransmissions,
                retx_ratio_pct,
                avg_rtt_ms: stats.avg_rtt_ms,
                error: None,
            }
        }
        Err(e) => {
            cancel_rx.cancel();
            rx_task.abort();
            failed_result(cfg, e.to_string())
        }
    }
}

fn failed_result(cfg: &ExperimentTrialConfig, err: String) -> ExperimentResult {
    ExperimentResult {
        suite: cfg.suite.clone(),
        protocol_label: cfg.protocol_label.clone(),
        mode: cfg.mode.short_label().to_string(),
        congestion_control: cfg.congestion_control,
        window_size: cfg.window_size,
        total_bytes: cfg.total_bytes,
        loss_pct: cfg.loss_pct,
        latency_ms: cfg.latency_ms,
        bandwidth_kbps: cfg.bandwidth_kbps,
        seed: cfg.seed,
        trial_index: cfg.trial_index,
        success: false,
        integrity_ok: false,
        duration_s: 0.0,
        goodput_kbps: 0.0,
        packets_sent: 0,
        packets_acked: 0,
        retransmissions: 0,
        retx_ratio_pct: 0.0,
        avg_rtt_ms: 0.0,
        error: Some(err),
    }
}

/// Runs the representative evaluation suite (loss sweep, latency sweep, window sweep, bandwidth sweep, baselines).
pub async fn run_representative_suite(
    quick: bool,
    out_dir: &Path,
) -> Result<Vec<ExperimentResult>, LabError> {
    fs::create_dir_all(out_dir)?;
    let mut results = Vec::new();
    let total_bytes = if quick { 32 * 1024 } else { 64 * 1024 };
    let trials = if quick { 1 } else { 2 };

    // 1. Packet loss sweep: 0%, 1%, 5%, 10%, 20% at 25ms one-way latency (RTT ~50ms)
    let loss_rates = [0.0, 1.0, 5.0, 10.0, 20.0];
    let protocols = [
        ("Stop-and-Wait", ReliabilityMode::StopAndWait, false, 1),
        ("Go-Back-N", ReliabilityMode::GoBackN, false, 12),
        (
            "Selective Repeat",
            ReliabilityMode::SelectiveRepeat,
            false,
            12,
        ),
        ("SR + Reno CC", ReliabilityMode::SelectiveRepeat, true, 12),
    ];

    for &loss in &loss_rates {
        for &(label, mode, cc, win) in &protocols {
            for t in 0..trials {
                let cfg = ExperimentTrialConfig {
                    suite: "loss_sweep".to_string(),
                    protocol_label: label.to_string(),
                    mode,
                    congestion_control: cc,
                    flow_control: true,
                    window_size: win,
                    payload_bytes: 1024,
                    total_bytes,
                    loss_pct: loss,
                    latency_ms: 25.0,
                    jitter_ms: 3.0,
                    corruption_pct: 0.0,
                    bandwidth_kbps: 0.0,
                    seed: 0xBEEF + u64::from(t),
                    trial_index: t,
                };
                let r = run_single_trial(&cfg).await;
                println!(
                    "  [loss={loss}%] {} trial {t}: ok={} goodput={:.1} kbps retx={}",
                    r.protocol_label, r.success, r.goodput_kbps, r.retransmissions
                );
                results.push(r);
            }
        }
    }

    // 2. Latency sweep: 0, 20, 50, 100, 200 ms one-way latency (0% loss)
    for &lat in &[0.0, 20.0, 50.0, 100.0, 200.0] {
        for &(label, mode, cc, win) in &[
            ("Stop-and-Wait", ReliabilityMode::StopAndWait, false, 1),
            ("Go-Back-N", ReliabilityMode::GoBackN, false, 12),
            (
                "Selective Repeat",
                ReliabilityMode::SelectiveRepeat,
                false,
                12,
            ),
        ] {
            let cfg = ExperimentTrialConfig {
                suite: "latency_sweep".to_string(),
                protocol_label: label.to_string(),
                mode,
                congestion_control: cc,
                flow_control: true,
                window_size: win,
                payload_bytes: 1024,
                total_bytes: 16 * 1024,
                loss_pct: 0.0,
                latency_ms: lat,
                jitter_ms: 0.0,
                corruption_pct: 0.0,
                bandwidth_kbps: 0.0,
                seed: 0xCAFE,
                trial_index: 0,
            };
            results.push(run_single_trial(&cfg).await);
        }
    }

    // 3. Window size sweep: 1, 4, 8, 16, 32 at 30ms latency, 2% loss
    for &win in &[1_usize, 4, 8, 16, 32] {
        for &(label, mode) in &[
            ("Go-Back-N", ReliabilityMode::GoBackN),
            ("Selective Repeat", ReliabilityMode::SelectiveRepeat),
        ] {
            let cfg = ExperimentTrialConfig {
                suite: "window_sweep".to_string(),
                protocol_label: label.to_string(),
                mode,
                congestion_control: false,
                flow_control: true,
                window_size: win,
                payload_bytes: 1024,
                total_bytes,
                loss_pct: 2.0,
                latency_ms: 30.0,
                jitter_ms: 2.0,
                corruption_pct: 0.0,
                bandwidth_kbps: 0.0,
                seed: 0xFACE,
                trial_index: 0,
            };
            results.push(run_single_trial(&cfg).await);
        }
    }

    // 4. Bandwidth-constrained congestion control comparison (500 kbps, 20ms latency)
    for &(label, cc) in &[("SR Fixed Win=16", false), ("SR + Reno CC", true)] {
        let cfg = ExperimentTrialConfig {
            suite: "bandwidth_cc".to_string(),
            protocol_label: label.to_string(),
            mode: ReliabilityMode::SelectiveRepeat,
            congestion_control: cc,
            flow_control: true,
            window_size: 16,
            payload_bytes: 1024,
            total_bytes,
            loss_pct: 2.0,
            latency_ms: 20.0,
            jitter_ms: 4.0,
            corruption_pct: 0.0,
            bandwidth_kbps: 500.0,
            seed: 0xD00D,
            trial_index: 0,
        };
        results.push(run_single_trial(&cfg).await);
    }

    // Export CSV & JSON
    export_results(out_dir, &results)?;

    // Also run TCP & Raw UDP clean-network baselines
    let baseline_payload = vec![0x5A; total_bytes];
    let tcp = run_tcp_baseline(&baseline_payload).await?;
    let udp_rx = UdpSocket::bind("127.0.0.1:0").await?;
    let udp_addr = udp_rx.local_addr()?;
    let raw_udp = run_raw_udp_baseline(udp_rx, udp_addr, &baseline_payload, 1024).await?;
    let baselines = vec![tcp, raw_udp];
    let baseline_json = serde_json::to_string_pretty(&baselines)?;
    fs::write(out_dir.join("baselines.json"), baseline_json)?;

    Ok(results)
}

/// Writes `results.csv` and `results.json` into `out_dir`.
pub fn export_results(out_dir: &Path, results: &[ExperimentResult]) -> Result<(), LabError> {
    fs::create_dir_all(out_dir)?;
    let csv_path = out_dir.join("results.csv");
    let mut wtr = csv::Writer::from_path(csv_path)?;
    for r in results {
        wtr.serialize(r)?;
    }
    wtr.flush()?;

    let json_path = out_dir.join("results.json");
    fs::write(json_path, serde_json::to_string_pretty(results)?)?;
    Ok(())
}
