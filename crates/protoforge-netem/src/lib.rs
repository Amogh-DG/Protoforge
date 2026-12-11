//! Bidirectional user-space UDP network impairment relay (`protoforge-netem`).
//!
//! Sits between a ProtoForge sender and receiver, manipulating real UDP datagrams
//! according to configurable forward (sender -> receiver) and reverse (receiver -> sender)
//! channel impairments with seeded reproducibility.

use rand::rngs::SmallRng;
use rand::{Rng, SeedableRng};
use serde::{Deserialize, Serialize};
use std::net::SocketAddr;
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};
use thiserror::Error;
use tokio::net::UdpSocket;
use tokio::sync::{mpsc, RwLock};

#[derive(Debug, Error)]
pub enum NetemError {
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),
}

/// Predefined network impairment profiles.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum NetemPreset {
    Ideal,
    Lan,
    WiFi,
    Lte4G,
    Satellite,
    Congested,
    SevereLoss,
    Chaos,
    Custom,
}

impl NetemPreset {
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Ideal => "IDEAL",
            Self::Lan => "LAN",
            Self::WiFi => "WI-FI",
            Self::Lte4G => "4G LTE",
            Self::Satellite => "SATELLITE",
            Self::Congested => "CONGESTED",
            Self::SevereLoss => "SEVERE LOSS",
            Self::Chaos => "CHAOS",
            Self::Custom => "CUSTOM",
        }
    }
}

/// Impairment parameters for a single direction (forward or reverse).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DirectionImpairment {
    /// Packet drop probability in percent (`0.0..=100.0`).
    pub loss_pct: f64,
    /// Fixed one-way propagation delay in milliseconds.
    pub latency_ms: f64,
    /// Uniform random jitter `[-jitter_ms, +jitter_ms]` in milliseconds.
    pub jitter_ms: f64,
    /// Bit-corruption probability in percent (`0.0..=100.0`).
    pub corruption_pct: f64,
    /// Packet duplication probability in percent (`0.0..=100.0`).
    pub duplication_pct: f64,
    /// Packet reordering probability in percent (`0.0..=100.0`).
    pub reordering_pct: f64,
    /// Bandwidth limit in kbps (`0.0` = unlimited).
    pub bandwidth_kbps: f64,
    /// Bounded queue capacity in packets (tail-drop when exceeded).
    pub queue_capacity: usize,
}

impl Default for DirectionImpairment {
    fn default() -> Self {
        Self {
            loss_pct: 0.0,
            latency_ms: 0.0,
            jitter_ms: 0.0,
            corruption_pct: 0.0,
            duplication_pct: 0.0,
            reordering_pct: 0.0,
            bandwidth_kbps: 0.0,
            queue_capacity: 256,
        }
    }
}

/// Complete bidirectional network impairment configuration.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NetemConfig {
    pub preset: NetemPreset,
    pub forward: DirectionImpairment,
    pub reverse: DirectionImpairment,
    pub seed: u64,
}

impl Default for NetemConfig {
    fn default() -> Self {
        Self::from_preset(NetemPreset::Ideal, 0xBEEF)
    }
}

impl NetemConfig {
    #[must_use]
    pub fn from_preset(preset: NetemPreset, seed: u64) -> Self {
        let dir = match preset {
            NetemPreset::Ideal => DirectionImpairment::default(),
            NetemPreset::Lan => DirectionImpairment {
                loss_pct: 0.0,
                latency_ms: 1.0,
                jitter_ms: 0.5,
                corruption_pct: 0.0,
                duplication_pct: 0.0,
                reordering_pct: 0.0,
                bandwidth_kbps: 100_000.0,
                queue_capacity: 512,
            },
            NetemPreset::WiFi => DirectionImpairment {
                loss_pct: 5.0,
                latency_ms: 40.0,
                jitter_ms: 6.0,
                corruption_pct: 1.5,
                duplication_pct: 1.0,
                reordering_pct: 2.0,
                bandwidth_kbps: 2000.0,
                queue_capacity: 128,
            },
            NetemPreset::Lte4G => DirectionImpairment {
                loss_pct: 2.0,
                latency_ms: 35.0,
                jitter_ms: 12.0,
                corruption_pct: 0.5,
                duplication_pct: 1.0,
                reordering_pct: 3.0,
                bandwidth_kbps: 5000.0,
                queue_capacity: 128,
            },
            NetemPreset::Satellite => DirectionImpairment {
                loss_pct: 1.0,
                latency_ms: 250.0,
                jitter_ms: 15.0,
                corruption_pct: 0.2,
                duplication_pct: 0.0,
                reordering_pct: 1.0,
                bandwidth_kbps: 1500.0,
                queue_capacity: 256,
            },
            NetemPreset::Congested => DirectionImpairment {
                loss_pct: 8.0,
                latency_ms: 60.0,
                jitter_ms: 25.0,
                corruption_pct: 0.5,
                duplication_pct: 2.0,
                reordering_pct: 5.0,
                bandwidth_kbps: 500.0,
                queue_capacity: 16,
            },
            NetemPreset::SevereLoss => DirectionImpairment {
                loss_pct: 20.0,
                latency_ms: 40.0,
                jitter_ms: 10.0,
                corruption_pct: 2.0,
                duplication_pct: 2.0,
                reordering_pct: 5.0,
                bandwidth_kbps: 2000.0,
                queue_capacity: 128,
            },
            NetemPreset::Chaos => DirectionImpairment {
                loss_pct: 15.0,
                latency_ms: 80.0,
                jitter_ms: 40.0,
                corruption_pct: 5.0,
                duplication_pct: 5.0,
                reordering_pct: 15.0,
                bandwidth_kbps: 1000.0,
                queue_capacity: 32,
            },
            NetemPreset::Custom => DirectionImpairment::default(),
        };

        // Reverse (ACK) path defaults to symmetric latency/loss unless customized
        let rev = DirectionImpairment {
            corruption_pct: dir.corruption_pct * 0.5,
            duplication_pct: dir.duplication_pct * 0.5,
            reordering_pct: dir.reordering_pct * 0.5,
            ..dir.clone()
        };

        Self {
            preset,
            forward: dir,
            reverse: rev,
            seed,
        }
    }
}

/// Live counters maintained by the impairment relay.
#[derive(Debug, Default)]
pub struct NetemCounters {
    pub fwd_received: AtomicU64,
    pub fwd_forwarded: AtomicU64,
    pub fwd_dropped: AtomicU64,
    pub fwd_corrupted: AtomicU64,
    pub fwd_duplicated: AtomicU64,
    pub fwd_reordered: AtomicU64,
    pub rev_received: AtomicU64,
    pub rev_forwarded: AtomicU64,
    pub rev_dropped: AtomicU64,
    pub rev_corrupted: AtomicU64,
    pub queue_depth: AtomicUsize,
}

/// Snapshot of relay counters for UI/CLI reporting.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct NetemStatsSnapshot {
    pub fwd_received: u64,
    pub fwd_forwarded: u64,
    pub fwd_dropped: u64,
    pub fwd_corrupted: u64,
    pub fwd_duplicated: u64,
    pub fwd_reordered: u64,
    pub rev_received: u64,
    pub rev_forwarded: u64,
    pub rev_dropped: u64,
    pub rev_corrupted: u64,
    pub queue_depth: usize,
}

impl NetemCounters {
    #[must_use]
    pub fn snapshot(&self) -> NetemStatsSnapshot {
        NetemStatsSnapshot {
            fwd_received: self.fwd_received.load(Ordering::Relaxed),
            fwd_forwarded: self.fwd_forwarded.load(Ordering::Relaxed),
            fwd_dropped: self.fwd_dropped.load(Ordering::Relaxed),
            fwd_corrupted: self.fwd_corrupted.load(Ordering::Relaxed),
            fwd_duplicated: self.fwd_duplicated.load(Ordering::Relaxed),
            fwd_reordered: self.fwd_reordered.load(Ordering::Relaxed),
            rev_received: self.rev_received.load(Ordering::Relaxed),
            rev_forwarded: self.rev_forwarded.load(Ordering::Relaxed),
            rev_dropped: self.rev_dropped.load(Ordering::Relaxed),
            rev_corrupted: self.rev_corrupted.load(Ordering::Relaxed),
            queue_depth: self.queue_depth.load(Ordering::Relaxed),
        }
    }
}

/// Action taken by the relay on a packet (for optional telemetry/visualization).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum RelayAction {
    Forwarded {
        is_forward: bool,
        delay_ms: f64,
        reordered: bool,
    },
    Dropped {
        is_forward: bool,
        queue_overflow: bool,
    },
    Corrupted {
        is_forward: bool,
    },
    Duplicated {
        is_forward: bool,
    },
}

/// Shared handle to update relay impairment settings live from the GUI.
#[derive(Clone)]
pub struct NetemHandle {
    pub config: Arc<RwLock<NetemConfig>>,
    pub counters: Arc<NetemCounters>,
    pub stop: Arc<AtomicBool>,
}

impl NetemHandle {
    #[must_use]
    pub fn new(config: NetemConfig) -> Self {
        Self {
            config: Arc::new(RwLock::new(config)),
            counters: Arc::new(NetemCounters::default()),
            stop: Arc::new(AtomicBool::new(false)),
        }
    }

    pub fn shutdown(&self) {
        self.stop.store(true, Ordering::SeqCst);
    }
}

struct ScheduledDatagram {
    deliver_at: Instant,
    target: SocketAddr,
    payload: Vec<u8>,
    is_forward: bool,
}

/// Runs the bidirectional UDP impairment relay.
///
/// Packets arriving from any address other than `receiver_addr` are treated as
/// forward-path (`Sender -> Receiver`) and forwarded to `receiver_addr`.
/// Packets arriving from `receiver_addr` are treated as reverse-path (`Receiver -> Sender`)
/// and forwarded back to the most recent sender address.
pub async fn run_relay(
    listen_socket: Arc<UdpSocket>,
    receiver_addr: SocketAddr,
    handle: NetemHandle,
    action_tx: Option<mpsc::Sender<RelayAction>>,
) -> Result<(), NetemError> {
    let seed = handle.config.read().await.seed;
    let mut rng = SmallRng::seed_from_u64(seed);
    let mut last_sender: Option<SocketAddr> = None;
    let mut recv_buf = vec![0u8; 2048];

    // Rate-limiting / serialization state (tracks next available wire departure time)
    let mut fwd_next_tx = Instant::now();
    let mut rev_next_tx = Instant::now();

    let (tx_queue, mut rx_queue) = mpsc::channel::<ScheduledDatagram>(1024);
    let send_sock = Arc::clone(&listen_socket);
    let counters_tx = Arc::clone(&handle.counters);
    let stop_tx = Arc::clone(&handle.stop);

    // Background dispatcher task that sleeps until each datagram's scheduled time
    let dispatcher = tokio::spawn(async move {
        while let Some(item) = rx_queue.recv().await {
            if stop_tx.load(Ordering::Relaxed) {
                break;
            }
            let now = Instant::now();
            if item.deliver_at > now {
                tokio::time::sleep_until(tokio::time::Instant::from_std(item.deliver_at)).await;
            }
            let _ = send_sock.send_to(&item.payload, item.target).await;
            counters_tx.queue_depth.fetch_sub(1, Ordering::Relaxed);
            if item.is_forward {
                counters_tx.fwd_forwarded.fetch_add(1, Ordering::Relaxed);
            } else {
                counters_tx.rev_forwarded.fetch_add(1, Ordering::Relaxed);
            }
        }
    });

    while !handle.stop.load(Ordering::Relaxed) {
        let recv_res = tokio::time::timeout(
            Duration::from_millis(50),
            listen_socket.recv_from(&mut recv_buf),
        )
        .await;

        let (n, src) = match recv_res {
            Ok(Ok(pair)) => pair,
            Ok(Err(e)) if e.kind() == std::io::ErrorKind::ConnectionReset => continue,
            Ok(Err(e)) => return Err(NetemError::Io(e)),
            Err(_) => continue,
        };

        let is_forward = src != receiver_addr;
        let target = if is_forward {
            last_sender = Some(src);
            handle.counters.fwd_received.fetch_add(1, Ordering::Relaxed);
            receiver_addr
        } else {
            handle.counters.rev_received.fetch_add(1, Ordering::Relaxed);
            match last_sender {
                Some(s) => s,
                None => continue,
            }
        };

        let cfg_guard = handle.config.read().await;
        let imp = if is_forward {
            cfg_guard.forward.clone()
        } else {
            cfg_guard.reverse.clone()
        };
        drop(cfg_guard);

        // 1. Bounded queue check
        let cur_depth = handle.counters.queue_depth.load(Ordering::Relaxed);
        if cur_depth >= imp.queue_capacity.max(1) {
            if is_forward {
                handle.counters.fwd_dropped.fetch_add(1, Ordering::Relaxed);
            } else {
                handle.counters.rev_dropped.fetch_add(1, Ordering::Relaxed);
            }
            if let Some(ref atx) = action_tx {
                let _ = atx.try_send(RelayAction::Dropped {
                    is_forward,
                    queue_overflow: true,
                });
            }
            continue;
        }

        // 2. Packet loss check
        let loss_p = (imp.loss_pct / 100.0).clamp(0.0, 1.0);
        if loss_p > 0.0 && rng.gen_bool(loss_p) {
            if is_forward {
                handle.counters.fwd_dropped.fetch_add(1, Ordering::Relaxed);
            } else {
                handle.counters.rev_dropped.fetch_add(1, Ordering::Relaxed);
            }
            if let Some(ref atx) = action_tx {
                let _ = atx.try_send(RelayAction::Dropped {
                    is_forward,
                    queue_overflow: false,
                });
            }
            continue;
        }

        let mut data = recv_buf[..n].to_vec();

        // 3. Bit corruption check
        let corrupt_p = (imp.corruption_pct / 100.0).clamp(0.0, 1.0);
        if corrupt_p > 0.0 && !data.is_empty() && rng.gen_bool(corrupt_p) {
            let idx = rng.gen_range(0..data.len());
            data[idx] ^= 0x01;
            if is_forward {
                handle
                    .counters
                    .fwd_corrupted
                    .fetch_add(1, Ordering::Relaxed);
            } else {
                handle
                    .counters
                    .rev_corrupted
                    .fetch_add(1, Ordering::Relaxed);
            }
            if let Some(ref atx) = action_tx {
                let _ = atx.try_send(RelayAction::Corrupted { is_forward });
            }
        }

        // 4. Latency + Jitter + Bandwidth serialization + Reordering
        let now = Instant::now();
        let jitter = if imp.jitter_ms > 0.0 {
            rng.gen_range(-imp.jitter_ms..=imp.jitter_ms)
        } else {
            0.0
        };
        let reorder_p = (imp.reordering_pct / 100.0).clamp(0.0, 1.0);
        let reordered = reorder_p > 0.0 && rng.gen_bool(reorder_p);
        let reorder_extra = if reordered {
            if is_forward {
                handle
                    .counters
                    .fwd_reordered
                    .fetch_add(1, Ordering::Relaxed);
            }
            rng.gen_range(15.0..=45.0)
        } else {
            0.0
        };

        // Bandwidth token-bucket / serialization pacing
        let bw_delay_ms = if imp.bandwidth_kbps > 0.0 {
            let bits = (data.len() as f64) * 8.0;
            let ser_ms = bits / imp.bandwidth_kbps;
            let next_tx = if is_forward {
                &mut fwd_next_tx
            } else {
                &mut rev_next_tx
            };
            let start = (*next_tx).max(now);
            let finish = start + Duration::from_secs_f64(ser_ms / 1000.0);
            *next_tx = finish;
            finish.duration_since(now).as_secs_f64() * 1000.0
        } else {
            0.0
        };

        let total_delay_ms = (imp.latency_ms + jitter + bw_delay_ms + reorder_extra).max(0.0);
        let deliver_at = now + Duration::from_secs_f64(total_delay_ms / 1000.0);

        handle.counters.queue_depth.fetch_add(1, Ordering::Relaxed);
        if tx_queue
            .try_send(ScheduledDatagram {
                deliver_at,
                target,
                payload: data.clone(),
                is_forward,
            })
            .is_err()
        {
            handle.counters.queue_depth.fetch_sub(1, Ordering::Relaxed);
        } else if let Some(ref atx) = action_tx {
            let _ = atx.try_send(RelayAction::Forwarded {
                is_forward,
                delay_ms: total_delay_ms,
                reordered,
            });
        }

        // 5. Duplication check
        let dup_p = (imp.duplication_pct / 100.0).clamp(0.0, 1.0);
        if dup_p > 0.0 && rng.gen_bool(dup_p) {
            if is_forward {
                handle
                    .counters
                    .fwd_duplicated
                    .fetch_add(1, Ordering::Relaxed);
            }
            handle.counters.queue_depth.fetch_add(1, Ordering::Relaxed);
            if tx_queue
                .try_send(ScheduledDatagram {
                    deliver_at: deliver_at + Duration::from_millis(4),
                    target,
                    payload: data,
                    is_forward,
                })
                .is_err()
            {
                handle.counters.queue_depth.fetch_sub(1, Ordering::Relaxed);
            } else if let Some(ref atx) = action_tx {
                let _ = atx.try_send(RelayAction::Duplicated { is_forward });
            }
        }
    }

    drop(tx_queue);
    let _ = dispatcher.await;
    Ok(())
}
