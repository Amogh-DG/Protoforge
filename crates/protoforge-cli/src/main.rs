use clap::{Parser, Subcommand, ValueEnum};
use protoforge_core::{
    receive_file, run_raw_udp_baseline, run_tcp_baseline, send_file, CancelToken, ReliabilityMode,
    TransportConfig,
};
use protoforge_lab::run_representative_suite;
use protoforge_netem::{run_relay, NetemConfig, NetemHandle, NetemPreset};
use std::net::SocketAddr;
use std::path::PathBuf;
use std::sync::Arc;
use tokio::net::UdpSocket;

#[derive(Parser)]
#[command(
    name = "protoforge",
    version,
    about = "ProtoForge — Reliable Transport Protocol & Network Experimentation Platform"
)]
struct Cli {
    #[command(subcommand)]
    command: Commands,
}

#[derive(Clone, Copy, ValueEnum)]
enum ModeArg {
    Sw,
    Gbn,
    Sr,
}

impl From<ModeArg> for ReliabilityMode {
    fn from(m: ModeArg) -> Self {
        match m {
            ModeArg::Sw => ReliabilityMode::StopAndWait,
            ModeArg::Gbn => ReliabilityMode::GoBackN,
            ModeArg::Sr => ReliabilityMode::SelectiveRepeat,
        }
    }
}

#[derive(Clone, Copy, ValueEnum)]
enum PresetArg {
    Ideal,
    Lan,
    Wifi,
    Lte4g,
    Satellite,
    Congested,
    SevereLoss,
    Chaos,
}

impl From<PresetArg> for NetemPreset {
    fn from(p: PresetArg) -> Self {
        match p {
            PresetArg::Ideal => NetemPreset::Ideal,
            PresetArg::Lan => NetemPreset::Lan,
            PresetArg::Wifi => NetemPreset::WiFi,
            PresetArg::Lte4g => NetemPreset::Lte4G,
            PresetArg::Satellite => NetemPreset::Satellite,
            PresetArg::Congested => NetemPreset::Congested,
            PresetArg::SevereLoss => NetemPreset::SevereLoss,
            PresetArg::Chaos => NetemPreset::Chaos,
        }
    }
}

#[derive(Subcommand)]
enum Commands {
    /// Start a ProtoForge file receiver on a UDP port
    Receive {
        #[arg(long, default_value = "0.0.0.0:9001")]
        bind: SocketAddr,
        #[arg(long, default_value = "./received")]
        out: PathBuf,
        #[arg(long, value_enum, default_value = "gbn")]
        mode: ModeArg,
        #[arg(long, default_value_t = 32)]
        rx_buf: usize,
        #[arg(long, default_value_t = 0)]
        rx_rate: u32,
    },
    /// Send a file over ProtoForge UDP transport
    Send {
        #[arg(long, default_value = "127.0.0.1:9000")]
        to: SocketAddr,
        #[arg(long)]
        file: PathBuf,
        #[arg(long, value_enum, default_value = "gbn")]
        mode: ModeArg,
        #[arg(long, default_value_t = 12)]
        window: usize,
        #[arg(long)]
        cc: bool,
        #[arg(long)]
        no_fc: bool,
    },
    /// Start the bidirectional UDP network impairment relay
    Relay {
        #[arg(long, default_value = "127.0.0.1:9000")]
        listen: SocketAddr,
        #[arg(long, default_value = "127.0.0.1:9001")]
        target: SocketAddr,
        #[arg(long, value_enum, default_value = "wifi")]
        preset: PresetArg,
        #[arg(long)]
        loss: Option<f64>,
        #[arg(long)]
        latency: Option<f64>,
        #[arg(long)]
        jitter: Option<f64>,
        #[arg(long)]
        corrupt: Option<f64>,
        #[arg(long)]
        bw: Option<f64>,
        #[arg(long, default_value_t = 0xBEEF)]
        seed: u64,
    },
    /// Run automated protocol evaluation experiments and export CSV/JSON
    Experiment {
        #[arg(long, default_value = "experiments/results")]
        out: PathBuf,
        #[arg(long)]
        quick: bool,
    },
    /// Run standard TCP and Raw UDP clean-network baselines
    Baseline {
        #[arg(long, default_value_t = 128)]
        size_kb: usize,
    },
    /// Launch the ProtoForge native graphical network laboratory
    Gui,
}

#[tokio::main]
async fn main() {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new("info")),
        )
        .init();

    let cli = Cli::parse();
    if let Err(e) = run(cli).await {
        eprintln!("Error: {e}");
        std::process::exit(1);
    }
}

async fn run(cli: Cli) -> Result<(), Box<dyn std::error::Error>> {
    match cli.command {
        Commands::Receive {
            bind,
            out,
            mode,
            rx_buf,
            rx_rate,
        } => {
            let sock = UdpSocket::bind(bind).await?;
            println!(
                "ProtoForge receiver listening on {bind} ({})",
                ReliabilityMode::from(mode).label()
            );
            let cfg = TransportConfig {
                mode: mode.into(),
                rx_buffer_capacity: rx_buf,
                rx_app_read_rate_pps: rx_rate,
                ..Default::default()
            };
            let stats = receive_file(&sock, &out, &cfg, None, &CancelToken::new()).await?;
            println!(
                "Received '{}' ({} bytes) in {:.3}s | Goodput: {:.1} kbps | SHA-256 verified: {}",
                stats.filename,
                stats.bytes_transferred,
                stats.duration_s,
                stats.goodput_kbps,
                stats.integrity_verified
            );
        }
        Commands::Send {
            to,
            file,
            mode,
            window,
            cc,
            no_fc,
        } => {
            let sock = UdpSocket::bind("0.0.0.0:0").await?;
            let cfg = TransportConfig {
                mode: mode.into(),
                window_size: window,
                congestion_control_enabled: cc,
                flow_control_enabled: !no_fc,
                ..Default::default()
            };
            println!(
                "Sending '{}' to {to} via {} (win={window}, cc={cc})...",
                file.display(),
                cfg.mode.label()
            );
            let stats = send_file(&sock, to, &file, &cfg, None, &CancelToken::new()).await?;
            println!(
                "Sent {} bytes in {:.3}s | Goodput: {:.1} kbps | Retransmits: {} | Avg RTT: {:.1} ms",
                stats.bytes_transferred, stats.duration_s, stats.goodput_kbps, stats.retransmissions, stats.avg_rtt_ms
            );
        }
        Commands::Relay {
            listen,
            target,
            preset,
            loss,
            latency,
            jitter,
            corrupt,
            bw,
            seed,
        } => {
            let mut cfg = NetemConfig::from_preset(preset.into(), seed);
            if let Some(v) = loss {
                cfg.forward.loss_pct = v;
                cfg.reverse.loss_pct = v * 0.5;
            }
            if let Some(v) = latency {
                cfg.forward.latency_ms = v;
                cfg.reverse.latency_ms = v;
            }
            if let Some(v) = jitter {
                cfg.forward.jitter_ms = v;
                cfg.reverse.jitter_ms = v;
            }
            if let Some(v) = corrupt {
                cfg.forward.corruption_pct = v;
            }
            if let Some(v) = bw {
                cfg.forward.bandwidth_kbps = v;
                cfg.reverse.bandwidth_kbps = v;
            }
            let sock = Arc::new(UdpSocket::bind(listen).await?);
            println!(
                "ProtoForge netem relay listening on {listen} -> {target} [preset={}, loss={}%, lat={}ms, seed=0x{seed:X}]",
                cfg.preset.label(), cfg.forward.loss_pct, cfg.forward.latency_ms
            );
            let handle = NetemHandle::new(cfg);
            run_relay(sock, target, handle, None).await?;
        }
        Commands::Experiment { out, quick } => {
            println!("Running ProtoForge experiment suite (quick={quick})...");
            let results = run_representative_suite(quick, &out).await?;
            println!(
                "Completed {} trials. Results saved to {}/results.csv and results.json",
                results.len(),
                out.display()
            );
        }
        Commands::Baseline { size_kb } => {
            let payload = vec![0xA5; size_kb * 1024];
            let tcp = run_tcp_baseline(&payload).await?;
            let rx = UdpSocket::bind("127.0.0.1:0").await?;
            let addr = rx.local_addr()?;
            let udp = run_raw_udp_baseline(rx, addr, &payload, 1024).await?;
            println!(
                "{}: {:.1} kbps, {:.3}s, integrity={}",
                tcp.protocol, tcp.goodput_kbps, tcp.duration_s, tcp.integrity_verified
            );
            println!(
                "{}: {:.1} kbps, {:.3}s, delivery={:.1}%, integrity={}",
                udp.protocol,
                udp.goodput_kbps,
                udp.duration_s,
                udp.delivery_ratio_pct,
                udp.integrity_verified
            );
        }
        Commands::Gui => {
            // The GUI owns its own Tokio runtime; block_in_place lets it be dropped on exit without panicking.
            tokio::task::block_in_place(protoforge_ui::run_gui).map_err(|e| format!("GUI error: {e}"))?;
        }
    }
    Ok(())
}
