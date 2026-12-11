use protoforge_wire::Packet;
use serde::{Deserialize, Serialize};

/// Connection state machine phases.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ConnectionState {
    Idle,
    Connecting,
    Established,
    Closing,
    Closed,
    Failed,
}

impl ConnectionState {
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Idle => "IDLE",
            Self::Connecting => "CONNECTING",
            Self::Established => "ESTABLISHED",
            Self::Closing => "CLOSING",
            Self::Closed => "CLOSED",
            Self::Failed => "FAILED",
        }
    }
}

/// Direction of a traced packet relative to the sender-receiver link.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum PacketDirection {
    SenderToReceiver,
    ReceiverToSender,
}

/// Visual/telemetry status of a packet event.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum PacketStatus {
    Delivered,
    Acked,
    Retransmitted,
    Dropped,
    Corrupted,
    OutOfOrder,
    Duplicate,
}

impl PacketStatus {
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Delivered => "DELIVERED",
            Self::Acked => "ACKED",
            Self::Retransmitted => "RETX",
            Self::Dropped => "LOST",
            Self::Corrupted => "CRC FAIL",
            Self::OutOfOrder => "OUT-OF-ORDER",
            Self::Duplicate => "DUP",
        }
    }
}

/// A single captured packet event for the Lab time-space diagram & Packet Inspector.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PacketEvent {
    pub id: u64,
    pub direction: PacketDirection,
    pub send_time_ms: f64,
    pub arrive_time_ms: f64,
    pub status: PacketStatus,
    pub rtx_attempt: u32,
    pub packet: Packet,
    pub raw_bytes: Vec<u8>,
    pub info: String,
}

/// Periodic time-series sample for the Metrics dashboard.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MetricSample {
    pub time_s: f64,
    pub goodput_kbps: f64,
    pub srtt_ms: f64,
    pub last_rtt_ms: f64,
    pub rto_ms: f64,
    pub cwnd: f64,
    pub ssthresh: f64,
    pub rwnd: u16,
    pub in_flight: usize,
    pub effective_window: usize,
    pub retx_rate_pct: f64,
    pub drops_total: u64,
    pub crc_failures: u64,
    pub queue_delay_ms: f64,
}

/// Summary statistics for a completed or in-progress transfer.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct TransferStats {
    pub filename: String,
    pub bytes_total: u64,
    pub bytes_transferred: u64,
    pub segments_total: u32,
    pub segments_acked: u32,
    pub packets_sent: u64,
    pub packets_acked: u64,
    pub retransmissions: u64,
    pub crc_failures: u64,
    pub drops: u64,
    pub duplicates: u64,
    pub out_of_order: u64,
    pub duration_s: f64,
    pub goodput_kbps: f64,
    pub avg_rtt_ms: f64,
    pub sha256_expected: String,
    pub sha256_actual: String,
    pub integrity_verified: bool,
    pub success: bool,
    pub error_message: Option<String>,
}

/// Real-time events emitted by the transport engine to CLI/UI consumers.
#[derive(Debug, Clone)]
pub enum TelemetryEvent {
    State(ConnectionState),
    Packet(PacketEvent),
    Metrics(MetricSample),
    Progress(TransferStats),
}
