//! Binary packet codec for the ProtoForge (`PFv1`) transport protocol.
//!
//! Wire layout (big-endian / network byte order):
//! - `0x00..0x02` `magic`: `0x5046` ("PF")
//! - `0x02..0x03` `ver_type`: `(version << 4) | (pkt_type & 0x0F)`
//! - `0x03..0x04` `flags`: bitmask (`SYN`, `ACK`, `RTX`, `FIN`, `RST`, `META`, `EOF`, `SACK`)
//! - `0x04..0x08` `conn_id`: `u32`
//! - `0x08..0x0C` `seq`: `u32`
//! - `0x0C..0x10` `ack`: `u32`
//! - `0x10..0x12` `wnd`: `u16`
//! - `0x12..0x14` `len`: `u16` (`0..=MAX_PAYLOAD_SIZE`)
//! - `0x14..0x18` `ts`: `u32` (sender timestamp in ms)
//! - `0x18..(0x18+len)` `payload`
//! - `(0x18+len)..(0x1C+len)` `crc32`: IEEE CRC-32 over header + payload

use serde::{Deserialize, Serialize};
use std::fmt;
use thiserror::Error;

/// Magic bytes `"PF"` (`0x5046`).
pub const MAGIC: u16 = 0x5046;
/// Current protocol version (`1`).
pub const PROTOCOL_VERSION: u8 = 1;
/// Fixed header size in bytes.
pub const HEADER_LEN: usize = 24;
/// Trailing CRC-32 checksum size in bytes.
pub const CRC_LEN: usize = 4;
/// Minimum valid packet size in bytes (`HEADER_LEN + CRC_LEN`).
pub const MIN_PACKET_LEN: usize = HEADER_LEN + CRC_LEN;
/// Default payload chunk size in bytes (keeps total UDP payload at 1052 B).
pub const DEFAULT_PAYLOAD_SIZE: usize = 1024;
/// Hard upper bound on payload size to avoid IPv4 fragmentation over 1500 B Ethernet MTU.
pub const MAX_PAYLOAD_SIZE: usize = 1400;

/// Packet types supported by `PFv1`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[repr(u8)]
pub enum PacketType {
    Init = 0x1,
    InitAck = 0x2,
    Data = 0x3,
    Ack = 0x4,
    Fin = 0x5,
    Rst = 0x6,
}

impl PacketType {
    /// Returns a short uppercase label for tables and packet inspectors.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Init => "INIT",
            Self::InitAck => "INIT_ACK",
            Self::Data => "DATA",
            Self::Ack => "ACK",
            Self::Fin => "FIN",
            Self::Rst => "RST",
        }
    }
}

impl fmt::Display for PacketType {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl TryFrom<u8> for PacketType {
    type Error = WireError;

    fn try_from(value: u8) -> Result<Self, Self::Error> {
        match value {
            0x1 => Ok(Self::Init),
            0x2 => Ok(Self::InitAck),
            0x3 => Ok(Self::Data),
            0x4 => Ok(Self::Ack),
            0x5 => Ok(Self::Fin),
            0x6 => Ok(Self::Rst),
            other => Err(WireError::UnknownPacketType(other)),
        }
    }
}

/// Control and segment flags (`u8` bitmask).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct PacketFlags(pub u8);

impl PacketFlags {
    pub const NONE: Self = Self(0);
    pub const SYN: Self = Self(0x01);
    pub const ACK: Self = Self(0x02);
    pub const RTX: Self = Self(0x04);
    pub const FIN: Self = Self(0x08);
    pub const RST: Self = Self(0x10);
    pub const META: Self = Self(0x20);
    pub const EOF: Self = Self(0x40);
    pub const SACK: Self = Self(0x80);

    #[must_use]
    pub const fn contains(self, other: Self) -> bool {
        (self.0 & other.0) == other.0
    }

    #[must_use]
    pub const fn with(self, other: Self) -> Self {
        Self(self.0 | other.0)
    }

    /// Formats active flags as a compact string (e.g., `"SYN|ACK"` or `"-"`).
    #[must_use]
    pub fn label(self) -> String {
        let mut parts = Vec::new();
        if self.contains(Self::SYN) {
            parts.push("SYN");
        }
        if self.contains(Self::ACK) {
            parts.push("ACK");
        }
        if self.contains(Self::RTX) {
            parts.push("RTX");
        }
        if self.contains(Self::FIN) {
            parts.push("FIN");
        }
        if self.contains(Self::RST) {
            parts.push("RST");
        }
        if self.contains(Self::META) {
            parts.push("META");
        }
        if self.contains(Self::EOF) {
            parts.push("EOF");
        }
        if self.contains(Self::SACK) {
            parts.push("SACK");
        }
        if parts.is_empty() {
            "-".to_string()
        } else {
            parts.join("|")
        }
    }
}

/// Errors produced during packet encoding or decoding.
#[derive(Debug, Error, PartialEq, Eq)]
pub enum WireError {
    #[error("packet too short: {actual} bytes (minimum {MIN_PACKET_LEN})")]
    PacketTooShort { actual: usize },

    #[error("invalid magic number: 0x{0:04X} (expected 0x{MAGIC:04X})")]
    InvalidMagic(u16),

    #[error("unsupported protocol version: {0} (expected {PROTOCOL_VERSION})")]
    UnsupportedVersion(u8),

    #[error("unknown packet type: 0x{0:02X}")]
    UnknownPacketType(u8),

    #[error("payload length {0} exceeds maximum {MAX_PAYLOAD_SIZE}")]
    PayloadTooLarge(usize),

    #[error("packet length mismatch: header declares {declared} bytes payload (total {expected}), got {actual} bytes")]
    LengthMismatch {
        declared: usize,
        expected: usize,
        actual: usize,
    },

    #[error("CRC-32 mismatch: expected 0x{expected:08X}, computed 0x{computed:08X}")]
    ChecksumMismatch { expected: u32, computed: u32 },
}

/// Decoded ProtoForge `PFv1` packet.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Packet {
    pub version: u8,
    pub pkt_type: PacketType,
    pub flags: PacketFlags,
    pub conn_id: u32,
    pub seq: u32,
    pub ack: u32,
    pub wnd: u16,
    pub ts: u32,
    pub payload: Vec<u8>,
}

impl Packet {
    /// Creates a new `PFv1` packet.
    #[must_use]
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        pkt_type: PacketType,
        flags: PacketFlags,
        conn_id: u32,
        seq: u32,
        ack: u32,
        wnd: u16,
        ts: u32,
        payload: Vec<u8>,
    ) -> Self {
        Self {
            version: PROTOCOL_VERSION,
            pkt_type,
            flags,
            conn_id,
            seq,
            ack,
            wnd,
            ts,
            payload,
        }
    }

    /// Total wire size in bytes (`HEADER_LEN + payload.len() + CRC_LEN`).
    #[must_use]
    pub fn wire_len(&self) -> usize {
        HEADER_LEN + self.payload.len() + CRC_LEN
    }

    /// Encodes the packet into a newly allocated big-endian byte vector with trailing CRC-32.
    pub fn encode(&self) -> Result<Vec<u8>, WireError> {
        let mut buf = Vec::with_capacity(self.wire_len());
        self.encode_into(&mut buf)?;
        Ok(buf)
    }

    /// Encodes the packet into `buf`, clearing any previous contents.
    pub fn encode_into(&self, buf: &mut Vec<u8>) -> Result<(), WireError> {
        if self.version != PROTOCOL_VERSION {
            return Err(WireError::UnsupportedVersion(self.version));
        }
        if self.payload.len() > MAX_PAYLOAD_SIZE {
            return Err(WireError::PayloadTooLarge(self.payload.len()));
        }

        buf.clear();
        buf.reserve(self.wire_len());

        let ver_type = ((self.version & 0x0F) << 4) | ((self.pkt_type as u8) & 0x0F);
        let len_u16 = self.payload.len() as u16;

        buf.extend_from_slice(&MAGIC.to_be_bytes());
        buf.push(ver_type);
        buf.push(self.flags.0);
        buf.extend_from_slice(&self.conn_id.to_be_bytes());
        buf.extend_from_slice(&self.seq.to_be_bytes());
        buf.extend_from_slice(&self.ack.to_be_bytes());
        buf.extend_from_slice(&self.wnd.to_be_bytes());
        buf.extend_from_slice(&len_u16.to_be_bytes());
        buf.extend_from_slice(&self.ts.to_be_bytes());
        buf.extend_from_slice(&self.payload);

        let crc = crc32fast::hash(buf);
        buf.extend_from_slice(&crc.to_be_bytes());
        Ok(())
    }

    /// Computes the IEEE CRC-32 of the encoded header + payload.
    pub fn compute_crc32(&self) -> Result<u32, WireError> {
        let encoded = self.encode()?;
        let crc_offset = encoded.len() - CRC_LEN;
        Ok(u32::from_be_bytes([
            encoded[crc_offset],
            encoded[crc_offset + 1],
            encoded[crc_offset + 2],
            encoded[crc_offset + 3],
        ]))
    }

    /// Decodes and strictly validates a raw UDP datagram into a `Packet`.
    pub fn decode(bytes: &[u8]) -> Result<Self, WireError> {
        if bytes.len() < MIN_PACKET_LEN {
            return Err(WireError::PacketTooShort {
                actual: bytes.len(),
            });
        }

        let magic = u16::from_be_bytes([bytes[0], bytes[1]]);
        if magic != MAGIC {
            return Err(WireError::InvalidMagic(magic));
        }

        let ver_type = bytes[2];
        let version = (ver_type >> 4) & 0x0F;
        if version != PROTOCOL_VERSION {
            return Err(WireError::UnsupportedVersion(version));
        }

        let pkt_type = PacketType::try_from(ver_type & 0x0F)?;
        let flags = PacketFlags(bytes[3]);
        let conn_id = u32::from_be_bytes([bytes[4], bytes[5], bytes[6], bytes[7]]);
        let seq = u32::from_be_bytes([bytes[8], bytes[9], bytes[10], bytes[11]]);
        let ack = u32::from_be_bytes([bytes[12], bytes[13], bytes[14], bytes[15]]);
        let wnd = u16::from_be_bytes([bytes[16], bytes[17]]);
        let payload_len = u16::from_be_bytes([bytes[18], bytes[19]]) as usize;
        let ts = u32::from_be_bytes([bytes[20], bytes[21], bytes[22], bytes[23]]);

        if payload_len > MAX_PAYLOAD_SIZE {
            return Err(WireError::PayloadTooLarge(payload_len));
        }

        let expected_total = HEADER_LEN + payload_len + CRC_LEN;
        if bytes.len() != expected_total {
            return Err(WireError::LengthMismatch {
                declared: payload_len,
                expected: expected_total,
                actual: bytes.len(),
            });
        }

        let body_end = HEADER_LEN + payload_len;
        let expected_crc = u32::from_be_bytes([
            bytes[body_end],
            bytes[body_end + 1],
            bytes[body_end + 2],
            bytes[body_end + 3],
        ]);
        let computed_crc = crc32fast::hash(&bytes[..body_end]);
        if expected_crc != computed_crc {
            return Err(WireError::ChecksumMismatch {
                expected: expected_crc,
                computed: computed_crc,
            });
        }

        Ok(Self {
            version,
            pkt_type,
            flags,
            conn_id,
            seq,
            ack,
            wnd,
            ts,
            payload: bytes[HEADER_LEN..body_end].to_vec(),
        })
    }
}

/// Serial number arithmetic (RFC 1982): returns `true` if `a < b` modulo $2^{32}$.
#[must_use]
pub const fn seq_lt(a: u32, b: u32) -> bool {
    (a.wrapping_sub(b) as i32) < 0
}

/// Serial number arithmetic: returns `true` if `a <= b` modulo $2^{32}$.
#[must_use]
pub const fn seq_le(a: u32, b: u32) -> bool {
    a == b || seq_lt(a, b)
}

/// Serial number arithmetic: returns `true` if `a > b` modulo $2^{32}$.
#[must_use]
pub const fn seq_gt(a: u32, b: u32) -> bool {
    seq_lt(b, a)
}

/// Serial number arithmetic: returns `true` if `a >= b` modulo $2^{32}$.
#[must_use]
pub const fn seq_ge(a: u32, b: u32) -> bool {
    a == b || seq_gt(a, b)
}

/// Formats a byte slice as a compact hex string grouped by 16 bytes per line.
#[must_use]
pub fn format_hex_dump(bytes: &[u8], max_bytes: usize) -> String {
    let slice = &bytes[..bytes.len().min(max_bytes)];
    let mut out = String::new();
    for (row_idx, chunk) in slice.chunks(16).enumerate() {
        if row_idx > 0 {
            out.push('\n');
        }
        out.push_str(&format!("{:04X}  ", row_idx * 16));
        for (i, b) in chunk.iter().enumerate() {
            if i > 0 {
                out.push(' ');
            }
            out.push_str(&format!("{b:02X}"));
        }
    }
    if bytes.len() > max_bytes {
        out.push_str(&format!("\n... ({} more bytes)", bytes.len() - max_bytes));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roundtrip_all_packet_types() {
        let types = [
            PacketType::Init,
            PacketType::InitAck,
            PacketType::Data,
            PacketType::Ack,
            PacketType::Fin,
            PacketType::Rst,
        ];

        for (idx, pkt_type) in types.into_iter().enumerate() {
            let payload = if pkt_type == PacketType::Data {
                b"hello protoforge".to_vec()
            } else {
                Vec::new()
            };
            let pkt = Packet::new(
                pkt_type,
                PacketFlags::ACK.with(PacketFlags::RTX),
                0x1234_5678,
                100 + idx as u32,
                99 + idx as u32,
                32,
                749,
                payload.clone(),
            );
            let encoded = pkt.encode().expect("encode must succeed");
            assert_eq!(encoded.len(), HEADER_LEN + payload.len() + CRC_LEN);
            let decoded = Packet::decode(&encoded).expect("decode must succeed");
            assert_eq!(decoded, pkt);
        }
    }

    #[test]
    fn roundtrip_max_payload() {
        let payload = vec![0xAB; MAX_PAYLOAD_SIZE];
        let pkt = Packet::new(
            PacketType::Data,
            PacketFlags::NONE,
            42,
            0,
            0,
            16,
            1000,
            payload,
        );
        let encoded = pkt.encode().unwrap();
        assert_eq!(encoded.len(), HEADER_LEN + MAX_PAYLOAD_SIZE + CRC_LEN);
        let decoded = Packet::decode(&encoded).unwrap();
        assert_eq!(decoded, pkt);
    }

    #[test]
    fn reject_too_short_packet() {
        let err = Packet::decode(&[0x50, 0x46, 0x13]).unwrap_err();
        assert_eq!(err, WireError::PacketTooShort { actual: 3 });
    }

    #[test]
    fn reject_invalid_magic() {
        let pkt = Packet::new(PacketType::Ack, PacketFlags::ACK, 1, 0, 1, 16, 0, vec![]);
        let mut bytes = pkt.encode().unwrap();
        bytes[0] = 0x00;
        let err = Packet::decode(&bytes).unwrap_err();
        assert_eq!(err, WireError::InvalidMagic(0x0046));
    }

    #[test]
    fn reject_unsupported_version() {
        let pkt = Packet::new(PacketType::Ack, PacketFlags::ACK, 1, 0, 1, 16, 0, vec![]);
        let mut bytes = pkt.encode().unwrap();
        bytes[2] = (2 << 4) | (PacketType::Ack as u8);
        let err = Packet::decode(&bytes).unwrap_err();
        assert_eq!(err, WireError::UnsupportedVersion(2));
    }

    #[test]
    fn reject_unknown_packet_type() {
        let pkt = Packet::new(PacketType::Ack, PacketFlags::ACK, 1, 0, 1, 16, 0, vec![]);
        let mut bytes = pkt.encode().unwrap();
        bytes[2] = (PROTOCOL_VERSION << 4) | 0x0F;
        let err = Packet::decode(&bytes).unwrap_err();
        assert_eq!(err, WireError::UnknownPacketType(0x0F));
    }

    #[test]
    fn reject_oversized_payload_encode_and_decode() {
        let pkt = Packet::new(
            PacketType::Data,
            PacketFlags::NONE,
            1,
            0,
            0,
            16,
            0,
            vec![0; MAX_PAYLOAD_SIZE + 1],
        );
        assert_eq!(
            pkt.encode().unwrap_err(),
            WireError::PayloadTooLarge(MAX_PAYLOAD_SIZE + 1)
        );

        let valid = Packet::new(
            PacketType::Data,
            PacketFlags::NONE,
            1,
            0,
            0,
            16,
            0,
            vec![1, 2],
        );
        let mut bytes = valid.encode().unwrap();
        let bad_len = (MAX_PAYLOAD_SIZE as u16 + 1).to_be_bytes();
        bytes[18] = bad_len[0];
        bytes[19] = bad_len[1];
        assert_eq!(
            Packet::decode(&bytes).unwrap_err(),
            WireError::PayloadTooLarge(MAX_PAYLOAD_SIZE + 1)
        );
    }

    #[test]
    fn reject_length_mismatch() {
        let pkt = Packet::new(
            PacketType::Data,
            PacketFlags::NONE,
            1,
            0,
            0,
            16,
            0,
            b"abc".to_vec(),
        );
        let mut bytes = pkt.encode().unwrap();
        bytes.push(0xFF);
        assert_eq!(
            Packet::decode(&bytes).unwrap_err(),
            WireError::LengthMismatch {
                declared: 3,
                expected: 31,
                actual: 32,
            }
        );
    }

    #[test]
    fn reject_corrupted_crc() {
        let pkt = Packet::new(
            PacketType::Data,
            PacketFlags::NONE,
            7,
            13,
            0,
            16,
            500,
            b"payload-data".to_vec(),
        );
        let mut bytes = pkt.encode().unwrap();
        bytes[25] ^= 0x01; // Flip 1 bit in payload
        assert!(matches!(
            Packet::decode(&bytes),
            Err(WireError::ChecksumMismatch { .. })
        ));
    }

    #[test]
    fn sequence_wraparound_arithmetic() {
        let max_u32 = u32::MAX;
        assert!(seq_lt(max_u32 - 2, max_u32));
        assert!(seq_lt(max_u32, 0));
        assert!(seq_lt(max_u32, 5));
        assert!(seq_gt(5, max_u32));
        assert!(seq_le(0, 0));
        assert!(seq_ge(0, max_u32));
    }
}
