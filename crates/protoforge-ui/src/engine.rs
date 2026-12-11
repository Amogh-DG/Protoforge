use protoforge_core::{
    receive_file, receive_segments, send_file, send_segments, CancelToken, ConnectionState,
    MetricSample, OutboundSegment, PacketEvent, TelemetryEvent, TransferStats, TransportConfig,
};
use protoforge_lab::{run_single_trial, ExperimentResult, ExperimentTrialConfig};
use protoforge_netem::{run_relay, NetemConfig, NetemHandle};
use protoforge_wire::PacketFlags;
use std::collections::VecDeque;
use std::path::PathBuf;
use std::sync::Arc;
use tokio::net::UdpSocket;
use tokio::sync::mpsc;

pub const MAX_PACKET_HISTORY: usize = 5_000;
pub const MAX_METRIC_HISTORY: usize = 1_200;

/// Messages sent from background Tokio tasks to the egui UI loop.
pub enum UiBackgroundMsg {
    Telemetry(TelemetryEvent),
    SessionFinished(Result<TransferStats, String>),
    BenchmarkTrial(ExperimentResult),
    BenchmarkFinished,
}

/// Manages the background Tokio runtime and bounded telemetry buffers.
pub struct LabEngine {
    rt: tokio::runtime::Runtime,
    pub msg_rx: Option<mpsc::Receiver<UiBackgroundMsg>>,
    pub cancel_token: Option<CancelToken>,
    pub netem_handle: Option<NetemHandle>,
    pub running: bool,
    pub bench_running: bool,
    pub state: ConnectionState,
    pub packets: VecDeque<PacketEvent>,
    pub metrics: VecDeque<MetricSample>,
    pub stats: TransferStats,
    pub last_error: Option<String>,
    pub benchmark_results: Vec<ExperimentResult>,
}

impl Default for LabEngine {
    fn default() -> Self {
        let rt = tokio::runtime::Builder::new_multi_thread()
            .enable_all()
            .worker_threads(2)
            .build()
            .expect("failed to build Tokio runtime");
        Self {
            rt,
            msg_rx: None,
            cancel_token: None,
            netem_handle: None,
            running: false,
            bench_running: false,
            state: ConnectionState::Idle,
            packets: VecDeque::with_capacity(512),
            metrics: VecDeque::with_capacity(256),
            stats: TransferStats::default(),
            last_error: None,
            benchmark_results: Vec::new(),
        }
    }
}

impl LabEngine {
    pub fn reset(&mut self) {
        self.abort();
        self.packets.clear();
        self.metrics.clear();
        self.stats = TransferStats::default();
        self.state = ConnectionState::Idle;
        self.last_error = None;
    }

    pub fn abort(&mut self) {
        if let Some(c) = &self.cancel_token {
            c.cancel();
        }
        if let Some(h) = &self.netem_handle {
            h.shutdown();
        }
        self.running = false;
    }

    /// Starts a real UDP transfer (synthetic segments or real file) through `protoforge-netem`.
    pub fn start_session(
        &mut self,
        t_cfg: TransportConfig,
        netem_cfg: NetemConfig,
        file_path: Option<PathBuf>,
        synthetic_segments: usize,
    ) {
        self.reset();
        let (ui_tx, ui_rx) = mpsc::channel::<UiBackgroundMsg>(2048);
        let (tel_tx, mut tel_rx) = mpsc::channel::<TelemetryEvent>(2048);
        let cancel = CancelToken::new();
        let netem_handle = NetemHandle::new(netem_cfg);

        self.msg_rx = Some(ui_rx);
        self.cancel_token = Some(cancel.clone());
        self.netem_handle = Some(netem_handle.clone());
        self.running = true;

        // Forward telemetry events to UI channel
        let ui_tx_fwd = ui_tx.clone();
        self.rt.spawn(async move {
            while let Some(ev) = tel_rx.recv().await {
                if ui_tx_fwd
                    .send(UiBackgroundMsg::Telemetry(ev))
                    .await
                    .is_err()
                {
                    break;
                }
            }
        });

        self.rt.spawn(async move {
            let res: Result<TransferStats, String> = async {
                let rx_sock = UdpSocket::bind("127.0.0.1:0")
                    .await
                    .map_err(|e| e.to_string())?;
                let rx_addr = rx_sock.local_addr().map_err(|e| e.to_string())?;

                let relay_sock = Arc::new(
                    UdpSocket::bind("127.0.0.1:0")
                        .await
                        .map_err(|e| e.to_string())?,
                );
                let relay_addr = relay_sock.local_addr().map_err(|e| e.to_string())?;

                let tx_sock = UdpSocket::bind("127.0.0.1:0")
                    .await
                    .map_err(|e| e.to_string())?;

                let relay_h = netem_handle.clone();
                let relay_task = tokio::spawn(async move {
                    let _ = run_relay(relay_sock, rx_addr, relay_h, None).await;
                });

                let rx_cfg = t_cfg.clone();
                let cancel_rx = cancel.clone();

                let stats = if let Some(path) = file_path {
                    let out_dir = std::env::temp_dir().join("protoforge_gui_received");
                    let rx_task = tokio::spawn(async move {
                        receive_file(&rx_sock, &out_dir, &rx_cfg, None, &cancel_rx).await
                    });
                    let tx_res =
                        send_file(&tx_sock, relay_addr, &path, &t_cfg, Some(&tel_tx), &cancel)
                            .await
                            .map_err(|e| e.to_string());
                    let rx_res = rx_task.await.map_err(|e| e.to_string())?;
                    let mut st = tx_res?;
                    if let Ok(rx_st) = rx_res {
                        st.sha256_actual = rx_st.sha256_actual;
                        st.integrity_verified = rx_st.integrity_verified;
                    }
                    st
                } else {
                    let segs: Vec<OutboundSegment> = (0..synthetic_segments)
                        .map(|i| OutboundSegment {
                            flags: PacketFlags::NONE,
                            payload: vec![(i & 0xFF) as u8; t_cfg.payload_size.min(1024)],
                        })
                        .collect();
                    let total_bytes = segs.iter().map(|s| s.payload.len() as u64).sum();
                    let rx_task = tokio::spawn(async move {
                        receive_segments(&rx_sock, &rx_cfg, None, &cancel_rx, |_, _| Ok(())).await
                    });
                    let tx_res = send_segments(
                        &tx_sock,
                        relay_addr,
                        &segs,
                        "lab-stream.bin",
                        total_bytes,
                        "synthetic",
                        &t_cfg,
                        Some(&tel_tx),
                        &cancel,
                    )
                    .await
                    .map_err(|e| e.to_string());
                    let _ = rx_task.await;
                    tx_res?
                };

                netem_handle.shutdown();
                let _ = relay_task.await;
                Ok(stats)
            }
            .await;

            let _ = ui_tx.send(UiBackgroundMsg::SessionFinished(res)).await;
        });
    }

    /// Runs the multi-protocol loss-sweep benchmark matrix in the background.
    pub fn start_benchmarks(&mut self, window_size: usize, latency_ms: f64, seed: u64) {
        if self.running || self.bench_running {
            return;
        }
        self.benchmark_results.clear();
        self.bench_running = true;
        let (ui_tx, ui_rx) = mpsc::channel::<UiBackgroundMsg>(256);
        self.msg_rx = Some(ui_rx);

        self.rt.spawn(async move {
            let loss_rates = [0.0, 1.0, 2.0, 5.0, 10.0, 15.0, 20.0];
            let protocols = [
                (
                    "STOP-AND-WAIT",
                    protoforge_core::ReliabilityMode::StopAndWait,
                    false,
                    1,
                ),
                (
                    "GO-BACK-N",
                    protoforge_core::ReliabilityMode::GoBackN,
                    false,
                    window_size,
                ),
                (
                    "SELECTIVE REPEAT",
                    protoforge_core::ReliabilityMode::SelectiveRepeat,
                    false,
                    window_size,
                ),
                (
                    "SR + RENO CC",
                    protoforge_core::ReliabilityMode::SelectiveRepeat,
                    true,
                    window_size,
                ),
            ];

            for &loss in &loss_rates {
                for &(label, mode, cc, win) in &protocols {
                    let cfg = ExperimentTrialConfig {
                        suite: "gui_matrix".to_string(),
                        protocol_label: label.to_string(),
                        mode,
                        congestion_control: cc,
                        flow_control: true,
                        window_size: win,
                        payload_bytes: 1024,
                        total_bytes: 24 * 1024,
                        loss_pct: loss,
                        latency_ms,
                        jitter_ms: 2.0,
                        corruption_pct: 0.0,
                        bandwidth_kbps: 0.0,
                        seed,
                        trial_index: 0,
                    };
                    let res = run_single_trial(&cfg).await;
                    if ui_tx
                        .send(UiBackgroundMsg::BenchmarkTrial(res))
                        .await
                        .is_err()
                    {
                        return;
                    }
                }
            }
            let _ = ui_tx.send(UiBackgroundMsg::BenchmarkFinished).await;
        });
    }

    /// Drains pending background messages without blocking the UI thread.
    pub fn poll(&mut self) {
        let mut finished = false;
        let mut bench_done = false;
        if let Some(rx) = &mut self.msg_rx {
            while let Ok(msg) = rx.try_recv() {
                match msg {
                    UiBackgroundMsg::Telemetry(ev) => match ev {
                        TelemetryEvent::State(s) => self.state = s,
                        TelemetryEvent::Packet(p) => {
                            if self.packets.len() >= MAX_PACKET_HISTORY {
                                self.packets.pop_front();
                            }
                            self.packets.push_back(p);
                        }
                        TelemetryEvent::Metrics(m) => {
                            if self.metrics.len() >= MAX_METRIC_HISTORY {
                                self.metrics.pop_front();
                            }
                            self.metrics.push_back(m);
                        }
                        TelemetryEvent::Progress(st) => {
                            self.stats = st;
                        }
                    },
                    UiBackgroundMsg::SessionFinished(res) => {
                        finished = true;
                        match res {
                            Ok(st) => {
                                self.stats = st;
                                self.state = ConnectionState::Closed;
                            }
                            Err(err) => {
                                self.last_error = Some(err);
                                self.state = ConnectionState::Failed;
                            }
                        }
                    }
                    UiBackgroundMsg::BenchmarkTrial(r) => {
                        self.benchmark_results.push(r);
                    }
                    UiBackgroundMsg::BenchmarkFinished => {
                        bench_done = true;
                    }
                }
            }
        }
        if finished {
            self.running = false;
        }
        if bench_done {
            self.bench_running = false;
        }
    }
}
