use crate::config::TransportConfig;
use crate::error::CoreError;
use crate::telemetry::{TelemetryEvent, TransferStats};
use crate::transport::{
    receive_segments, send_segments, CancelToken, OutboundSegment, TelemetrySender,
};
use protoforge_wire::PacketFlags;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::fs::{self, File};
use std::io::{BufReader, BufWriter, Read, Write};
use std::net::SocketAddr;
use std::path::{Component, Path, PathBuf};
use std::time::Instant;
use tokio::net::UdpSocket;

/// Metadata sent in the initial `FLAG_META` segment before file chunks.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FileMeta {
    pub filename: String,
    pub size: u64,
    pub sha256: String,
    pub total_chunks: u32,
}

/// Sanitizes an untrusted filename so it cannot escape the output directory.
pub fn sanitize_filename(raw: &str) -> Result<String, CoreError> {
    if raw.contains('/') || raw.contains('\\') || raw.contains('\0') {
        let candidate = Path::new(raw)
            .file_name()
            .and_then(|s| s.to_str())
            .ok_or_else(|| CoreError::UnsafeFilename(raw.to_string()))?;
        return sanitize_filename(candidate);
    }
    let path = Path::new(raw);
    let mut components = path.components();
    match (components.next(), components.next()) {
        (Some(Component::Normal(name)), None) => {
            let s = name.to_string_lossy().to_string();
            if s.is_empty() || s == "." || s == ".." {
                Err(CoreError::UnsafeFilename(raw.to_string()))
            } else {
                Ok(s)
            }
        }
        _ => Err(CoreError::UnsafeFilename(raw.to_string())),
    }
}

/// Computes `(byte_size, sha256_hex)` by streaming the file in 64 KiB blocks.
pub fn compute_file_sha256(path: &Path) -> Result<(u64, String), CoreError> {
    let file = File::open(path)?;
    let mut reader = BufReader::new(file);
    let mut hasher = Sha256::new();
    let mut buf = [0u8; 64 * 1024];
    let mut total = 0u64;
    loop {
        let n = reader.read(&mut buf)?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
        total += n as u64;
    }
    Ok((total, hex::encode(hasher.finalize())))
}

/// Sends a file over a `UdpSocket` using the configured ProtoForge reliability protocol.
pub async fn send_file(
    socket: &UdpSocket,
    remote_addr: SocketAddr,
    path: &Path,
    config: &TransportConfig,
    telemetry: Option<&TelemetrySender>,
    cancel: &CancelToken,
) -> Result<TransferStats, CoreError> {
    let filename = path
        .file_name()
        .and_then(|s| s.to_str())
        .ok_or_else(|| CoreError::UnsafeFilename(path.display().to_string()))?
        .to_string();

    let (file_size, sha256) = compute_file_sha256(path)?;
    let chunk_size = config
        .payload_size
        .clamp(64, protoforge_wire::MAX_PAYLOAD_SIZE);
    let total_chunks = if file_size == 0 {
        0
    } else {
        file_size.div_ceil(chunk_size as u64) as u32
    };

    let meta = FileMeta {
        filename: filename.clone(),
        size: file_size,
        sha256: sha256.clone(),
        total_chunks,
    };
    let meta_bytes = serde_json::to_vec(&meta)?;

    let mut segments = Vec::with_capacity(1 + total_chunks as usize);
    segments.push(OutboundSegment {
        flags: PacketFlags::META,
        payload: meta_bytes,
    });

    let file = File::open(path)?;
    let mut reader = BufReader::new(file);
    let mut buf = vec![0u8; chunk_size];
    loop {
        let n = reader.read(&mut buf)?;
        if n == 0 {
            break;
        }
        segments.push(OutboundSegment {
            flags: PacketFlags::NONE,
            payload: buf[..n].to_vec(),
        });
    }

    send_segments(
        socket,
        remote_addr,
        &segments,
        &filename,
        file_size,
        &sha256,
        config,
        telemetry,
        cancel,
    )
    .await
}

/// Receives a file over a `UdpSocket`, writing it safely into `output_dir` and verifying SHA-256.
pub async fn receive_file(
    socket: &UdpSocket,
    output_dir: &Path,
    config: &TransportConfig,
    telemetry: Option<&TelemetrySender>,
    cancel: &CancelToken,
) -> Result<TransferStats, CoreError> {
    fs::create_dir_all(output_dir)?;
    let start = Instant::now();

    let mut meta: Option<FileMeta> = None;
    let mut writer: Option<BufWriter<File>> = None;
    let mut out_path: Option<PathBuf> = None;
    let mut hasher = Sha256::new();
    let mut bytes_written = 0u64;
    let mut chunks_received = 0u32;

    receive_segments(socket, config, telemetry, cancel, |flags, data| {
        if flags.contains(PacketFlags::META) {
            let parsed: FileMeta = serde_json::from_slice(data)?;
            let safe_name = sanitize_filename(&parsed.filename)?;
            let target_path = output_dir.join(&safe_name);
            let file = File::create(&target_path)?;
            writer = Some(BufWriter::new(file));
            out_path = Some(target_path);
            meta = Some(parsed);
        } else {
            let w = writer.as_mut().ok_or_else(|| {
                CoreError::InvalidState("received DATA chunk before META header".to_string())
            })?;
            w.write_all(data)?;
            hasher.update(data);
            bytes_written += data.len() as u64;
            chunks_received += 1;
        }
        Ok(())
    })
    .await?;

    if let Some(mut w) = writer {
        w.flush()?;
    }

    let meta = meta.ok_or_else(|| {
        CoreError::InvalidState("transfer ended without receiving file metadata".to_string())
    })?;
    let actual_sha = hex::encode(hasher.finalize());
    let integrity_ok = actual_sha == meta.sha256 && bytes_written == meta.size;

    let elapsed = start.elapsed().as_secs_f64().max(0.001);
    let stats = TransferStats {
        filename: out_path
            .as_ref()
            .and_then(|p| p.file_name())
            .and_then(|s| s.to_str())
            .unwrap_or(&meta.filename)
            .to_string(),
        bytes_total: meta.size,
        bytes_transferred: bytes_written,
        segments_total: meta.total_chunks,
        segments_acked: chunks_received,
        duration_s: elapsed,
        goodput_kbps: (bytes_written as f64 * 8.0) / (elapsed * 1000.0),
        sha256_expected: meta.sha256.clone(),
        sha256_actual: actual_sha.clone(),
        integrity_verified: integrity_ok,
        success: integrity_ok,
        error_message: if integrity_ok {
            None
        } else {
            Some("SHA-256 mismatch".to_string())
        },
        ..Default::default()
    };

    if let Some(tx) = telemetry {
        let _ = tx.try_send(TelemetryEvent::Progress(stats.clone()));
    }

    if !integrity_ok {
        return Err(CoreError::IntegrityMismatch {
            expected: meta.sha256,
            actual: actual_sha,
        });
    }

    Ok(stats)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_path_traversal_filenames() {
        assert_eq!(sanitize_filename("report.pdf").unwrap(), "report.pdf");
        assert_eq!(sanitize_filename("../evil.txt").unwrap(), "evil.txt");
        assert_eq!(sanitize_filename("C:\\temp\\ok.bin").unwrap(), "ok.bin");
        assert!(sanitize_filename("..").is_err());
        assert!(sanitize_filename("").is_err());
    }
}
