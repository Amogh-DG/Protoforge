//! Core ProtoForge transport engine: reliability algorithms, RTT/RTO,
//! flow & congestion control, UDP sockets, file transfer, and baselines.

pub mod config;
pub mod congestion;
pub mod error;
pub mod rtt;
pub mod telemetry;
pub mod transport;

pub use config::{ReliabilityMode, TransportConfig};
pub use congestion::CongestionController;
pub use error::CoreError;
pub use rtt::RttEstimator;
pub use telemetry::{
    ConnectionState, MetricSample, PacketDirection, PacketEvent, PacketStatus, TelemetryEvent,
    TransferStats,
};
pub use transport::{receive_segments, send_segments, CancelToken, OutboundSegment, TelemetrySender};
