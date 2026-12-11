# Architectural & Engineering Decisions (`DECISIONS.md`)

## ADR-001: Cargo Workspace with 6 Focused Crates
- **Decision:** Split the codebase into `protoforge-wire`, `protoforge-core`, `protoforge-netem`, `protoforge-lab`, `protoforge-cli`, and `protoforge-ui`.
- **Rationale:** Keeps the core protocol engine decoupled from the GUI, enables fast incremental compilation, allows pure unit testing of wire/protocol logic, and cleanly separates the user-space impairment relay from endpoints.

## ADR-002: `eframe` / `egui` + `egui_plot` for Native Desktop GUI
- **Decision:** Use `eframe` (`egui` 0.30) and `egui_plot` instead of GPUI or a web/Electron frontend.
- **Rationale:** `egui` is pure Rust, compiles cleanly on Windows/Linux/macOS with zero external browser/JS runtime, supports custom 0px-radius dark engineering styling, custom `Painter` canvases (for the time-space diagram and segment map), and live `egui_plot` charts at 60 FPS.

## ADR-003: Fixed 24-Byte Header + Trailing 4-Byte CRC-32 (`PFv1`)
- **Decision:** Include `magic (u16)`, `ver_type (u8)`, `flags (u8)`, `conn_id (u32)`, `seq (u32)`, `ack (u32)`, `wnd (u16)`, `len (u16)`, `ts (u32)`, variable payload (`0..=1400`), and trailing `crc32 (u32)`.
- **Rationale:** Big-endian layout is trivial to inspect in hex dumps, `1024 B` default payload keeps total UDP payload at `1052 B` (well under 1472 B IPv4 MTU), and `conn_id` + `ts` enable multi-session demultiplexing and accurate RTT/inspector telemetry.

## ADR-004: Packet-Based Sequence Numbers with 32-Bit Modular Arithmetic
- **Decision:** Sequence numbers count packets (segments) rather than bytes.
- **Rationale:** Simplifies Stop-and-Wait, Go-Back-N, and Selective Repeat window visualization (e.g. `base 29 next 41 win 12`) and segment map rendering while supporting transfers up to $2^{32} \times 1024\text{ B} = 4\text{ TiB}$ with RFC 1982 serial number wraparound.

## ADR-005: Bounded Telemetry Ring Buffer
- **Decision:** Limit in-memory packet capture history in the UI to a bounded ring buffer (e.g., 5,000 packets) and metric samples to 1,200 points.
- **Rationale:** Prevents unbounded memory growth during large file transfers or high-rate experiments and keeps UI rendering O(visible rows).

## ADR-006: User-Space Bidirectional UDP Relay vs. OS `tc netem`
- **Decision:** Implement `protoforge-netem` as a user-space UDP relay on Windows/cross-platform, while documenting OS-level `tc netem` on Linux/WSL2 as an optional comparison environment.
- **Rationale:** Windows has no native `tc netem`; a user-space UDP relay works identically on Windows/macOS/Linux without requiring administrator privileges or modifying global network settings, and allows seeded reproducibility.
