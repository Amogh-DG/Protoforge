# ProtoForge — Reliable Transport Protocol & Network Experimentation Platform

ProtoForge is a modular reliable transport protocol (`PFv1`) and network experimentation platform written in Rust over real UDP sockets. It implements **Stop-and-Wait**, **Go-Back-N**, and **Selective Repeat** ARQ, receiver-advertised flow control (`rwnd`), RFC 6298 RTT/RTO estimation, Reno-inspired AIMD congestion control (`cwnd`, `ssthresh`), a bidirectional user-space network impairment relay (`protoforge-netem`), SHA-256 verified file transfer, TCP/raw-UDP baselines, and a native `eframe`/`egui` network laboratory.

## Workspace Structure

```
crates/
├── protoforge-wire/     # PFv1 binary packet codec, CRC-32, wraparound math, Criterion benches
├── protoforge-core/     # SW/GBN/SR state machines, RTT/RTO, AIMD CC, file transfer, TCP/UDP baselines
├── protoforge-netem/    # Bidirectional UDP impairment relay (loss, latency, jitter, corruption, dup, reorder, BW)
├── protoforge-lab/      # Automated parameter-sweep experiment runner + CSV/JSON export
├── protoforge-ui/       # Native egui/eframe + egui_plot dark engineering laboratory
└── protoforge-cli/      # Clap CLI (receive, send, relay, experiment, baseline, gui)
experiments/
├── results/             # Genuine CSV & JSON outputs from 67 experimental trials + baselines
└── graphs/              # Generated matplotlib comparison charts
samples/                 # Sample text, binary, and JSON files for transfer demos
scripts/                 # Windows launch scripts and benchmark plotting script
```

## Build & Run

### Prerequisites
- Rust toolchain (`rustc` / `cargo`, tested on `1.100.1`)

### Build Release Binary
```powershell
cargo build --release
```

### Launch Native GUI
```powershell
cargo run --release -p protoforge-cli -- gui
# or on Windows:
.\scripts\run_gui.bat
```

### CLI File Transfer (3 Terminals: Receiver, Relay, Sender)
```powershell
# Terminal 1: Receiver
.\target\release\protoforge-cli.exe receive --bind 127.0.0.1:9001 --out .\received --mode sr

# Terminal 2: Bidirectional Impairment Relay (Wi-Fi preset: 5% loss, 40ms latency)
.\target\release\protoforge-cli.exe relay --listen 127.0.0.1:9000 --target 127.0.0.1:9001 --preset wifi

# Terminal 3: Sender
.\target\release\protoforge-cli.exe send --to 127.0.0.1:9000 --file .\samples\sample_binary.bin --mode sr --window 12 --cc
```

### Run Automated Experiments & Baselines
```powershell
.\target\release\protoforge-cli.exe experiment --out experiments\results --quick
.\target\release\protoforge-cli.exe baseline --size-kb 128
```

## Documentation
- [PROTOCOL.md](PROTOCOL.md) — `PFv1` binary packet format and state machines
- [ARCHITECTURE.md](ARCHITECTURE.md) — Crate architecture and data flow
- [RESEARCH.md](RESEARCH.md) — Literature foundation (RFC 768, 5681, 6298, 9000, 9002, 9293; Van Jacobson 1988)
- [TESTING.md](TESTING.md) — Automated test suite and QA verification results
- [BENCHMARKS.md](BENCHMARKS.md) — Experimental evaluation and Criterion microbenchmarks
- [DECISIONS.md](DECISIONS.md) — Architectural decision records
