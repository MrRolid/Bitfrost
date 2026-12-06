//! DSP building blocks (SPEC 4): noise, one-pole filters, ADSR, a light
//! reverb and the output limiter. Everything is allocated in `new()`; the
//! per-sample methods never allocate, lock or panic.

use std::f32::consts::TAU;

/// xorshift32 – white noise and cheap randomness on the audio thread.
#[derive(Clone, Copy, Debug)]
pub struct Noise(u32);

impl Noise {
    pub fn new(seed: u32) -> Noise {
        Noise(seed | 1)
    }

    #[inline]
    pub fn next_u32(&mut self) -> u32 {
        let mut x = self.0;
        x ^= x << 13;
        x ^= x >> 17;
        x ^= x << 5;
        self.0 = x;
        x
    }

    /// Uniform in [-1, 1).
    #[inline]
    pub fn white(&mut self) -> f32 {
        (self.next_u32() >> 8) as f32 * (2.0 / 16_777_216.0) - 1.0
    }

    /// Uniform in [0, 1).
    #[inline]
    pub fn unit(&mut self) -> f32 {
        (self.next_u32() >> 8) as f32 * (1.0 / 16_777_216.0)
    }
}

/// Coefficient of a one-pole smoother with time constant `tau` seconds.
#[inline]
pub fn coef(tau: f32, sr: f32) -> f32 {
    if tau <= 0.0 {
        0.0
    } else {
        (-1.0 / (tau * sr)).exp()
    }
}

/// One-pole low-pass (6 dB/oct). `set(cutoff)` is cheap enough per block.
#[derive(Clone, Copy, Debug, Default)]
pub struct OnePole {
    a: f32,
    z: f32,
}

impl OnePole {
    pub fn new(cutoff: f32, sr: f32) -> OnePole {
        let mut f = OnePole::default();
        f.set(cutoff, sr);
        f
    }

    #[inline]
    pub fn set(&mut self, cutoff: f32, sr: f32) {
        let c = cutoff.clamp(10.0, sr * 0.45);
        self.a = (-TAU * c / sr).exp();
    }

    #[inline]
    pub fn lp(&mut self, x: f32) -> f32 {
        self.z = x + self.a * (self.z - x);
        self.z
    }

    /// High-pass as input minus low-pass.
    #[inline]
    pub fn hp(&mut self, x: f32) -> f32 {
        x - self.lp(x)
    }

    pub fn reset(&mut self) {
        self.z = 0.0;
    }
}

/// Envelope stages.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Stage {
    #[default]
    Idle,
    Attack,
    Decay,
    Release,
}

/// Shortest attack and release (seconds). Every level change of an
/// envelope is at most `1 / (MIN_EDGE * sr)` per sample, so notes start and
/// end without clicks.
pub const MIN_EDGE: f32 = 0.0015;

/// ADSR: linear attack, exponential decay to the sustain level, exponential
/// release. `gate` counts samples until the release starts (percussive
/// sounds use sustain 0 and a long gate). The note ends once the release is
/// below -80 dB; the remaining step is inaudible.
#[derive(Clone, Copy, Debug, Default)]
pub struct Adsr {
    pub stage: Stage,
    pub level: f32,
    att_step: f32,
    dec: f32,
    sus: f32,
    rel: f32,
    gate: u32,
}

pub const ENV_FLOOR: f32 = 1e-4;

impl Adsr {
    pub fn start(
        &mut self,
        sr: f32,
        attack: f32,
        decay: f32,
        sustain: f32,
        release: f32,
        gate_s: f32,
    ) {
        self.stage = Stage::Attack;
        // Retrigger from the current level keeps the curve continuous.
        self.att_step = 1.0 / (attack.max(MIN_EDGE) * sr);
        self.dec = coef(decay.max(MIN_EDGE), sr);
        self.sus = sustain.clamp(0.0, 1.0);
        self.rel = coef(release.max(MIN_EDGE), sr);
        self.gate = (gate_s.max(0.0) * sr) as u32;
    }

    /// Start the release now (voice stealing, note off).
    pub fn release(&mut self, sr: f32, release: f32) {
        if self.stage != Stage::Idle {
            self.stage = Stage::Release;
            self.rel = coef(release.max(MIN_EDGE), sr);
        }
    }

    #[inline]
    pub fn advance(&mut self) -> f32 {
        match self.stage {
            Stage::Idle => {}
            Stage::Attack => {
                self.level += self.att_step;
                if self.level >= 1.0 {
                    self.level = 1.0;
                    self.stage = Stage::Decay;
                }
                self.tick_gate();
            }
            Stage::Decay => {
                self.level = self.sus + (self.level - self.sus) * self.dec;
                self.tick_gate();
                if self.sus == 0.0 && self.level < ENV_FLOOR {
                    self.stage = Stage::Idle;
                    self.level = 0.0;
                }
            }
            Stage::Release => {
                self.level *= self.rel;
                if self.level < ENV_FLOOR {
                    self.stage = Stage::Idle;
                    self.level = 0.0;
                }
            }
        }
        self.level
    }

    #[inline]
    fn tick_gate(&mut self) {
        if self.gate == 0 {
            self.stage = Stage::Release;
        } else {
            self.gate -= 1;
        }
    }

    pub fn active(&self) -> bool {
        self.stage != Stage::Idle
    }
}

/// Feedback comb with a one-pole damper (Freeverb style).
struct Comb {
    buf: Vec<f32>,
    pos: usize,
    store: f32,
}

impl Comb {
    fn new(len: usize) -> Comb {
        Comb {
            buf: vec![0.0; len.max(1)],
            pos: 0,
            store: 0.0,
        }
    }

    #[inline]
    fn process(&mut self, x: f32, feedback: f32, damp: f32) -> f32 {
        let y = self.buf[self.pos];
        self.store = y * (1.0 - damp) + self.store * damp;
        self.buf[self.pos] = x + self.store * feedback;
        self.pos += 1;
        if self.pos == self.buf.len() {
            self.pos = 0;
        }
        y
    }
}

struct Allpass {
    buf: Vec<f32>,
    pos: usize,
}

impl Allpass {
    fn new(len: usize) -> Allpass {
        Allpass {
            buf: vec![0.0; len.max(1)],
            pos: 0,
        }
    }

    #[inline]
    fn process(&mut self, x: f32) -> f32 {
        let b = self.buf[self.pos];
        let y = b - x;
        self.buf[self.pos] = x + b * 0.5;
        self.pos += 1;
        if self.pos == self.buf.len() {
            self.pos = 0;
        }
        y
    }
}

/// Light stereo reverb: 4 combs + 2 allpasses per channel (Freeverb tunings
/// scaled from 44.1 kHz, right channel spread by 23 samples).
pub struct Reverb {
    combs: [Vec<Comb>; 2],
    aps: [Vec<Allpass>; 2],
    pub feedback: f32,
    pub damp: f32,
}

impl Reverb {
    pub fn new(sr: f32) -> Reverb {
        let k = sr / 44_100.0;
        let mk = |spread: usize| -> (Vec<Comb>, Vec<Allpass>) {
            let combs = [1116, 1188, 1277, 1356]
                .iter()
                .map(|&l| Comb::new(((l + spread) as f32 * k) as usize))
                .collect();
            let aps = [556, 441]
                .iter()
                .map(|&l| Allpass::new(((l + spread) as f32 * k) as usize))
                .collect();
            (combs, aps)
        };
        let (cl, al) = mk(0);
        let (cr, ar) = mk(23);
        Reverb {
            combs: [cl, cr],
            aps: [al, ar],
            feedback: 0.78,
            damp: 0.35,
        }
    }

    /// Mono send in, stereo wet out.
    #[inline]
    pub fn process(&mut self, x: f32) -> (f32, f32) {
        let input = x * 0.12;
        let mut out = [0.0f32; 2];
        for (ch, o) in out.iter_mut().enumerate() {
            let mut acc = 0.0;
            for c in self.combs[ch].iter_mut() {
                acc += c.process(input, self.feedback, self.damp);
            }
            for a in self.aps[ch].iter_mut() {
                acc = a.process(acc);
            }
            *o = acc;
        }
        (out[0], out[1])
    }
}

/// Look-ahead peak limiter (stereo linked). The required gain is held at its
/// minimum over the look-ahead window and then averaged over the same window,
/// so the gain reaches its target exactly when the peak leaves the delay line
/// – smooth (no clicks) and with no overshoot. Release is exponential.
pub struct Limiter {
    pub ceiling: f32,
    look: usize,
    delay: Vec<(f32, f32)>,
    need: Vec<f32>,
    box_buf: Vec<f32>,
    box_sum: f64,
    pos: usize,
    need_pos: usize,
    held: f32,
    rel: f32,
    /// Lowest gain applied since the last `take_reduction` (for the overlay).
    pub min_gain: f32,
}

impl Limiter {
    pub fn new(sr: f32, ceiling: f32) -> Limiter {
        let look = ((sr * 0.0015) as usize).max(4);
        Limiter {
            ceiling,
            look,
            delay: vec![(0.0, 0.0); look],
            // The minimum window is one sample longer than the delay so that
            // every gain averaged while a peak is in flight saw that peak.
            need: vec![1.0; look + 1],
            box_buf: vec![1.0; look],
            box_sum: look as f64,
            pos: 0,
            need_pos: 0,
            held: 1.0,
            rel: coef(0.15, sr),
            min_gain: 1.0,
        }
    }

    #[inline]
    pub fn process(&mut self, l: f32, r: f32) -> (f32, f32) {
        let peak = l.abs().max(r.abs());
        let need = if peak > self.ceiling {
            self.ceiling / peak
        } else {
            1.0
        };
        self.need[self.need_pos] = need;
        self.need_pos += 1;
        if self.need_pos == self.need.len() {
            self.need_pos = 0;
        }
        // Minimum over the window (look is ~72 samples: a plain scan is
        // cheaper than a deque at this size).
        let mut m = 1.0f32;
        for &v in &self.need {
            m = m.min(v);
        }
        // Instant attack, exponential release of the held minimum.
        self.held = if m < self.held {
            m
        } else {
            m - (m - self.held) * self.rel
        };
        // Box average of the held curve.
        self.box_sum += self.held as f64 - self.box_buf[self.pos] as f64;
        self.box_buf[self.pos] = self.held;
        let g = (self.box_sum / self.look as f64) as f32;
        let (dl, dr) = self.delay[self.pos];
        self.delay[self.pos] = (l, r);
        self.pos += 1;
        if self.pos == self.look {
            self.pos = 0;
        }
        let g = g.min(1.0);
        self.min_gain = self.min_gain.min(g);
        (dl * g, dr * g)
    }
}

/// Equal-power pan: -1 = left, +1 = right.
#[inline]
pub fn pan_gains(pan: f32) -> (f32, f32) {
    let a = (pan.clamp(-1.0, 1.0) + 1.0) * std::f32::consts::FRAC_PI_4;
    (a.cos(), a.sin())
}

/// Band-limited saw (polyBLEP); `phase` in [0, 1), `inc` = f / sr.
#[inline]
pub fn saw(phase: f32, inc: f32) -> f32 {
    let mut y = 2.0 * phase - 1.0;
    if phase < inc {
        let t = phase / inc;
        y -= t + t - t * t - 1.0;
    } else if phase > 1.0 - inc {
        let t = (phase - 1.0) / inc;
        y -= t * t + t + t + 1.0;
    }
    y
}

#[inline]
pub fn wrap(p: f32) -> f32 {
    p - p.floor()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn envelope_is_continuous_and_ends() {
        let sr = 48_000.0;
        let mut e = Adsr::default();
        e.start(sr, 0.0, 0.2, 0.0, 0.05, 10.0);
        let mut prev = 0.0f32;
        let mut n = 0;
        while e.active() {
            let v = e.advance();
            assert!((v - prev).abs() <= 1.0 / (MIN_EDGE * sr) + 1e-6);
            prev = v;
            n += 1;
            assert!(n < 48_000 * 10);
        }
        assert!(prev < ENV_FLOOR);
    }

    #[test]
    fn limiter_never_exceeds_ceiling() {
        let sr = 48_000.0;
        let mut lim = Limiter::new(sr, 0.89);
        let mut rng = Noise::new(7);
        let mut peak = 0.0f32;
        for i in 0..96_000 {
            let burst = if (i / 4000) % 3 == 0 { 6.0 } else { 0.3 };
            let x = rng.white() * burst;
            let (l, r) = lim.process(x, -x * 0.5);
            peak = peak.max(l.abs()).max(r.abs());
        }
        assert!(peak <= 0.89 + 1e-4, "peak {peak}");
    }

    #[test]
    fn one_pole_lowpass_attenuates_high_frequencies() {
        let sr = 48_000.0;
        let rms = |f: f32| {
            let mut lp = OnePole::new(500.0, sr);
            let mut acc = 0.0;
            for i in 0..48_000 {
                let y = lp.lp((TAU * f * i as f32 / sr).sin());
                if i > 4800 {
                    acc += y * y;
                }
            }
            (acc / 43_200.0).sqrt()
        };
        assert!(rms(100.0) > 0.6);
        assert!(rms(8_000.0) < 0.06);
    }
}
