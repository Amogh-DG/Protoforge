/// RFC 6298 / Jacobson-Karels Round-Trip Time (RTT) and Retransmission Timeout (RTO) estimator.
#[derive(Debug, Clone)]
pub struct RttEstimator {
    srtt_ms: Option<f64>,
    rttvar_ms: f64,
    rto_ms: f64,
    min_rto_ms: f64,
    max_rto_ms: f64,
    last_rtt_ms: f64,
    backoff_count: u32,
}

impl RttEstimator {
    #[must_use]
    pub fn new(initial_rto_ms: u64, min_rto_ms: u64, max_rto_ms: u64) -> Self {
        let min_f = min_rto_ms.max(10) as f64;
        let max_f = max_rto_ms.max(min_rto_ms) as f64;
        let init_f = (initial_rto_ms as f64).clamp(min_f, max_f);
        Self {
            srtt_ms: None,
            rttvar_ms: init_f / 2.0,
            rto_ms: init_f,
            min_rto_ms: min_f,
            max_rto_ms: max_f,
            last_rtt_ms: 0.0,
            backoff_count: 0,
        }
    }

    /// Updates SRTT, RTTVAR, and RTO using an RTT sample in milliseconds.
    ///
    /// Callers MUST NOT pass samples from retransmitted packets (Karn's algorithm).
    pub fn update(&mut self, rtt_ms: f64) {
        let sample = rtt_ms.max(0.1);
        self.last_rtt_ms = sample;
        self.backoff_count = 0;

        match self.srtt_ms {
            None => {
                // RFC 6298 Section 2.2: first measurement
                self.srtt_ms = Some(sample);
                self.rttvar_ms = sample / 2.0;
            }
            Some(srtt) => {
                // RFC 6298 Section 2.3: alpha = 1/8, beta = 1/4
                const ALPHA: f64 = 0.125;
                const BETA: f64 = 0.25;
                let diff = (srtt - sample).abs();
                self.rttvar_ms = (1.0 - BETA) * self.rttvar_ms + BETA * diff;
                self.srtt_ms = Some((1.0 - ALPHA) * srtt + ALPHA * sample);
            }
        }

        let srtt = self.srtt_ms.unwrap_or(sample);
        // Clock granularity G = 10ms minimum term
        let raw_rto = srtt + (4.0 * self.rttvar_ms).max(10.0);
        self.rto_ms = raw_rto.clamp(self.min_rto_ms, self.max_rto_ms);
    }

    /// Exponential backoff on RTO expiration (RFC 6298 Section 5.5).
    pub fn backoff(&mut self) {
        self.backoff_count = self.backoff_count.saturating_add(1);
        self.rto_ms = (self.rto_ms * 2.0).clamp(self.min_rto_ms, self.max_rto_ms);
    }

    #[must_use]
    pub fn rto_ms(&self) -> u64 {
        self.rto_ms.round() as u64
    }

    #[must_use]
    pub fn rto_f64(&self) -> f64 {
        self.rto_ms
    }

    #[must_use]
    pub fn srtt_ms(&self) -> f64 {
        self.srtt_ms.unwrap_or(0.0)
    }

    #[must_use]
    pub fn rttvar_ms(&self) -> f64 {
        self.rttvar_ms
    }

    #[must_use]
    pub fn last_rtt_ms(&self) -> f64 {
        self.last_rtt_ms
    }

    #[must_use]
    pub fn backoff_count(&self) -> u32 {
        self.backoff_count
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rfc6298_initial_and_subsequent_updates() {
        let mut rtt = RttEstimator::new(250, 50, 4000);
        assert_eq!(rtt.rto_ms(), 250);
        rtt.update(80.0);
        assert!((rtt.srtt_ms() - 80.0).abs() < 1e-6);
        assert!((rtt.rttvar_ms() - 40.0).abs() < 1e-6);
        // RTO = 80 + 4*40 = 240
        assert_eq!(rtt.rto_ms(), 240);

        rtt.update(88.0);
        assert!(rtt.srtt_ms() > 80.0 && rtt.srtt_ms() < 88.0);
    }

    #[test]
    fn exponential_backoff_clamps_to_max() {
        let mut rtt = RttEstimator::new(200, 50, 1000);
        rtt.backoff();
        assert_eq!(rtt.rto_ms(), 400);
        rtt.backoff();
        assert_eq!(rtt.rto_ms(), 800);
        rtt.backoff();
        assert_eq!(rtt.rto_ms(), 1000);
    }
}
