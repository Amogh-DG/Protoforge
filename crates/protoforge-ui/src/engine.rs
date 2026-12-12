use protoforge_core::{
    receive_file, receive_segments, send_file, send_segments, CancelToken, ConnectionState,
    MetricSample, OutboundSegment, PacketEvent, TelemetryEvent, TransferStats, TransportConfig,
};
use protoforge_lab::{run_single_trial, ExperimentResult, ExperimentTrialConfig};
use protoforge_netem::{run_relay, NetemConfig, NetemHandle};
use protoforge_wire::PacketFlags;
use std::collections::VecDeque;
use std::path::PathBuf;
use std::sync::atomic::Ordering;
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::net::UdpSocket;
use tokio::sync::mpsc;

pub const MAX_PACKET_HISTORY: usize = 5_000;
pub const MAX_METRIC_HISTORY: usize = 1_200;

/// Outcome of one file run, kept so plain UDP and PFv1 can be shown side by side.
#[derive(Clone, Default)]
pub struct RunResult {
    pub name: String,
    /// one entry per 1 KiB chunk: 0 missing, 1 intact, 2 damaged
    pub map: Vec<u8>,
    pub resends: u64,
    pub secs: f64,
    pub net: String,
    pub done: bool,
}

impl RunResult {
    pub fn intact(&self) -> usize {
        self.map.iter().filter(|&&c| c == 1).count()
    }
}

pub fn file_name(p: &std::path::Path) -> String {
    p.file_name().map_or_else(String::new, |n| n.to_string_lossy().into_owned())
}

fn net_label(n: &NetemConfig) -> String {
    format!("{:.1}% loss · {:.0} ms", n.forward.loss_pct, n.forward.latency_ms)
}

/// Sends the file once through netem as bare datagrams: no acks, no resends. The only extra is a
/// 4-byte chunk number so the screen can show which chunks arrived (it even forgives reordering).
async fn run_plain_udp(
    path: PathBuf,
    handle: NetemHandle,
    cancel: CancelToken,
    mut r: RunResult,
    ui_tx: mpsc::Sender<UiBackgroundMsg>,
) -> Result<(), String> {
    let e = |e: std::io::Error| e.to_string();
    let bytes = std::fs::read(&path).map_err(e)?;
    let chunks: Arc<Vec<Vec<u8>>> = Arc::new(bytes.chunks(1024).map(<[u8]>::to_vec).collect());
    r.map = vec![0; chunks.len()];
    let bw = handle.config.read().await.forward.bandwidth_kbps;

    let rx = UdpSocket::bind("127.0.0.1:0").await.map_err(e)?;
    let relay = Arc::new(UdpSocket::bind("127.0.0.1:0").await.map_err(e)?);
    let tx = UdpSocket::bind("127.0.0.1:0").await.map_err(e)?;
    let (rx_addr, relay_addr) = (rx.local_addr().map_err(e)?, relay.local_addr().map_err(e)?);
    let relay_task = tokio::spawn(run_relay(relay, rx_addr, handle.clone(), None));

    let start = std::time::Instant::now();
    let got = Arc::new(Mutex::new((r.map.clone(), 0.0_f64)));
    let (got_rx, want) = (got.clone(), chunks.clone());
    let rx_task = tokio::spawn(async move {
        let mut buf = [0u8; 2048];
        while let Ok(n) = rx.recv(&mut buf).await {
            if n < 4 {
                continue;
            }
            let i = u32::from_be_bytes([buf[0], buf[1], buf[2], buf[3]]) as usize;
            let mut g = got_rx.lock().unwrap();
            if i < g.0.len() && g.0[i] != 1 {
                g.0[i] = if buf[4..n] == want[i][..] { 1 } else { 2 };
                g.1 = start.elapsed().as_secs_f64();
            }
        }
    });

    let snapshot = |r: &mut RunResult| {
        let g = got.lock().unwrap();
        r.map.clone_from(&g.0);
        r.secs = g.1;
    };
    // pace at the link rate so losses come from the channel, not from flooding the relay queue
    let gap = Duration::from_secs_f64(if bw > 0.0 { 1028.0 * 8.0 / bw / 1000.0 } else { 0.001 });
    let mut next = tokio::time::Instant::now();
    for (i, c) in chunks.iter().enumerate() {
        if cancel.is_cancelled() {
            break;
        }
        tokio::time::sleep_until(next).await;
        next += gap;
        let mut pkt = (i as u32).to_be_bytes().to_vec();
        pkt.extend_from_slice(c);
        tx.send_to(&pkt, relay_addr).await.map_err(e)?;
        snapshot(&mut r);
        let _ = ui_tx.try_send(UiBackgroundMsg::Udp(r.clone(), i + 1));
    }
    // let the relay drain what is still in flight
    tokio::time::sleep(Duration::from_millis(100)).await;
    while !cancel.is_cancelled() && handle.counters.queue_depth.load(Ordering::Relaxed) > 0 {
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    tokio::time::sleep(Duration::from_millis(100)).await;
    rx_task.abort();
    handle.shutdown();
    let _ = relay_task.await;
    if cancel.is_cancelled() {
        return Err("cancelled".into());
    }
    snapshot(&mut r);
    r.done = true;
    let n = chunks.len();
    let _ = ui_tx.send(UiBackgroundMsg::Udp(r, n)).await;
    Ok(())
}

/// Messages sent from background Tokio tasks to the egui UI loop.
pub enum UiBackgroundMsg {
    Telemetry(TelemetryEvent),
    SessionFinished(Result<TransferStats, String>),
    BenchmarkTrial(ExperimentResult),
    BenchmarkFinished,
    /// plain-UDP progress: result so far and chunks sent
    Udp(RunResult, usize),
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
    /// last file run of each kind
    pub udp: Option<RunResult>,
    pub pfv1: Option<RunResult>,
    /// the current/last session is plain UDP
    pub udp_run: bool,
    /// set while a PFv1 file session is running
    file_run: Option<RunResult>,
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
            udp: None,
            pfv1: None,
            udp_run: false,
            file_run: None,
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
        self.udp_run = false;
        self.file_run = None;
    }

    /// Sends `path` as plain UDP, for comparison with PFv1.
    pub fn start_udp(&mut self, netem_cfg: NetemConfig, path: PathBuf) {
        self.reset();
        let (ui_tx, ui_rx) = mpsc::channel::<UiBackgroundMsg>(2048);
        let cancel = CancelToken::new();
        let r = RunResult { name: file_name(&path), net: net_label(&netem_cfg), ..Default::default() };
        let handle = NetemHandle::new(netem_cfg);
        self.msg_rx = Some(ui_rx);
        self.cancel_token = Some(cancel.clone());
        self.netem_handle = Some(handle.clone());
        self.running = true;
        self.udp_run = true;
        self.udp = None;
        self.state = ConnectionState::Established;
        self.rt.spawn(async move {
            let res = run_plain_udp(path, handle, cancel, r, ui_tx.clone()).await;
            let res = res.map(|()| TransferStats::default());
            let _ = ui_tx.send(UiBackgroundMsg::SessionFinished(res)).await;
        });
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
        self.file_run = file_path.as_ref().map(|p| RunResult { name: file_name(p), net: net_label(&netem_cfg), ..Default::default() });
        if self.file_run.is_some() {
            self.pfv1 = None;
        }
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
                    // a failed receive must not be reported as verified by the sender's stats
                    let rx_st = rx_res.map_err(|e| e.to_string())?;
                    st.sha256_actual = rx_st.sha256_actual;
                    st.integrity_verified = rx_st.integrity_verified;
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
                        let cancelled = self.cancel_token.as_ref().is_some_and(CancelToken::is_cancelled);
                        let file_run = self.file_run.take().filter(|_| !cancelled);
                        let ok = res.is_ok();
                        match res {
                            Ok(_) if self.udp_run => self.state = ConnectionState::Closed,
                            Ok(st) => {
                                self.stats = st;
                                self.state = ConnectionState::Closed;
                            }
                            Err(err) => {
                                self.last_error = Some(err);
                                self.state = ConnectionState::Failed;
                            }
                        }
                        if let Some(mut r) = file_run {
                            // segment 0 carries the file name and size, not file data
                            let total = self.stats.segments_total.saturating_sub(1) as usize;
                            let got = if ok { total } else { (self.stats.segments_acked.saturating_sub(1) as usize).min(total) };
                            r.map = (0..total).map(|i| u8::from(i < got)).collect();
                            r.resends = self.stats.retransmissions;
                            r.secs = self.stats.duration_s;
                            r.done = true;
                            self.pfv1 = Some(r);
                        }
                    }
                    UiBackgroundMsg::BenchmarkTrial(r) => {
                        self.benchmark_results.push(r);
                    }
                    UiBackgroundMsg::BenchmarkFinished => {
                        bench_done = true;
                    }
                    UiBackgroundMsg::Udp(r, sent) => {
                        self.stats.segments_total = r.map.len() as u32;
                        self.stats.packets_sent = sent as u64;
                        self.stats.duration_s = r.secs;
                        self.udp = Some(r);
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

#[cfg(test)]
mod tests {
    use super::*;
    use protoforge_netem::NetemPreset;

    fn run_udp(e: &mut LabEngine, preset: NetemPreset, path: &std::path::Path) -> RunResult {
        e.start_udp(NetemConfig::from_preset(preset, 0xBEEF), path.to_path_buf());
        let t0 = std::time::Instant::now();
        while e.running && t0.elapsed() < Duration::from_secs(60) {
            e.poll();
            std::thread::sleep(Duration::from_millis(5));
        }
        assert!(!e.running, "{:?}", e.last_error);
        e.udp.clone().expect("result")
    }

    #[test]
    fn plain_udp_keeps_a_clean_file_and_loses_chunks_on_a_bad_link() {
        let path = std::env::temp_dir().join("protoforge_udp_test.bin");
        std::fs::write(&path, vec![7u8; 100 * 1024]).unwrap();
        let mut e = LabEngine::default();
        let clean = run_udp(&mut e, NetemPreset::Ideal, &path);
        assert_eq!((clean.map.len(), clean.intact()), (100, 100));
        let bad = run_udp(&mut e, NetemPreset::SevereLoss, &path);
        assert!(bad.done && bad.intact() < 100, "intact {}", bad.intact());
        let _ = std::fs::remove_file(path);
    }
}
