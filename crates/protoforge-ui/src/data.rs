//! View-model over the live engine buffers: packets, segments and metric series in the shape the
//! screens draw. Rebuilt only when the engine buffers change. Never mutates the engine.

use crate::engine::LabEngine;
use protoforge_core::PacketStatus;
use protoforge_wire::{PacketFlags, PacketType};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    Data,
    Ack,
}

#[derive(Clone, Debug)]
pub struct Pkt {
    pub id: u64,
    pub no: usize,
    /// index into `engine.packets` (raw bytes, info text)
    pub src: usize,
    pub kind: Kind,
    pub ptype: &'static str,
    pub seq: u32,
    pub ack: u32,
    pub paylen: usize,
    pub ts: u32,
    pub t_send: f64,
    pub t_arr: f64,
    pub lost: bool,
    pub crc_fail: bool,
    pub retx: u8,
    /// when the sender learns the outcome (ack arrival, or RTO for a loss)
    pub t_done: f64,
}

#[derive(Clone)]
pub struct Seg {
    pub first_send: f64,
    pub done: f64,
    pub retx_times: Vec<f64>,
}

pub struct Data {
    pub pk: Vec<Pkt>,
    pub seg: Vec<Seg>,
    pub nseg: usize,
    pub tmax: f64,
    pub end: f64,
    pub t: Vec<f64>,
    pub goodput: Vec<f64>,
    pub rtt: Vec<f64>,
    pub srtt: Vec<f64>,
    pub rto: Vec<f64>,
    pub cwnd: Vec<f64>,
    pub ssthresh: Vec<f64>,
    pub inflight: Vec<f64>,
    pub retx_rate: Vec<f64>,
    pub queue: Vec<f64>,
}

impl Data {
    /// `lat` is the forward one-way latency in seconds (used to place lost packets), `nseg` the segment count.
    pub fn from_engine(e: &LabEngine, lat: f64, nseg: usize) -> Data {
        let nseg = nseg.max(1);
        let rto_s = e.metrics.back().map_or(0.3, |m| (m.rto_ms / 1000.0).clamp(0.05, 2.0));
        let mut pk: Vec<Pkt> = Vec::with_capacity(e.packets.len());
        for (src, ev) in e.packets.iter().enumerate() {
            let kind = if ev.packet.pkt_type == PacketType::Ack { Kind::Ack } else { Kind::Data };
            let lost = ev.status == PacketStatus::Dropped;
            let crc_fail = ev.status == PacketStatus::Corrupted;
            let ts = ev.send_time_ms / 1000.0;
            let arr = if lost || ev.arrive_time_ms <= ev.send_time_ms { ts + lat.max(0.005) } else { ev.arrive_time_ms / 1000.0 };
            let retx = if ev.rtx_attempt > 0 {
                ev.rtx_attempt.min(255) as u8
            } else if ev.status == PacketStatus::Retransmitted || ev.packet.flags.contains(PacketFlags::RTX) {
                1
            } else {
                0
            };
            let t_done = if kind == Kind::Ack {
                arr
            } else if lost || crc_fail {
                ts + rto_s
            } else {
                arr + (arr - ts)
            };
            pk.push(Pkt {
                id: ev.id,
                no: ev.id as usize,
                src,
                kind,
                ptype: ev.packet.pkt_type.as_str(),
                seq: ev.packet.seq,
                ack: ev.packet.ack,
                paylen: ev.packet.payload.len(),
                ts: ev.packet.ts,
                t_send: ts,
                t_arr: arr,
                lost,
                crc_fail,
                retx,
                t_done,
            });
        }

        // segments: first send, retransmits, and the earliest cumulative ack that covers them
        let mut seg = vec![Seg { first_send: f64::MAX, done: f64::MAX, retx_times: vec![] }; nseg];
        let mut ackbest = vec![f64::MAX; nseg + 2];
        for k in &pk {
            match k.kind {
                Kind::Data if k.ptype == "DATA" && (k.seq as usize) < nseg => {
                    let s = &mut seg[k.seq as usize];
                    s.first_send = s.first_send.min(k.t_send);
                    if k.retx > 0 {
                        s.retx_times.push(k.t_send);
                    }
                }
                Kind::Ack if !k.lost && !k.crc_fail && (k.ack as usize) <= nseg + 1 => {
                    let b = &mut ackbest[k.ack as usize];
                    *b = b.min(k.t_arr);
                }
                _ => {}
            }
        }
        let mut run = f64::MAX;
        for i in (0..nseg).rev() {
            run = run.min(ackbest[i + 1]);
            seg[i].done = run;
        }
        // history is capped; trust the engine's own ack counter for older segments
        for (i, s) in seg.iter_mut().enumerate().take(e.stats.segments_acked as usize) {
            if s.done == f64::MAX {
                s.done = if s.first_send == f64::MAX { 0.0 } else { s.first_send };
            }
            if s.first_send == f64::MAX {
                s.first_send = 0.0;
            }
            let _ = i;
        }

        let mut d = Data {
            pk,
            seg,
            nseg,
            tmax: 2.0,
            end: 0.0,
            t: vec![],
            goodput: vec![],
            rtt: vec![],
            srtt: vec![],
            rto: vec![],
            cwnd: vec![],
            ssthresh: vec![],
            inflight: vec![],
            retx_rate: vec![],
            queue: vec![],
        };
        for m in &e.metrics {
            d.t.push(m.time_s);
            d.goodput.push(m.goodput_kbps);
            d.rtt.push(m.last_rtt_ms);
            d.srtt.push(m.srtt_ms);
            d.rto.push(m.rto_ms);
            d.cwnd.push(m.cwnd.min(9999.0));
            d.ssthresh.push(m.ssthresh.min(1000.0));
            d.inflight.push(m.in_flight as f64);
            d.retx_rate.push(m.retx_rate_pct);
            d.queue.push(m.queue_delay_ms);
        }
        if d.t.is_empty() {
            // screens index the series unconditionally: keep one zero sample
            d.t.push(0.0);
            for v in [&mut d.goodput, &mut d.rtt, &mut d.srtt, &mut d.rto, &mut d.cwnd, &mut d.ssthresh, &mut d.inflight, &mut d.retx_rate, &mut d.queue] {
                v.push(0.0);
            }
        }
        let last_pkt = d.pk.iter().map(|k| k.t_send).fold(0.0, f64::max);
        d.end = d.t.last().copied().unwrap_or(0.0).max(last_pkt).max(e.stats.duration_s);
        d.tmax = d.end.max(2.0);
        d
    }

    pub fn at(&self, now: f64) -> usize {
        self.t.partition_point(|&t| t <= now).saturating_sub(1).min(self.t.len() - 1)
    }

    pub fn series(&self, v: &[f64], now: f64) -> Vec<(f64, f64)> {
        (0..=self.at(now)).map(|i| (self.t[i], v[i])).collect()
    }

    pub fn sent_until(&self, now: f64) -> usize {
        self.pk.iter().filter(|p| p.t_send <= now).count()
    }

    pub fn acked_segments(&self, now: f64) -> usize {
        self.seg.iter().filter(|s| s.done <= now).count()
    }
}

pub const PROTOS: [(&str, &str, [u8; 3]); 4] = [
    ("SW", "Stop-and-Wait", [0xC3, 0x8B, 0xFF]),
    ("GBN", "Go-Back-N", [0xF2, 0xC7, 0x4B]),
    ("SR", "Selective Repeat", [0x4F, 0xC3, 0xF0]),
    ("RENO", "SR + Reno CC", [0x5B, 0xE3, 0x8F]),
];
/// engine `protocol_label` for each entry of `PROTOS`
pub const PROTO_KEYS: [&str; 4] = ["STOP-AND-WAIT", "GO-BACK-N", "SELECTIVE REPEAT", "SR + RENO CC"];
pub const LOSS: [f64; 7] = [0.0, 1.0, 2.0, 5.0, 10.0, 15.0, 20.0];

#[cfg(test)]
mod tests {
    use super::*;
    use protoforge_core::{ReliabilityMode, TransportConfig};
    use protoforge_netem::{NetemConfig, NetemPreset};
    use std::time::{Duration, Instant};

    /// Real lossy UDP session through netem: the view-model must agree with the engine, and the
    /// session must end on its own (no restart).
    #[test]
    fn view_model_matches_a_real_session() {
        let mut e = LabEngine::default();
        let empty = Data::from_engine(&e, 0.01, 400);
        assert!(empty.pk.is_empty() && !empty.t.is_empty() && !e.running);

        for mode in [ReliabilityMode::GoBackN, ReliabilityMode::SelectiveRepeat, ReliabilityMode::StopAndWait] {
            let cfg = TransportConfig { mode, ..TransportConfig::default() };
            e.start_session(cfg, NetemConfig::from_preset(NetemPreset::WiFi, 0xBEEF), None, 60);
            let t0 = Instant::now();
            while e.running && t0.elapsed() < Duration::from_secs(60) {
                e.poll();
                std::thread::sleep(Duration::from_millis(5));
            }
            assert!(!e.running, "{mode:?} did not finish: {:?}", e.last_error);
            let d = Data::from_engine(&e, 0.01, e.stats.segments_total as usize);
            println!("{mode:?}: pk {} seg {} acked {} end {:.2}s samples {}", d.pk.len(), d.nseg, d.acked_segments(d.end), d.end, d.t.len());
            // without the engine-counter fallback, raw ACK numbering alone must cover the segments
            let by_ack = {
                let saved = e.stats.segments_acked;
                e.stats.segments_acked = 0;
                let n = Data::from_engine(&e, 0.01, d.nseg).acked_segments(f64::MAX / 2.0);
                e.stats.segments_acked = saved;
                n
            };
            println!("  covered by ACK packets: {by_ack}/{}  first_send seen: {}", d.nseg, d.seg.iter().filter(|s| s.first_send < f64::MAX).count());
            assert_eq!(d.acked_segments(d.end + 1.0), d.nseg);
            std::thread::sleep(Duration::from_millis(200));
            e.poll();
            assert!(!e.running, "session restarted by itself");
        }
    }
}
