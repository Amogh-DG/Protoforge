# ProtoForge Wire Protocol Specification (`PFv1`)

## 1. Overview

ProtoForge (`PFv1`) is a compact, fixed-header binary transport protocol encapsulated inside UDP datagrams. All multi-byte integer fields use **big-endian (network byte order)**.

- **Default max payload:** `1024` bytes (total wire size = `1052` bytes with 24-byte header + 4-byte CRC-32 trailer).
- **Hard max payload:** `1400` bytes (total wire size = `1428` bytes, safely below the standard 1472-byte IPv4/UDP MTU to avoid IP fragmentation).

---

## 2. Binary Packet Format

```
 0                   1                   2                   3
 0 1 2 3 4 5 6 7 8 9 0 1 2 3 4 5 6 7 8 9 0 1 2 3 4 5 6 7 8 9 0 1
+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+
|         Magic (0x5046 "PF")   | Ver:4 |Type:4 |     Flags     |  0x00..0x03
+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+
|                         Connection ID                         |  0x04..0x07
+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+
|                        Sequence Number                        |  0x08..0x0B
+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+
|                    Acknowledgement Number                     |  0x0C..0x0F
+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+
|       Receive Window (wnd)    |      Payload Length (len)     |  0x10..0x13
+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+
|                     Timestamp (ts_ms, u32)                    |  0x14..0x17
+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+
|                                                               |
|                   Payload (0 .. len bytes)                    |  0x18..0x18+len
|                                                               |
+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+
|                     CRC-32 Checksum (u32)                     |  0x18+len..+4
+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+-+
```

### Field Definitions

| Offset | Size | Type | Field | Description |
| :--- | :--- | :--- | :--- | :--- |
| `0x00` | 2 B | `u16` | `magic` | Protocol magic number: `0x5046` (`"PF"` in ASCII). |
| `0x02` | 1 B | `u8` | `ver_type` | Upper 4 bits: `version` (`0x1`). Lower 4 bits: `pkt_type`. |
| `0x03` | 1 B | `u8` | `flags` | Bitmask of control/segment flags. |
| `0x04` | 4 B | `u32` | `conn_id` | Unique connection/session identifier. |
| `0x08` | 4 B | `u32` | `seq` | 32-bit sequence number (packet-based). |
| `0x0C` | 4 B | `u32` | `ack` | 32-bit acknowledgement number. |
| `0x10` | 2 B | `u16` | `wnd` | Receiver-advertised available window (in packets). |
| `0x12` | 2 B | `u16` | `len` | Payload length in bytes (`0..=1400`). |
| `0x14` | 4 B | `u32` | `ts` | Sender monotonic timestamp (ms) for RTT/tracing. |
| `0x18` | `len` B | `[u8]` | `payload` | Application or metadata bytes. |
| `0x18+len` | 4 B | `u32` | `crc32` | IEEE CRC-32 over bytes `0x00..(0x18+len)`. |

---

## 3. Packet Types (`pkt_type`)

| Code | Name | Meaning |
| :--- | :--- | :--- |
| `0x1` | `INIT` | Sender initiates connection; proposes `conn_id` and initial `seq`. |
| `0x2` | `INIT_ACK` | Receiver accepts connection; advertises initial `wnd` and `ack`. |
| `0x3` | `DATA` | Carries file metadata (`FLAG_META`) or file chunk payload. |
| `0x4` | `ACK` | Acknowledges received data (cumulative in SW/GBN, individual in SR). |
| `0x5` | `FIN` | Graceful connection termination request/confirmation. |
| `0x6` | `RST` | Immediate error or connection reset notification. |

## 4. Flags (`flags` bitmask)

| Bit | Mask | Name | Meaning |
| :--- | :--- | :--- | :--- |
| 0 | `0x01` | `SYN` | Synchronize sequence number (used with `INIT` / `INIT_ACK`). |
| 1 | `0x02` | `ACK` | `ack` field is valid. |
| 2 | `0x04` | `RTX` | Packet is a retransmission (for Karn's algorithm & telemetry). |
| 3 | `0x08` | `FIN` | Finalize / close stream. |
| 4 | `0x10` | `RST` | Reset / abort transfer. |
| 5 | `0x20` | `META` | Payload contains JSON file transfer metadata (`FileMeta`). |
| 6 | `0x40` | `EOF` | Last data segment of the current file transfer. |
| 7 | `0x80` | `SACK` | Selective acknowledgement indicator (SR individual ACK). |

---

## 5. Validation Rules

Incoming datagrams MUST be rejected with a structured `WireError` if:
1. Total datagram length `< 28` bytes (minimum header + CRC-32).
2. `magic != 0x5046`.
3. `version != 1`.
4. `pkt_type` is not in `{1, 2, 3, 4, 5, 6}`.
5. `len > 1400` (exceeds max payload cap).
6. Total datagram length `!= 28 + len` (truncated or trailing garbage).
7. Computed `crc32fast` over `bytes[0..24+len]` does not match trailing `crc32`.

---

## 6. Protocol State Machines

### Connection Lifecycle

```
Sender                                  Receiver
  |                                        |
  |--- INIT (seq=0, conn_id, SYN) -------->|  (LISTEN -> SYN_RCVD)
  |<-- INIT_ACK (ack=1, wnd=R, SYN|ACK) ---|
  |  (ESTABLISHED)                         |  (ESTABLISHED)
  |                                        |
  |--- DATA (seq=0, META) ---------------->|
  |<-- ACK  (ack=1, wnd=R) ----------------|
  |--- DATA (seq=1..K) ------------------->|
  |<-- ACK  (ack=..., wnd=...) ------------|
  |                                        |
  |--- FIN (seq=K+1, FIN) ---------------->|  (CLOSING)
  |<-- FIN (ack=K+2, FIN|ACK) -------------|
  |  (CLOSED)                              |  (CLOSED)
```

### Sequence Number Wraparound
Sequence numbers are `u32` with modular comparison:
- `seq_lt(a, b)` is defined as `((a.wrapping_sub(b)) as i32) < 0` (serial number arithmetic, RFC 1982), supporting windows up to $2^{31} - 1$.
- For Stop-and-Wait, Go-Back-N, and Selective Repeat, sequence numbers start at `0` for `DATA` segments after handshake and increment by `1` per packet.
