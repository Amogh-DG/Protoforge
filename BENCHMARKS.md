# Experimental Evaluation & Benchmarks (`BENCHMARKS.md`)

All results below were measured using `protoforge-cli.exe experiment --out experiments/results` (67 trials over real localhost UDP sockets + `protoforge-netem`, seeded RNG) and `cargo bench -p protoforge-wire`.

## 1. Packet Loss Sweep (`RTT ~ 62 ms`, `25 ms` one-way latency, `N = 12`, `64 KiB`)

| Loss % | Stop-and-Wait (kbps / retx%) | Go-Back-N (kbps / retx%) | Selective Repeat (kbps / retx%) | SR + Reno CC (kbps / retx%) |
| :---: | :---: | :---: | :---: | :---: |
| **0%** | 127.5 / 0.0% | 1051.6 / 0.0% | **1057.9** / 0.0% | 844.4 / 0.0% |
| **1%** | 124.8 / 1.5% | 981.3 / 7.7% | **1036.4** / 0.7% | 763.5 / 0.7% |
| **5%** | 109.1 / 10.2% | 514.1 / 37.6% | **692.5** / 8.1% | 442.4 / 11.2% |
| **10%** | 87.2 / 18.8% | 55.5 / 65.2% | **610.0** / 15.1% | 344.7 / 14.3% |
| **20%** | 54.2 / 28.1% | 5.0 / 79.0% | **346.1** / 28.8% | 140.9 / 26.4% |

**Key Findings:**
- Under 0% loss, windowed protocols (`GBN`, `SR`) achieve **~8.3×** higher goodput than Stop-and-Wait by pipelining `12` segments per RTT.
- Under 10%–20% loss, Go-Back-N suffers severe goodput collapse (`55.5` $\rightarrow$ `5.0 kbps`) and `65–79%` retransmission overhead because every timeout resends the entire unacknowledged window and triggers RTO exponential backoff.
- Selective Repeat maintains **346.1 kbps** even at 20% packet loss (`69×` faster than GBN) by buffering out-of-order segments and retransmitting only lost packets.

## 2. Bandwidth-Constrained Congestion Control (`500 kbps`, `2%` loss, `20 ms` latency, `N = 16`)

| Mode | Goodput (kbps) | Retransmission Ratio | Duration |
| :--- | :---: | :---: | :---: |
| **SR Fixed Window (`N=16`)** | 308.7 | 27.5% | 1.698 s |
| **SR + Reno AIMD CC** | 298.1 | **4.3%** | 1.759 s |

Reno AIMD congestion control cuts retransmission overhead by **6.4×** (`27.5%` $\rightarrow$ `4.3%`) under bandwidth-constrained queueing while achieving nearly identical goodput.

## 3. Clean-Network Baselines (`64 KiB`, localhost)

- **Standard TCP:** `114,955.3 kbps` (`0.0046 s`, `100%` integrity)
- **Raw UDP (unreliable):** `16,844.2 kbps` (`0.031 s`, `100%` delivery on clean loopback)
- *Note:* TCP runs inside the OS kernel without user-space impairment; Raw UDP has no reliability/reordering guarantees under loss.

## 4. Criterion Microbenchmarks (`protoforge-wire`)

- `pfv1_encode_1024B`: **`179.29 ns`** median (`~5.7 GiB/s`)
- `pfv1_decode_1024B`: **`256.19 ns`** median (`~4.0 GiB/s`)

## 5. Generated Graphs
- [loss_vs_goodput.png](experiments/graphs/loss_vs_goodput.png)
- [loss_vs_retx.png](experiments/graphs/loss_vs_retx.png)
- [latency_vs_goodput.png](experiments/graphs/latency_vs_goodput.png)
- [window_vs_goodput.png](experiments/graphs/window_vs_goodput.png)
