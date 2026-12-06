//! Honest sampling (SCENES 0.1/5): when there are more packets than can be
//! drawn, draw deterministically every N-th one and show "1:N" in the HUD.
//! N follows the measured rate (packets per second of the category) so that
//! roughly `budget` items per second are drawn; it never invents extra ones.
//! Shared by the scenes (shapes, comets) and the sound (notes).

/// Readable steps for N.
const NICE: [u32; 22] = [
    1, 2, 3, 4, 5, 6, 8, 10, 12, 15, 20, 25, 30, 40, 50, 60, 80, 100, 150, 200, 300, 500,
];

#[derive(Clone, Debug)]
pub struct Sampler {
    /// Items per second the scene can show.
    budget: f32,
    n: u32,
    k: u32,
    window_start: f64,
    window_count: u32,
    /// Items seen / drawn in total (statistics, tests).
    pub seen: u64,
    pub drawn: u64,
}

/// The smallest readable N (1, 2, 3, 4, 5, 6, 8, 10 …) that is at least `x`.
pub fn nice_at_least(x: f32) -> u32 {
    for &v in &NICE {
        if v as f32 >= x {
            return v;
        }
    }
    // Beyond the table: round up to a multiple of 100.
    ((x / 100.0).ceil() * 100.0) as u32
}

impl Sampler {
    pub fn new(budget: f32) -> Sampler {
        Sampler {
            budget: budget.max(0.1),
            n: 1,
            k: 0,
            window_start: f64::NEG_INFINITY,
            window_count: 0,
            seen: 0,
            drawn: 0,
        }
    }

    /// Current ratio 1:N.
    pub fn n(&self) -> u32 {
        self.n
    }

    fn set_n(&mut self, n: u32) {
        if n != self.n {
            self.n = n;
            self.k = 0;
        }
    }

    /// One eligible item at time `now`; true = draw it.
    pub fn take(&mut self, now: f64) -> bool {
        if now - self.window_start >= 1.0 || now < self.window_start {
            // New one-second window: N from the rate of the last one.
            if self.window_start.is_finite() && now - self.window_start < 2.0 {
                let rate = self.window_count as f32 / (now - self.window_start).max(1e-3) as f32;
                self.set_n(nice_at_least(rate / self.budget));
            } else {
                self.set_n(1);
            }
            self.window_start = now;
            self.window_count = 0;
        }
        self.window_count += 1;
        // A burst inside the window raises N right away (never lowers it).
        let need = nice_at_least(self.window_count as f32 / (self.budget * 1.5));
        if need > self.n {
            self.set_n(need);
        }
        self.seen += 1;
        let take = self.k.is_multiple_of(self.n);
        self.k = self.k.wrapping_add(1);
        if take {
            self.drawn += 1;
        }
        take
    }

    /// Called once per frame: an idle category falls back to 1:1.
    pub fn idle(&mut self, now: f64) {
        if now - self.window_start >= 2.0 {
            self.set_n(1);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_nth_and_ratio_follows_the_rate() {
        let mut s = Sampler::new(10.0);
        // 5 per second: all drawn.
        for i in 0..50 {
            assert!(s.take(i as f64 * 0.2));
        }
        assert_eq!(s.n(), 1);
        // 200 per second: about 20 drawn per second, evenly spaced.
        let mut drawn = Vec::new();
        for i in 0..2000 {
            let t = 10.0 + i as f64 * 0.005;
            if s.take(t) {
                drawn.push(i);
            }
        }
        assert!(s.n() >= 10 && s.n() <= 25, "n {}", s.n());
        let per_s = drawn.len() as f32 / 10.0;
        assert!(per_s > 5.0 && per_s < 25.0, "{per_s}");
        // Same input, same choice.
        let mut a = Sampler::new(10.0);
        let mut b = Sampler::new(10.0);
        for i in 0..5000 {
            let t = i as f64 * 0.003;
            assert_eq!(a.take(t), b.take(t));
        }
        s.idle(100.0);
        assert_eq!(s.n(), 1);
    }
}
