//! Core ProtoForge transport engine: reliability algorithms, RTT/RTO,
//! flow & congestion control, UDP sockets, file transfer, and baselines.

pub mod baseline;
pub mod config;
pub mod congestion;
pub mod error;
pub mod rtt;
pub mod telemetry;
pub mod transfer;
pub mod transport;

pub use baseline::{run_raw_udp_baseline, run_tcp_baseline, BaselineResult};
pub use config::{ReliabilityMode, TransportConfig};
pub use congestion::CongestionController;
pub use error::CoreError;
pub use rtt::RttEstimator;
pub use telemetry::{
    ConnectionState, MetricSample, PacketDirection, PacketEvent, PacketStatus, TelemetryEvent,
    TransferStats,
};
pub use transfer::{compute_file_sha256, receive_file, sanitize_filename, send_file, FileMeta};
pub use transport::{
    receive_segments, send_segments, CancelToken, OutboundSegment, TelemetrySender,
};
