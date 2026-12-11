/// Simplified TCP Reno-inspired AIMD congestion controller (RFC 5681).
#[derive(Debug, Clone)]
pub struct CongestionController {
    enabled: bool,
    cwnd: f64,
    ssthresh: f64,
    max_window: usize,
}

impl CongestionController {
    #[must_use]
    pub fn new(enabled: bool, configured_window: usize) -> Self {
        let max_w = configured_window.max(1);
        let init_cwnd = if enabled {
            2.0_f64.min(max_w as f64)
        } else {
            max_w as f64
        };
        Self {
            enabled,
            cwnd: init_cwnd,
            ssthresh: (max_w as f64).max(2.0),
            max_window: max_w,
        }
    }

    /// Called when new data is acknowledged.
    pub fn on_ack(&mut self, newly_acked_packets: usize) {
        if !self.enabled || newly_acked_packets == 0 {
            return;
        }
        for _ in 0..newly_acked_packets {
            if self.cwnd < self.ssthresh {
                // Slow Start: exponential growth (+1 per ACKed packet)
                self.cwnd += 1.0;
            } else {
                // Congestion Avoidance: additive increase (+1/cwnd per ACKed packet)
                let denom = self.cwnd.floor().max(1.0);
                self.cwnd += 1.0 / denom;
            }
        }
        self.cwnd = self.cwnd.min(self.max_window as f64);
    }

    /// Called on RTO expiration (multiplicative decrease + slow start recovery).
    pub fn on_timeout(&mut self) {
        if !self.enabled {
            return;
        }
        self.ssthresh = (self.cwnd / 2.0).max(2.0);
        self.cwnd = 1.0;
    }

    /// Effective send window respecting configured cap, congestion window, and receiver `rwnd`.
    #[must_use]
    pub fn effective_window(&self, flow_control_enabled: bool, rwnd: u16) -> usize {
        let cwnd_cap = if self.enabled {
            (self.cwnd.floor() as usize).max(1)
        } else {
            self.max_window
        };
        let base = self.max_window.min(cwnd_cap);
        if flow_control_enabled {
            base.min((rwnd as usize).max(1))
        } else {
            base
        }
    }

    #[must_use]
    pub fn cwnd(&self) -> f64 {
        self.cwnd
    }

    #[must_use]
    pub fn ssthresh(&self) -> f64 {
        self.ssthresh
    }

    #[must_use]
    pub fn is_enabled(&self) -> bool {
        self.enabled
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn slow_start_and_aimd_behavior() {
        let mut cc = CongestionController::new(true, 16);
        assert!((cc.cwnd() - 2.0).abs() < 1e-6);
        // Slow start: 2 ACKs -> cwnd = 4
        cc.on_ack(2);
        assert!((cc.cwnd() - 4.0).abs() < 1e-6);
        // Timeout -> ssthresh = 2, cwnd = 1
        cc.on_timeout();
        assert!((cc.ssthresh() - 2.0).abs() < 1e-6);
        assert!((cc.cwnd() - 1.0).abs() < 1e-6);
        // 1 ACK -> slow start to 2 (now >= ssthresh)
        cc.on_ack(1);
        assert!((cc.cwnd() - 2.0).abs() < 1e-6);
        // 2 ACKs in congestion avoidance -> cwnd ~ 3.0
        cc.on_ack(2);
        assert!((cc.cwnd() - 3.0).abs() < 0.01);
    }

    #[test]
    fn flow_control_caps_effective_window() {
        let cc = CongestionController::new(false, 16);
        assert_eq!(cc.effective_window(true, 5), 5);
        assert_eq!(cc.effective_window(false, 5), 16);
    }
}
