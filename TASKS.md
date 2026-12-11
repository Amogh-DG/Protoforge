# ProtoForge Task Tracker (`TASKS.md`)

## Completed
- [x] Inspect workspace and screen designs in `design/`
- [x] Research RFC 768, RFC 9293, RFC 5681, RFC 6298, RFC 9000, RFC 9002, Van Jacobson (1988), and VTU BCS502 syllabus
- [x] Initialize Cargo workspace, `.gitignore`, `LICENSE`
- [x] Write `RESEARCH.md`, `PROTOCOL.md`, `ARCHITECTURE.md`, `DECISIONS.md`

## In Progress
- [ ] Phase 1: `protoforge-wire` binary packet codec and unit tests

## Pending
- [ ] Phase 2 & 3: `protoforge-core` UDP sockets, handshake/teardown, Stop-and-Wait, Go-Back-N, Selective Repeat
- [ ] Phase 4: Receiver flow control (`rwnd`), RFC 6298 RTT/RTO, Reno AIMD congestion control (`cwnd`)
- [ ] Phase 5: `protoforge-netem` bidirectional UDP impairment relay + presets
- [ ] Phase 6 & 8: File transfer (SHA-256, path safety, streaming) & TCP/raw-UDP baselines
- [ ] Phase 7: `protoforge-ui` native egui laboratory (Lab, Transfer, Packets, Metrics, Benchmarks, Spec)
- [ ] Phase 9: `protoforge-lab` automated experiments, CSV/JSON results, publication graphs
- [ ] Phase 10: `cargo fmt`, `clippy`, unit/integration tests, release build, GUI verification
- [ ] Phase 11 & 12: `README.md`, `TESTING.md`, `BENCHMARKS.md`, `PROJECT_REPORT.md`, `DEMO_GUIDE.md`, `VIVA.md`, launch scripts, sample files

## Blocked
- None
