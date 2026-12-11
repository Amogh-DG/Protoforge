# Testing & Quality Assurance (`TESTING.md`)

## Automated Checks Run

| Check | Command | Outcome |
| :--- | :--- | :--- |
| Formatting | `cargo fmt --all --check` | Passed (0 diffs) |
| Linter | `cargo clippy --workspace --all-targets -- -D warnings` | Passed (0 warnings) |
| Workspace Tests | `cargo test --workspace` | **24 / 24 passed** |
| Release Build | `cargo build --release` | Passed |
| GUI Smoke Launch | `protoforge-cli.exe gui` (3s process check) | Passed (launched cleanly, exit-free) |

## Test Breakdown (`24` tests total)

- **`protoforge-wire` (10 unit tests):**
  - Round-trip encode/decode across `INIT`, `INIT_ACK`, `DATA`, `ACK`, `FIN`, `RST`
  - Max payload (`1400 B`) round-trip
  - Rejections: too-short packets, invalid magic, unsupported version, unknown packet type, oversized payload, length mismatch, corrupted CRC-32
  - 32-bit RFC 1982 sequence wraparound arithmetic
- **`protoforge-core` unit tests (5 tests):**
  - RFC 6298 initial/subsequent `SRTT`/`RTTVAR`/`RTO` updates and exponential backoff clamping
  - Reno AIMD slow-start + congestion avoidance + timeout reduction
  - Receiver flow-control (`rwnd`) window capping
  - Path-traversal filename sanitization (`../evil.txt`, `..`, empty)
- **`protoforge-core` integration tests over real localhost UDP sockets (6 tests):**
  - Stop-and-Wait, Go-Back-N, and Selective Repeat end-to-end transfers
  - Unavailable receiver timeout (`WSAECONNRESET` handling on Windows)
  - Full file transfer with streaming SHA-256 verification
  - Standard TCP and Raw UDP clean-network baselines
- **`protoforge-netem` impaired UDP transfer tests (3 tests):**
  - Stop-and-Wait under 12% loss, 5% bit corruption, 5% duplication
  - Go-Back-N + Reno CC under 10% loss, 5% corruption, 5% duplication, 10% reordering
  - Selective Repeat + Reno CC under 15% loss, 5% corruption, 5% duplication, 15% reordering

## Scope & Limitations
- All automated tests execute over localhost (`127.0.0.1`) UDP/TCP sockets and `protoforge-netem`. Multi-host LAN and Linux `tc netem` comparisons were not executed in this Windows environment.
