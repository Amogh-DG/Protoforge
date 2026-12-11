# ProtoForge Software Architecture

## 1. Crate Structure (Cargo Workspace)

ProtoForge is organized as a clean 6-crate Cargo workspace separating wire encoding, transport state machines, network impairment, experiment orchestration, CLI, and native GUI:

```
crates/
├── protoforge-wire/     # Binary packet codec (PFv1), CRC-32, validation, hex formatting
├── protoforge-core/     # Reliability engines (SW, GBN, SR), flow/congestion control,
│                        # RFC 6298 RTT/RTO, UDP socket sender/receiver, file transfer,
│                        # TCP/raw-UDP baselines, telemetry event stream
├── protoforge-netem/    # Bidirectional UDP network impairment relay (loss, latency,
│                        # jitter, corruption, duplication, reordering, token-bucket BW)
├── protoforge-lab/      # Automated experiment runner, parameter sweeps, CSV/JSON export
├── protoforge-cli/      # Clap CLI: receive, send, relay, experiment, baseline, gui
└── protoforge-ui/       # Native eframe/egui + egui_plot dark engineering laboratory
```

## 2. Dependency Graph

```
protoforge-ui  ──┐
                 ├──▶ protoforge-lab ──▶ protoforge-core ──▶ protoforge-wire
protoforge-cli ──┘          │                  │
                            └──────────────────┴──▶ protoforge-netem ──▶ protoforge-wire
```

- `protoforge-core` has **zero** UI dependencies and can be tested, benchmarked, and driven purely via `protoforge-cli` or `protoforge-lab`.
- Telemetry events are emitted over a bounded `tokio::sync::mpsc` / `std::sync::mpsc` ring-buffered channel so the UI never blocks the networking engine.

## 3. Core Subsystems

1. **Wire Layer (`protoforge-wire`):** Pure, allocation-minimal packet serialization/deserialization with strict bounds and CRC-32 checks.
2. **Transport Engine (`protoforge-core::transport`):**
   - `ReliabilityMode`: `StopAndWait`, `GoBackN`, `SelectiveRepeat`.
   - `CongestionControl`: Fixed-window mode vs. `RenoAimd` (Slow Start, Congestion Avoidance, timeout reduction).
   - `RttEstimator`: RFC 6298 `SRTT`, `RTTVAR`, `RTO` with Karn's algorithm and exponential backoff.
   - `FlowControl`: Respects receiver-advertised `wnd` (`rwnd`) with bounded receiver buffer.
3. **Impairment Relay (`protoforge-netem`):**
   - Independent async UDP proxy sitting between Sender and Receiver.
   - Bidirectional forward (`S -> R`) and reverse (`R -> S`) pipelines.
   - Seeded `SmallRng` for deterministic, reproducible experiments.
   - Token-bucket rate limiter + bounded queue capacity.
4. **File Transfer (`protoforge-core::transfer`):**
   - Streams files in 1024-byte chunks (no full-file buffering required).
   - Sends `FileMeta` (`filename`, `size`, `sha256`, `total_chunks`) in `META` packet.
   - Sanitizes filenames on receiver to prevent path traversal (`../` stripping, basename enforcement).
   - Computes and verifies SHA-256 on completion.
5. **Baselines (`protoforge-core::baseline`):**
   - Standard `TcpStream`/`TcpListener` file transfer benchmark.
   - Raw `UdpSocket` unacknowledged transfer benchmark (measures raw goodput and packet loss).
6. **GUI (`protoforge-ui`):**
   - `eframe` / `egui` native desktop app with `#0C0D0B` dark engineering theme, `#FF7A2F` ember accents, 0px corners, 1px hairlines, and 5 primary views: Lab, Transfer, Packets, Metrics, Benchmarks (+ Design Spec).
