# ProtoForge Task Tracker (`TASKS.md`)

## Completed
- [x] Inspect workspace and screen designs in `design/`
- [x] Research RFC 768, RFC 9293, RFC 5681, RFC 6298, RFC 9000, RFC 9002, Van Jacobson (1988)
- [x] Initialize Cargo workspace, `.gitignore`, `LICENSE`
- [x] Write `RESEARCH.md`, `PROTOCOL.md`, `ARCHITECTURE.md`, `DECISIONS.md`
- [x] Phase 1: `protoforge-wire` binary packet codec, CRC-32, and 10 unit tests
- [x] Phase 2 & 3: `protoforge-core` UDP sockets, handshake/teardown, Stop-and-Wait, Go-Back-N, Selective Repeat
- [x] Phase 4: Receiver flow control (`rwnd`), RFC 6298 RTT/RTO, Reno AIMD congestion control (`cwnd`)
- [x] Phase 5: `protoforge-netem` bidirectional UDP impairment relay + 8 presets + integration tests
- [x] Phase 6 & 8: File transfer (SHA-256, path safety, streaming), TCP/raw-UDP baselines, and `protoforge-cli`
- [x] Phase 7: `protoforge-ui` native egui laboratory (Lab, Transfer, Packets, Metrics, Benchmarks, Spec)
- [x] Phase 9: `protoforge-lab` automated experiments (67 trials), CSV/JSON results, and 4 matplotlib graphs
- [x] Phase 10: `cargo fmt --check`, `cargo clippy -- -D warnings`, `cargo test --workspace` (24/24), release build, GUI launch check, Criterion benches
- [x] Phase 12: `README.md`, `TESTING.md`, `BENCHMARKS.md`, sample files, and Windows launch scripts

## Skipped (Per User Request)
- [~] VTU formal report, viva guide, and demo guide (`PROJECT_REPORT.md`, `VIVA.md`, `DEMO_GUIDE.md`)

## Blocked
- None
