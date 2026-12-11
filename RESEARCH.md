# ProtoForge — Research Foundation & Literature Review

## 1. Introduction

**ProtoForge** is an independent educational reliable transport protocol and network experimentation platform implemented in Rust over UDP. It is designed to experimentally investigate reliability, flow control, congestion control, and round-trip time (RTT) estimation under controlled, reproducible network impairments.

> **Scope Clarification:** ProtoForge is *not* a complete implementation of TCP or QUIC. Rather, it is a clean-room educational transport protocol inspired by established IETF standards and peer-reviewed networking research.

---

## 2. Why UDP Does Not Guarantee Reliable Delivery

As specified in **RFC 768** (Postel, 1980), the User Datagram Protocol (UDP) provides a minimal, connectionless, transaction-oriented datagram service over IP:
- **No connection state:** UDP does not perform a handshake or maintain per-flow state at endpoints.
- **No delivery guarantee:** Datagrams may be silently dropped by congested routers, tail-drop queues, or noisy wireless links.
- **No ordering guarantee:** Independent IP routing paths or queuing delays can deliver datagrams out of order.
- **No duplicate suppression:** Link-layer retransmissions or multipath routing may deliver identical datagrams multiple times.
- **Optional/minimal error recovery:** UDP's 16-bit checksum detects bit errors (and is mandatory in IPv6, optional in IPv4), but corrupted datagrams are simply discarded without notifying the sender.
- **No flow or congestion control:** UDP applications can transmit at full line rate regardless of receiver buffer capacity or network congestion, risking buffer overflow and congestion collapse.

---

## 3. How Transport Protocols Achieve Reliability

Building reliability atop an unreliable datagram substrate requires five core mechanisms (RFC 9293, RFC 9000):
1. **Error Detection:** Strong integrity checks (e.g., CRC-32) over headers and payloads to detect bit corruption and reject damaged packets.
2. **Sequence Numbering:** Assigning monotonically increasing sequence numbers (with well-defined modular arithmetic) so receivers can detect gaps, reorder out-of-order segments, and discard duplicates.
3. **Positive Acknowledgements (ACKs):** Receivers explicitly confirm receipt of valid segments.
4. **Retransmission Timers (ARQ):** Senders buffer unacknowledged segments and retransmit them if an ACK does not arrive before a Retransmission Timeout (RTO) expires.
5. **Connection Lifecycle Management:** Explicit handshake (`INIT`/`INIT_ACK`) to synchronize initial sequence numbers and connection IDs, and graceful teardown (`FIN`/`ACK`) or abrupt reset (`RST`).

---

## 4. Reliability Algorithms: Stop-and-Wait, Go-Back-N, and Selective Repeat

| Property | Stop-and-Wait ARQ | Go-Back-N (GBN) ARQ | Selective Repeat (SR) ARQ |
| :--- | :--- | :--- | :--- |
| **Send Window ($W_s$)** | $1$ packet | $N$ packets ($N \ge 1$) | $N$ packets ($N \le 2^{k-1}$ for $k$-bit seq) |
| **Receive Window ($W_r$)** | $1$ packet | $1$ packet (in-order only) | $N$ packets (buffers out-of-order) |
| **ACK Semantics** | Individual / alternating | Cumulative (`ack` = next expected) | Individual (per-packet ACK) |
| **On Packet Loss** | Timeout $\rightarrow$ resend 1 packet | Timeout $\rightarrow$ resend from `base` to `next_seq` | Per-packet timer $\rightarrow$ resend only missing packet |
| **Efficiency under High BDP** | Very poor ($\frac{T_{tx}}{T_{tx} + \text{RTT}}$) | High if loss $\approx 0$; degrades sharply with loss | High even under moderate-to-high loss |
| **Buffer Complexity** | $O(1)$ | Sender $O(N)$, Receiver $O(1)$ | Sender $O(N)$, Receiver $O(N)$ |

In high Bandwidth-Delay Product (BDP) paths, Stop-and-Wait leaves the pipe idle for most of each RTT. Go-Back-N pipelines $N$ packets per RTT, but a single lost packet causes up to $N$ packets to be retransmitted. Selective Repeat avoids redundant retransmissions by buffering out-of-order packets at the receiver and retransmitting only lost segments.

---

## 5. Flow Control vs. Congestion Control

Although both regulate the sender's transmission rate, they solve fundamentally different problems (RFC 5681, RFC 9293):
- **Flow Control (`rwnd`):** Protects the *receiver* from buffer overflow. The receiver advertises its available buffer space (`wnd` field in ACK headers). The sender must ensure `packets_in_flight <= rwnd`.
- **Congestion Control (`cwnd`):** Protects the *network* (intermediate routers and links) from congestion collapse. As established by Van Jacobson (1988), a stable network obeys the **conservation of packets** principle: a new packet should not enter the network until an old packet leaves.

Effective send limit is:
$$\text{Effective Window} = \min(\text{configured\_max}, \text{rwnd}, \lfloor\text{cwnd}\rfloor)$$

ProtoForge implements a simplified **TCP Reno-inspired AIMD** congestion controller (RFC 5681):
- **Slow Start:** Initializes `cwnd = 2` (or `1`) packets, `ssthresh = initial_ssthresh`. While `cwnd < ssthresh`, each new ACK increases `cwnd` by `1` (exponential growth per RTT).
- **Congestion Avoidance:** When `cwnd >= ssthresh`, each new ACK increases `cwnd` by $1 / \lfloor\text{cwnd}\rfloor$ (additive increase of ~1 packet per RTT).
- **Loss / Timeout Response:** On RTO expiration, `ssthresh = max(cwnd / 2, 2)` and `cwnd = 1` (multiplicative decrease + slow start recovery).

---

## 6. Round-Trip Time Estimation and Retransmission Timeouts

Fixed RTO values fail on real networks: too short causes spurious retransmissions; too long stalls recovery. Following **Jacobson & Karels (1988)** and **RFC 6298**:
- On the first RTT measurement $R$:
  $$\text{SRTT} = R, \quad \text{RTTVAR} = R / 2$$
- On subsequent measurements $R'$ (excluding retransmitted packets per **Karn's Algorithm** to avoid ambiguity):
  $$\text{RTTVAR} \leftarrow (1 - \beta) \cdot \text{RTTVAR} + \beta \cdot |\text{SRTT} - R'| \quad (\beta = 1/4)$$
  $$\text{SRTT} \leftarrow (1 - \alpha) \cdot \text{SRTT} + \alpha \cdot R' \quad (\alpha = 1/8)$$
- Retransmission Timeout:
  $$\text{RTO} = \text{clamp}(\text{SRTT} + \max(G, 4 \cdot \text{RTTVAR}), \text{RTO}_{\min}, \text{RTO}_{\max})$$
- **Exponential Backoff:** When RTO expires without an ACK, $\text{RTO} \leftarrow \min(2 \cdot \text{RTO}, \text{RTO}_{\max})$.

---

## 7. Modern UDP-Based Transport Protocols (QUIC)

Modern transports such as **QUIC (RFC 9000, RFC 9002)** build reliability, multiplexing, encryption, and congestion control directly in user space over UDP to overcome OS kernel ossification and head-of-line blocking:
- **Explicit Packet Numbers:** QUIC uses monotonically increasing packet numbers (never reused on retransmission), eliminating Karn's algorithm ambiguity.
- **Rich ACK Ranges:** QUIC ACKs carry explicit ACK blocks (similar to Selective Repeat + SACK) and ACK delay fields for accurate RTT estimation.
- **Pluggable User-Space Congestion Control:** Rapid iteration without kernel upgrades.

ProtoForge adopts QUIC's user-space-over-UDP philosophy for rapid experimentation and observability while keeping the wire format simple and transparent for educational analysis.

---

## 8. Ideas Informing ProtoForge

1. **RFC 768:** Stateless UDP datagram socket substrate.
2. **Van Jacobson (1988) & RFC 5681:** Conservation of packets, Slow Start, AIMD Congestion Avoidance.
3. **RFC 6298:** EWMA Smoothed RTT (`SRTT`), RTT variance (`RTTVAR`), RTO clamping, and exponential backoff.
4. **RFC 9293:** Connection state machine, receiver-advertised `rwnd` flow control, cumulative ACKs (GBN).
5. **RFC 9000 / RFC 9002:** User-space transport over UDP, selective loss recovery concepts, and clean separation of transport engine from application/UI.

---

## 9. Verified References

1. **Van Jacobson and Michael J. Karels**, "Congestion Avoidance and Control," *Proceedings of ACM SIGCOMM '88* (and *ACM SIGCOMM Computer Communication Review*, Vol. 18, No. 4, pp. 314–329), August 1988. DOI: `10.1145/52324.52356`.
2. **J. Postel**, "User Datagram Protocol," RFC 768, IETF, August 1980. https://datatracker.ietf.org/doc/html/rfc768
3. **W. Eddy (Ed.)**, "Transmission Control Protocol (TCP)," RFC 9293, IETF, August 2022. https://datatracker.ietf.org/doc/html/rfc9293
4. **M. Allman, V. Paxson, E. Blanton**, "TCP Congestion Control," RFC 5681, IETF, September 2009. https://datatracker.ietf.org/doc/html/rfc5681
5. **V. Paxson, M. Allman, J. Chu, M. Sargent**, "Computing TCP's Retransmission Timer," RFC 6298, IETF, June 2011. https://datatracker.ietf.org/doc/html/rfc6298
6. **J. Iyengar, M. Thomson (Eds.)**, "QUIC: A UDP-Based Multiplexed and Secure Transport," RFC 9000, IETF, May 2021. https://datatracker.ietf.org/doc/html/rfc9000
7. **J. Iyengar, I. Swett (Eds.)**, "QUIC Loss Detection and Congestion Control," RFC 9002, IETF, May 2021. https://datatracker.ietf.org/doc/html/rfc9002
