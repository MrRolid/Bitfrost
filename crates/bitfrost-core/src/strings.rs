//! Rate limiting and de-duplication of decoded strings (SPEC 5.4 point 6):
//! the same string at most once per window, and a global token bucket.

use std::collections::HashMap;

pub struct StringGate {
    window_ns: u64,
    last_seen: HashMap<u64, u64>,
    tokens: f64,
    rate_per_s: f64,
    burst: f64,
    last_ts: u64,
}

impl StringGate {
    /// `window_ns`: de-duplication window (SPEC: 10 s). `rate_per_s`:
    /// sustained strings per second, `burst`: bucket size.
    pub fn new(window_ns: u64, rate_per_s: f64, burst: f64) -> Self {
        StringGate {
            window_ns,
            last_seen: HashMap::new(),
            tokens: burst,
            rate_per_s,
            burst,
            last_ts: 0,
        }
    }

    /// Returns true if the string may pass at time `ts_ns`.
    pub fn admit(&mut self, ts_ns: u64, text: &str) -> bool {
        if ts_ns > self.last_ts {
            let dt = (ts_ns - self.last_ts) as f64 * 1e-9;
            self.tokens = (self.tokens + dt * self.rate_per_s).min(self.burst);
            self.last_ts = ts_ns;
        }
        let h = fnv1a(text.as_bytes());
        if let Some(&t) = self.last_seen.get(&h)
            && ts_ns.saturating_sub(t) < self.window_ns
        {
            return false;
        }
        if self.tokens < 1.0 {
            return false;
        }
        self.tokens -= 1.0;
        self.last_seen.insert(h, ts_ns);
        if self.last_seen.len() > 8192 {
            let w = self.window_ns;
            self.last_seen.retain(|_, t| ts_ns.saturating_sub(*t) < w);
        }
        true
    }
}

/// 64-bit FNV-1a.
pub fn fnv1a(data: &[u8]) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for &b in data {
        h ^= b as u64;
        h = h.wrapping_mul(0x0100_0000_01b3);
    }
    h
}

#[cfg(test)]
mod tests {
    use super::*;

    const S: u64 = 1_000_000_000;

    #[test]
    fn dedup_within_window() {
        let mut g = StringGate::new(10 * S, 100.0, 100.0);
        assert!(g.admit(S, "example.com"));
        assert!(!g.admit(2 * S, "example.com"));
        assert!(g.admit(2 * S, "other.org"));
        assert!(g.admit(12 * S, "example.com"));
    }

    #[test]
    fn rate_limit() {
        let mut g = StringGate::new(10 * S, 1.0, 3.0);
        let passed = (0..10).filter(|i| g.admit(S, &format!("n{i}"))).count();
        assert_eq!(passed, 3);
        assert!(g.admit(2 * S, "late"));
    }
}
