use protoforge_wire::DEFAULT_PAYLOAD_SIZE;
use serde::{Deserialize, Serialize};

/// Selectable reliability algorithm.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum ReliabilityMode {
    StopAndWait,
    GoBackN,
    SelectiveRepeat,
}

impl ReliabilityMode {
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::StopAndWait => "STOP & WAIT",
            Self::GoBackN => "GO-BACK-N",
            Self::SelectiveRepeat => "SELECTIVE REPEAT",
        }
    }

    #[must_use]
    pub const fn short_label(self) -> &'static str {
        match self {
            Self::StopAndWait => "SW",
            Self::GoBackN => "GBN",
            Self::SelectiveRepeat => "SR",
        }
    }
}

/// Transport configuration parameters.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TransportConfig {
    pub mode: ReliabilityMode,
    /// Configured sliding window size (packets). Ignored (clamped to 1) for Stop-and-Wait.
    pub window_size: usize,
    /// Maximum payload bytes per DATA packet (default 1024).
    pub payload_size: usize,
    /// Receiver buffer capacity in packets (used for `rwnd` advertisement and SR buffering).
    pub rx_buffer_capacity: usize,
    /// Optional simulated application read rate on receiver (packets/sec; 0 = unlimited).
    pub rx_app_read_rate_pps: u32,
    /// Respect receiver-advertised `rwnd`.
    pub flow_control_enabled: bool,
    /// Enable Reno-inspired AIMD congestion control (`cwnd`, `ssthresh`).
    pub congestion_control_enabled: bool,
    /// Initial RTO in milliseconds (RFC 6298 suggests 1000ms; 200ms default for local lab).
    pub initial_rto_ms: u64,
    /// Minimum RTO in milliseconds.
    pub min_rto_ms: u64,
    /// Maximum RTO in milliseconds.
    pub max_rto_ms: u64,
    /// Maximum consecutive retransmissions for a single packet before aborting.
    pub max_retransmits: u32,
    /// Handshake timeout in milliseconds.
    pub handshake_timeout_ms: u64,
}

impl Default for TransportConfig {
    fn default() -> Self {
        Self {
            mode: ReliabilityMode::GoBackN,
            window_size: 12,
            payload_size: DEFAULT_PAYLOAD_SIZE,
            rx_buffer_capacity: 32,
            rx_app_read_rate_pps: 0,
            flow_control_enabled: true,
            congestion_control_enabled: false,
            initial_rto_ms: 250,
            min_rto_ms: 50,
            max_rto_ms: 4000,
            max_retransmits: 20,
            handshake_timeout_ms: 5000,
        }
    }
}
