use protoforge_wire::WireError;
use thiserror::Error;

/// Errors returned by the ProtoForge transport and file transfer engine.
#[derive(Debug, Error)]
pub enum CoreError {
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),

    #[error("wire protocol error: {0}")]
    Wire(#[from] WireError),

    #[error("JSON serialization error: {0}")]
    Json(#[from] serde_json::Error),

    #[error("connection timed out after {0} ms")]
    Timeout(u64),

    #[error("peer reset the connection (RST)")]
    ConnectionReset,

    #[error("transfer cancelled by user")]
    Cancelled,

    #[error("maximum retransmission limit ({0}) exceeded")]
    MaxRetransmitsExceeded(u32),

    #[error("invalid filename or path traversal attempt: {0}")]
    UnsafeFilename(String),

    #[error("SHA-256 integrity verification failed: expected {expected}, got {actual}")]
    IntegrityMismatch { expected: String, actual: String },

    #[error("protocol state error: {0}")]
    InvalidState(String),
}
