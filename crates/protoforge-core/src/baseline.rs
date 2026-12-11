use crate::error::CoreError;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::net::SocketAddr;
use std::time::{Duration, Instant};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream, UdpSocket};

/// Benchmark result for standard TCP and Raw UDP baselines.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BaselineResult {
    pub protocol: String,
    pub bytes_total: u64,
    pub bytes_received: u64,
    pub duration_s: f64,
    pub goodput_kbps: f64,
    pub delivery_ratio_pct: f64,
    pub integrity_verified: bool,
}

/// Runs a real localhost TCP stream transfer benchmark (clean-network baseline).
pub async fn run_tcp_baseline(payload: &[u8]) -> Result<BaselineResult, CoreError> {
    let expected_hash = hex::encode(Sha256::digest(payload));
    let total_len = payload.len() as u64;

    let listener = TcpListener::bind("127.0.0.1:0").await?;
    let addr = listener.local_addr()?;

    let rx_task = tokio::spawn(async move {
        let (mut stream, _) = listener.accept().await?;
        let mut hasher = Sha256::new();
        let mut buf = vec![0u8; 16 * 1024];
        let mut received = 0u64;
        loop {
            let n = stream.read(&mut buf).await?;
            if n == 0 {
                break;
            }
            hasher.update(&buf[..n]);
            received += n as u64;
        }
        Ok::<(u64, String), CoreError>((received, hex::encode(hasher.finalize())))
    });

    let start = Instant::now();
    let mut stream = TcpStream::connect(addr).await?;
    stream.write_all(payload).await?;
    stream.shutdown().await?;
    let (received, actual_hash) = rx_task
        .await
        .map_err(|e| CoreError::InvalidState(e.to_string()))??;
    let duration_s = start.elapsed().as_secs_f64().max(0.0001);

    Ok(BaselineResult {
        protocol: "Standard TCP".to_string(),
        bytes_total: total_len,
        bytes_received: received,
        duration_s,
        goodput_kbps: (received as f64 * 8.0) / (duration_s * 1000.0),
        delivery_ratio_pct: if total_len > 0 {
            (received as f64 / total_len as f64) * 100.0
        } else {
            100.0
        },
        integrity_verified: actual_hash == expected_hash && received == total_len,
    })
}

/// Runs an unacknowledged Raw UDP transfer benchmark to `target_addr` (direct or via `protoforge-netem`).
///
/// The receiver binds `rx_socket`, collects datagrams until a short idle timeout (200ms)
/// after the sender finishes, and measures delivery ratio and goodput.
pub async fn run_raw_udp_baseline(
    rx_socket: UdpSocket,
    target_addr: SocketAddr,
    payload: &[u8],
    chunk_size: usize,
) -> Result<BaselineResult, CoreError> {
    let expected_hash = hex::encode(Sha256::digest(payload));
    let total_len = payload.len() as u64;

    let rx_task = tokio::spawn(async move {
        let mut buf = vec![0u8; 2048];
        let mut received_bytes = 0u64;
        let mut hasher = Sha256::new();
        let mut started = false;
        loop {
            let timeout = if started {
                Duration::from_millis(200)
            } else {
                Duration::from_secs(2)
            };
            match tokio::time::timeout(timeout, rx_socket.recv_from(&mut buf)).await {
                Ok(Ok((n, _))) => {
                    started = true;
                    hasher.update(&buf[..n]);
                    received_bytes += n as u64;
                }
                Ok(Err(e)) if e.kind() == std::io::ErrorKind::ConnectionReset => continue,
                Ok(Err(e)) => return Err(CoreError::Io(e)),
                Err(_) => break,
            }
        }
        Ok::<(u64, String), CoreError>((received_bytes, hex::encode(hasher.finalize())))
    });

    let tx_socket = UdpSocket::bind("127.0.0.1:0").await?;
    let start = Instant::now();
    for chunk in payload.chunks(chunk_size.clamp(64, 1400)) {
        tx_socket.send_to(chunk, target_addr).await?;
        // Small pacing to avoid instantaneous OS loopback socket buffer drops
        tokio::task::yield_now().await;
    }

    let (received, actual_hash) = rx_task
        .await
        .map_err(|e| CoreError::InvalidState(e.to_string()))??;
    // Subtract the 200ms idle-detection tail when computing active transfer duration if > 0.25s
    let raw_dur = start.elapsed().as_secs_f64();
    let duration_s = (raw_dur - 0.2).max(0.001);

    Ok(BaselineResult {
        protocol: "Raw UDP (unreliable)".to_string(),
        bytes_total: total_len,
        bytes_received: received,
        duration_s,
        goodput_kbps: (received as f64 * 8.0) / (duration_s * 1000.0),
        delivery_ratio_pct: if total_len > 0 {
            (received as f64 / total_len as f64) * 100.0
        } else {
            100.0
        },
        integrity_verified: actual_sha_match(&actual_hash, &expected_hash, received, total_len),
    })
}

fn actual_sha_match(actual: &str, expected: &str, received: u64, total: u64) -> bool {
    actual == expected && received == total
}
