//! The synthesizer (SPEC 4): 24 voices, instruments built from sine/FM/saw
//! oscillators, noise and one-pole filters, a pad and an arpeggio driven by
//! throughput, a light reverb and a look-ahead limiter.
//!
//! Real-time rules: `Synth::new` allocates everything; `handle` and `render`
//! never allocate, lock or block, so they can run in the audio callback.
//! Incoming hits are quantized to the next sixteenth; when more arrive than
//! a step can play, the most important ones are kept, earlier ones first
//! (deterministic, no random choice). Steady flows sound as up to
//! [`DRONES`] soft sustained tones on the current chord.

use crate::dsp::{self, Adsr, Limiter, Noise, OnePole, Reverb};
use crate::music::{Grid, Scale, mix32, semi_hz};
use crate::{DRONES, Hit, Msg, NO_CATEGORY, Scheme, Sound};

pub const MAX_VOICES: usize = 16;
/// Hits waiting for the next step (reservoir when more arrive).
pub const PENDING: usize = 32;
/// New notes per sixteenth at most (the rest is sampled away).
pub const MAX_PER_STEP: usize = 2;
const DELAYED: usize = 32;
/// Output ceiling: -1 dBFS.
pub const CEILING: f32 = 0.891;
const TABLE: usize = 4096;

#[derive(Clone, Copy, Debug)]
pub struct SynthConfig {
    pub sample_rate: f32,
    pub scale: Scale,
    pub bpm: f32,
    /// 0..1
    pub volume: f32,
    pub muted: bool,
    pub seed: u32,
    pub scheme: Scheme,
}

impl Default for SynthConfig {
    fn default() -> Self {
        SynthConfig {
            sample_rate: 48_000.0,
            scale: Scale::MinorPentatonic,
            bpm: 112.0,
            volume: 0.5,
            muted: false,
            seed: 1,
            scheme: Scheme::Ambient,
        }
    }
}

#[derive(Clone, Copy, Debug, Default)]
pub struct SynthStats {
    pub hits_in: u64,
    pub played: u64,
    /// Hits not played because of the per-step budget or a full voice pool.
    pub sampled_out: u64,
    pub stolen: u64,
    /// Duplicate hits merged into one note on the same step.
    pub coalesced: u64,
    /// Notes started per sound (index: `Sound as usize`).
    pub by_sound: [u32; crate::SOUNDS],
    pub max_active: usize,
    /// Pad chord changes (each one caused by a change of the traffic mix).
    pub chord_changes: u32,
    /// Sustained tones started (a steady flow began to sound).
    pub drones_started: u32,
    /// Highest number of sustained tones at once.
    pub max_drones: usize,
    /// Largest per-sample change of any voice envelope (click check).
    pub max_env_step: f32,
    pub peak_out: f32,
    pub nan_samples: u64,
}

/// A note ready to start (pitch already chosen).
#[derive(Clone, Copy, Debug)]
struct Start {
    sound: Sound,
    f: f32,
    f2: f32,
    pan: f32,
    gain: f32,
    /// Retro terminal scheme: a short square beep or a click.
    retro: bool,
}

#[derive(Clone, Copy)]
struct Voice {
    sound: Sound,
    retro: bool,
    env: Adsr,
    prev_env: f32,
    f: f32,
    f2: f32,
    fc: f32,
    ph: [f32; 3],
    index: f32,
    index_k: f32,
    sweep: f32,
    sweep_k: f32,
    gain: f32,
    pan: f32,
    pan_step: f32,
    pan_g: (f32, f32),
    send: f32,
    lp: OnePole,
    hp: OnePole,
    hp2: OnePole,
    cut: f32,
    cut_k: f32,
    noise: Noise,
    t: u32,
    period: u32,
    next: Option<Start>,
    stealing: bool,
}

impl Voice {
    fn idle(seed: u32) -> Voice {
        Voice {
            sound: Sound::Pluck,
            retro: false,
            env: Adsr::default(),
            prev_env: 0.0,
            f: 0.0,
            f2: 0.0,
            fc: 0.0,
            ph: [0.0; 3],
            index: 0.0,
            index_k: 0.0,
            sweep: 0.0,
            sweep_k: 0.0,
            gain: 0.0,
            pan: 0.0,
            pan_step: 0.0,
            pan_g: (0.0, 0.0),
            send: 0.0,
            lp: OnePole::default(),
            hp: OnePole::default(),
            hp2: OnePole::default(),
            cut: 0.0,
            cut_k: 0.0,
            noise: Noise::new(seed),
            t: 0,
            period: 1,
            next: None,
            stealing: false,
        }
    }

    fn busy(&self) -> bool {
        self.env.active() || self.next.is_some()
    }
}

/// Sine table lookup; `p` in turns (any value).
#[inline]
fn sin_t(table: &[f32], p: f32) -> f32 {
    let x = dsp::wrap(p) * TABLE as f32;
    let i = x as usize;
    let fr = x - i as f32;
    let a = table[i & (TABLE - 1)];
    let b = table[(i + 1) & (TABLE - 1)];
    a + (b - a) * fr
}

/// Smooth saturation (rational tanh approximation, exact limit ±1).
#[inline]
fn soft(x: f32) -> f32 {
    let x = x.clamp(-3.0, 3.0);
    x * (27.0 + x * x) / (27.0 + 9.0 * x * x)
}

struct Pad {
    ph: [f32; 6],
    semis: [f32; 3],
    target: [f32; 3],
    inc: [f32; 6],
    lp: [OnePole; 4],
    cutoff: f32,
    amp: f32,
    tick: u32,
}

/// A sustained tone of a steady flow.
#[derive(Clone, Copy)]
struct Drone {
    key: u32,
    target: f32,
    level: f32,
    f: f32,
    ph: [f32; 3],
    lp: OnePole,
}

pub struct Synth {
    sr: f32,
    drones: [Drone; DRONES],
    drone_up: f32,
    drone_down: f32,
    scale: Scale,
    step_len: f64,
    until_step: f64,
    step: u64,
    table: Box<[f32]>,
    voices: [Voice; MAX_VOICES],
    pending: [Hit; PENDING],
    n_pending: usize,
    seen: u32,
    delayed: [(u16, Start); DELAYED],
    n_delayed: usize,
    pad: Pad,
    root_deg: i32,
    /// Chord wanted by the traffic (dominant category, second category,
    /// phase) and the one sounding now.
    chord_key: (u8, u8, u8),
    applied_key: (u8, u8, u8),
    arp_i: i32,
    total_target: f32,
    plain_target: f32,
    total: f32,
    plain: f32,
    scheme: Scheme,
    level_k: f32,
    reverb: Reverb,
    limiter: Limiter,
    volume: f32,
    muted: bool,
    master: f32,
    master_k: f32,
    pub stats: SynthStats,
}

fn prio(s: Sound) -> u8 {
    match s {
        Sound::Earcon => 10,
        Sound::Cricket => 9,
        Sound::FileIn | Sound::FileOut => 8,
        Sound::Rst => 6,
        Sound::Bell | Sound::Splash => 5,
        Sound::Trill | Sound::Cymbal => 4,
        Sound::Pluck => 3,
        Sound::Fin | Sound::Tom => 2,
        Sound::HiHat => 1,
        Sound::Chime => 8,
        Sound::Arp => 0,
    }
}

impl Synth {
    pub fn new(cfg: SynthConfig) -> Synth {
        let sr = cfg.sample_rate.clamp(8_000.0, 384_000.0);
        let grid = Grid { bpm: cfg.bpm, sr };
        let table: Box<[f32]> = (0..TABLE)
            .map(|i| (i as f32 / TABLE as f32 * std::f32::consts::TAU).sin())
            .collect();
        let mut voices = [Voice::idle(1); MAX_VOICES];
        for (i, v) in voices.iter_mut().enumerate() {
            v.noise = Noise::new(mix32(cfg.seed ^ (i as u32 * 7919 + 1)));
        }
        let first = Hit {
            sound: Sound::Arp,
            key: 0,
            pan: 0.0,
            gain: 0.0,
        };
        let start = Start {
            sound: Sound::Arp,
            f: 0.0,
            f2: 0.0,
            pan: 0.0,
            gain: 0.0,
            retro: false,
        };
        let first_key = (crate::Category::Web as u8, NO_CATEGORY, 1u8);
        let chord = pad_chord(cfg.scale, first_key);
        Synth {
            sr,
            drones: [Drone {
                key: 0,
                target: 0.0,
                level: 0.0,
                f: 0.0,
                ph: [0.0; 3],
                lp: OnePole::new(1_200.0, sr),
            }; DRONES],
            drone_up: dsp::coef(1.2, sr),
            drone_down: dsp::coef(2.0, sr),
            scale: cfg.scale,
            step_len: grid.step_samples(),
            until_step: 0.0,
            step: 0,
            table,
            voices,
            pending: [first; PENDING],
            n_pending: 0,
            seen: 0,
            delayed: [(0, start); DELAYED],
            n_delayed: 0,
            pad: Pad {
                ph: [0.0, 0.31, 0.57, 0.11, 0.83, 0.42],
                semis: chord,
                target: chord,
                inc: [0.0; 6],
                lp: [OnePole::new(300.0, sr); 4],
                cutoff: 300.0,
                amp: 0.0,
                tick: 0,
            },
            root_deg: 0,
            chord_key: first_key,
            applied_key: first_key,
            arp_i: 0,
            total_target: 0.0,
            plain_target: 0.0,
            total: 0.0,
            plain: 0.0,
            scheme: cfg.scheme,
            level_k: dsp::coef(0.6, sr),
            reverb: Reverb::new(sr),
            limiter: Limiter::new(sr, CEILING),
            volume: cfg.volume.clamp(0.0, 1.0),
            muted: cfg.muted,
            master: 0.0,
            master_k: dsp::coef(0.03, sr),
            stats: SynthStats::default(),
        }
    }

    pub fn sample_rate(&self) -> f32 {
        self.sr
    }

    pub fn active_voices(&self) -> usize {
        self.voices.iter().filter(|v| v.busy()).count()
    }

    pub fn volume(&self) -> f32 {
        self.volume
    }

    pub fn muted(&self) -> bool {
        self.muted
    }

    /// Apply one message (real-time safe).
    pub fn handle(&mut self, m: Msg) {
        let fin = |x: f32, d: f32| if x.is_finite() { x } else { d };
        match m {
            Msg::Hit(mut h) => {
                if self.muted {
                    return;
                }
                h.pan = fin(h.pan, 0.0).clamp(-1.0, 1.0);
                h.gain = fin(h.gain, 0.0).clamp(0.0, 1.0);
                self.stats.hits_in += 1;
                self.seen = self.seen.saturating_add(1);
                if self.n_pending < PENDING {
                    self.pending[self.n_pending] = h;
                    self.n_pending += 1;
                } else {
                    // Full: a more important hit replaces the least
                    // important, latest one; otherwise it is dropped.
                    let (j, _) = self.pending[..PENDING]
                        .iter()
                        .enumerate()
                        .min_by_key(|(i, p)| (prio(p.sound), std::cmp::Reverse(*i)))
                        .unwrap_or((0, &h));
                    if prio(self.pending[j].sound) < prio(h.sound) {
                        self.pending[j] = h;
                    }
                    self.stats.sampled_out += 1;
                }
            }
            Msg::Level {
                total_mbps,
                plain_mbps,
                dominant,
                second,
                phase,
            } => {
                self.total_target = fin(total_mbps, 0.0).clamp(0.0, 1e6);
                self.plain_target = fin(plain_mbps, 0.0).clamp(0.0, 1e6);
                if (dominant as usize) < crate::CATEGORIES {
                    let second = if (second as usize) < crate::CATEGORIES {
                        second
                    } else {
                        NO_CATEGORY
                    };
                    self.chord_key = (dominant, second, phase.min(3));
                }
            }
            Msg::Scheme(sc) => {
                self.scheme = sc;
                if !sc.layers() {
                    // Pad, arpeggio and sustained tones fade out.
                    for d in self.drones.iter_mut() {
                        d.target = 0.0;
                    }
                }
                if sc == Scheme::Off {
                    self.n_pending = 0;
                    self.n_delayed = 0;
                }
            }
            Msg::Drone { slot, key, level } => {
                if !self.scheme.layers() {
                    return;
                }
                if let Some(d) = self.drones.get_mut(slot as usize) {
                    let level = fin(level, 0.0).clamp(0.0, 1.0);
                    if d.target == 0.0 && level > 0.0 {
                        self.stats.drones_started += 1;
                        d.key = key;
                    }
                    d.target = level;
                }
            }
            Msg::Volume(v) => self.volume = fin(v, self.volume).clamp(0.0, 1.0),
            Msg::Mute(m) => {
                self.muted = m;
                if m {
                    self.n_pending = 0;
                    self.n_delayed = 0;
                }
            }
        }
    }

    /// Render interleaved stereo into `out` (length is a multiple of 2).
    pub fn render(&mut self, out: &mut [f32]) {
        let (frames, _) = out.as_chunks_mut::<2>();
        for fr in frames {
            let (l, r) = self.next_frame();
            fr[0] = l;
            fr[1] = r;
        }
    }

    /// Silent and nothing left to fade: the callback can skip the voices.
    fn asleep(&self) -> bool {
        (self.muted || self.scheme == Scheme::Off)
            && self.master < 1e-6
            && self.pad.amp < 1e-6
            && self.drones.iter().all(|d| d.level < 1e-6)
            && !self.voices.iter().any(|v| v.busy())
    }

    #[inline]
    fn next_frame(&mut self) -> (f32, f32) {
        if self.until_step <= 0.0 {
            self.until_step += self.step_len;
            self.on_step();
        }
        self.until_step -= 1.0;
        if self.asleep() {
            self.master = 0.0;
            return (0.0, 0.0);
        }

        let sr = self.sr;
        let table = &self.table;
        let mut l = 0.0f32;
        let mut r = 0.0f32;
        let mut send = 0.0f32;
        let mut active = 0usize;
        for v in self.voices.iter_mut() {
            if !v.env.active() {
                if let Some(s) = v.next.take() {
                    start_voice(v, s, sr);
                } else {
                    continue;
                }
            }
            active += 1;
            let env = v.env.advance();
            let step = (env - v.prev_env).abs();
            if step > self.stats.max_env_step {
                self.stats.max_env_step = step;
            }
            v.prev_env = env;
            let x = voice_sample(v, table, sr) * env * v.gain;
            if v.pan_step != 0.0 && v.t.is_multiple_of(16) {
                v.pan = (v.pan + v.pan_step * 16.0).clamp(-1.0, 1.0);
                v.pan_g = dsp::pan_gains(v.pan);
            }
            let (gl, gr) = v.pan_g;
            l += x * gl;
            r += x * gr;
            send += x * v.send;
            v.t = v.t.wrapping_add(1);
            if !v.env.active() {
                v.stealing = false;
            }
        }
        self.stats.max_active = self.stats.max_active.max(active);

        // Throughput layers.
        self.total = self.total_target + (self.total - self.total_target) * self.level_k;
        self.plain = self.plain_target + (self.plain - self.plain_target) * self.level_k;
        let (pl, pr) = self.pad_sample();
        l += pl;
        r += pr;
        send += (pl + pr) * 0.3;
        let (dl, dr) = self.drone_sample();
        l += dl;
        r += dr;
        send += (dl + dr) * 0.4;

        let (wl, wr) = self.reverb.process(send);
        l += wl;
        r += wr;

        let target = if self.muted || self.scheme == Scheme::Off {
            0.0
        } else {
            self.volume
        };
        self.master = target + (self.master - target) * self.master_k;
        let (mut ol, mut or) = self.limiter.process(l * self.master, r * self.master);
        if !ol.is_finite() || !or.is_finite() {
            self.stats.nan_samples += 1;
            ol = 0.0;
            or = 0.0;
        }
        // Safety net; the limiter keeps the signal below CEILING already.
        ol = ol.clamp(-0.98, 0.98);
        or = or.clamp(-0.98, 0.98);
        self.stats.peak_out = self.stats.peak_out.max(ol.abs()).max(or.abs());
        (ol, or)
    }

    fn pad_sample(&mut self) -> (f32, f32) {
        let sr = self.sr;
        let p = &mut self.pad;
        // Brightness, not loudness, follows throughput (all traffic):
        // Mbit/s -> low-pass cutoff, logarithmic: 0.01 -> 260 Hz, 1000 ->
        // 6 kHz. The level only fades in while anything flows.
        let lg = (self.total.max(1e-3)).log10().clamp(-2.0, 3.0);
        let cut_target = 260.0 * (6000.0f32 / 260.0).powf((lg + 2.0) / 5.0);
        let amp_target = if self.total < 0.003 || !self.scheme.layers() {
            0.0
        } else {
            0.055
        };
        p.amp = amp_target + (p.amp - amp_target) * self.level_k;
        if p.amp < 1e-6 {
            return (0.0, 0.0);
        }
        p.cutoff = cut_target + (p.cutoff - cut_target) * self.level_k;
        // Pitch glide and filter coefficients change slowly: update every
        // 32 samples (exp/powf are the expensive part).
        if p.tick.is_multiple_of(32) {
            for i in 0..3 {
                p.semis[i] += (p.target[i] - p.semis[i]) * 0.006;
                let f = semi_hz(0) * 2f32.powf(p.semis[i] / 12.0);
                p.inc[i * 2] = f * 0.997 / sr;
                p.inc[i * 2 + 1] = f * 1.003 / sr;
            }
            for f in p.lp.iter_mut() {
                f.set(p.cutoff, sr);
            }
        }
        p.tick = p.tick.wrapping_add(1);
        let mut lsum = 0.0;
        let mut rsum = 0.0;
        for j in 0..6 {
            let s = dsp::saw(p.ph[j], p.inc[j]);
            p.ph[j] = dsp::wrap(p.ph[j] + p.inc[j]);
            if j % 2 == 0 {
                lsum += s;
            } else {
                rsum += s;
            }
        }
        let l0 = p.lp[0].lp(lsum);
        let l = p.lp[1].lp(l0);
        let r0 = p.lp[2].lp(rsum);
        let r = p.lp[3].lp(r0);
        (l * p.amp, r * p.amp)
    }

    /// Sustained tones: a chord tone (root, fifth, octave of the pad, an
    /// octave up) chosen by the flow, a soft sine with a little detune,
    /// level eased toward the flow's throughput.
    fn drone_sample(&mut self) -> (f32, f32) {
        let sr = self.sr;
        let (up, down) = (self.drone_up, self.drone_down);
        let mut l = 0.0;
        let mut r = 0.0;
        let mut sounding = 0;
        for (i, d) in self.drones.iter_mut().enumerate() {
            let k = if d.target > d.level { up } else { down };
            d.level = d.target + (d.level - d.target) * k;
            if d.level < 1e-5 {
                d.level = if d.target == 0.0 { 0.0 } else { d.level };
                if d.target == 0.0 {
                    continue;
                }
            }
            sounding += 1;
            let semis = self.pad.semis[(d.key % 3) as usize] + 12.0;
            let f = semi_hz(0) * 2f32.powf(semis / 12.0);
            if d.f == 0.0 {
                d.f = f;
            }
            d.f += (f - d.f) * 0.0005;
            let inc = d.f / sr;
            let y = (self.table[((d.ph[0] * TABLE as f32) as usize) & (TABLE - 1)]
                + 0.35 * self.table[((d.ph[1] * TABLE as f32) as usize) & (TABLE - 1)]
                + 0.2 * self.table[((d.ph[2] * TABLE as f32) as usize) & (TABLE - 1)])
                * 0.6;
            d.ph[0] = dsp::wrap(d.ph[0] + inc);
            d.ph[1] = dsp::wrap(d.ph[1] + inc * 2.003);
            d.ph[2] = dsp::wrap(d.ph[2] + inc * 0.997);
            let y = d.lp.lp(y) * d.level * d.level * 0.055;
            let pan = [-0.45f32, 0.0, 0.45][i % 3];
            let (gl, gr) = dsp::pan_gains(pan);
            l += y * gl;
            r += y * gr;
        }
        self.stats.max_drones = self.stats.max_drones.max(sounding);
        (l, r)
    }

    /// A sixteenth boundary: start delayed notes, pick pending hits, arpeggio,
    /// chord changes.
    fn on_step(&mut self) {
        self.step += 1;
        // Delayed notes (second/third tone of earcons and file pairs).
        let mut i = 0;
        while i < self.n_delayed {
            let (left, s) = &mut self.delayed[i];
            if *left <= 1 {
                let s = *s;
                self.n_delayed -= 1;
                self.delayed[i] = self.delayed[self.n_delayed];
                self.start(s, true);
            } else {
                *left -= 1;
                i += 1;
            }
        }

        // Pending hits: highest priority first, the earliest among equals.
        let n = self.n_pending;
        let mut picked = 0;
        let mut per_sound = [0u8; crate::SOUNDS];
        while picked < MAX_PER_STEP {
            let mut best: Option<(usize, u8)> = None;
            for (j, h) in self.pending[..n].iter().enumerate() {
                if h.gain < 0.0 {
                    continue;
                }
                let p = prio(h.sound);
                if best.is_none_or(|(_, b)| p > b) {
                    best = Some((j, p));
                }
            }
            let Some((j, _)) = best else { break };
            let mut h = self.pending[j];
            self.pending[j].gain = -1.0;
            // One note of a kind per sixteenth (two plucks): a rhythm, not a roll.
            let cap = if h.sound == Sound::Pluck { 2 } else { 1 };
            if per_sound[h.sound as usize] >= cap {
                self.stats.sampled_out += 1;
                continue;
            }
            per_sound[h.sound as usize] += 1;
            // Coalesce duplicates (same sound and key) into one louder note.
            for o in self.pending[..n].iter_mut() {
                if o.gain >= 0.0 && o.sound == h.sound && o.key == h.key {
                    h.gain = (h.gain + o.gain * 0.3).min(1.0);
                    o.gain = -1.0;
                    self.stats.coalesced += 1;
                }
            }
            self.play(h);
            picked += 1;
        }
        let left = self.pending[..n].iter().filter(|h| h.gain >= 0.0).count();
        self.stats.sampled_out += left as u64;
        self.n_pending = 0;
        self.seen = 0;

        if self.muted {
            return;
        }
        // The chord follows the traffic mix (dominant and second category)
        // and phase and changes only when they change, on a bar line
        // (SCENES 0.1).
        if self.step.is_multiple_of(16) && self.chord_key != self.applied_key {
            self.applied_key = self.chord_key;
            self.root_deg = chord_root_deg(self.scale, self.chord_key.0);
            self.pad.target = pad_chord(self.scale, self.chord_key);
            self.stats.chord_changes += 1;
        }
        if !self.scheme.layers() {
            return;
        }
        // Plaintext arpeggio: denser with more traffic, at most eighths.
        let p = self.plain;
        let every = if p > 2.0 {
            2
        } else if p > 0.2 {
            4
        } else if p > 0.01 {
            8
        } else {
            0
        };
        if every > 0 && self.step.is_multiple_of(every) {
            let n = self.scale.size();
            let shape = [0, 2, 4, 5, 7, 5, 4, 2];
            let d = self.root_deg + shape[(self.arp_i as usize) % shape.len()] + n;
            self.arp_i += 1;
            let f = semi_hz(self.scale.semis(d));
            let pan = if self.arp_i % 2 == 0 { -0.25 } else { 0.25 };
            self.start(
                Start {
                    sound: Sound::Arp,
                    f,
                    f2: f,
                    pan,
                    gain: 0.35 + 0.15 * (p.log10().clamp(-2.0, 2.0) + 2.0) / 4.0,
                    retro: false,
                },
                false,
            );
        }
    }

    /// Turn a hit into one or more notes (pitch from the scale).
    fn play(&mut self, h: Hit) {
        let sc = self.scale;
        let n = sc.size();
        let m = mix32(h.key);
        let deg = |span: i32, base: i32| (m % span as u32) as i32 + base;
        let s = |d: i32| semi_hz(sc.semis(d));
        let retro = self.scheme == Scheme::Retro;
        let one = |sound, f, f2| Start {
            sound,
            f,
            f2,
            pan: h.pan,
            gain: h.gain,
            retro,
        };
        match h.sound {
            Sound::Pluck => {
                let d = deg(2 * n, n);
                self.start(one(Sound::Pluck, s(d), 0.0), true);
            }
            Sound::Fin => {
                // The SYN tone of the same port, a fourth lower (snapped to the scale).
                let d = deg(2 * n, n);
                let semi = sc.snap_down(sc.semis(d) - 5);
                let mut st = one(Sound::Fin, semi_hz(semi), 0.0);
                st.gain *= 0.5;
                self.start(st, true);
            }
            Sound::Rst => {
                // Deliberately dissonant: a minor second.
                let f = s(deg(n, 2 * n));
                self.start(one(Sound::Rst, f, f * 2f32.powf(1.0 / 12.0)), true);
            }
            Sound::Bell => {
                let d = deg(2 * n, 2 * n);
                self.start(one(Sound::Bell, s(d), 0.0), true);
            }
            Sound::Trill => {
                let d = deg(n, n);
                self.start(one(Sound::Trill, s(d), s(d + 1)), true);
            }
            Sound::Splash | Sound::HiHat | Sound::Cymbal => {
                self.start(one(h.sound, 0.0, 0.0), true);
            }
            Sound::Tom => {
                let d = deg(n, -n);
                self.start(one(Sound::Tom, s(d), 0.0), true);
            }
            Sound::Cricket => {
                let d = deg(n, 4 * n);
                self.start(one(Sound::Cricket, s(d), 0.0), true);
            }
            Sound::Earcon => {
                // The alarm motif: a tritone (outside every scale) swinging
                // twice on eighth notes, then a low root – nothing else in
                // the mapping leaves the key.
                let top = semi_hz(sc.semis(deg(2, 2 * n)));
                let low = top * 2f32.powf(-6.0 / 12.0);
                for (i, f) in [top, low, top, low, top * 0.5].into_iter().enumerate() {
                    let st = one(Sound::Earcon, f, 0.0);
                    if i == 0 {
                        self.start(st, true);
                    } else {
                        self.delay(st, (i * 2) as u16);
                    }
                }
            }
            Sound::Chime => {
                // Two bell tones a third apart, rising, then the octave of
                // the first: in the scale, soft, unlike the alarm.
                let d = deg(4, n);
                for (i, f) in [s(d), s(d + 2), s(d + 7)].into_iter().enumerate() {
                    let st = one(Sound::Chime, f, 0.0);
                    if i == 0 {
                        self.start(st, true);
                    } else {
                        self.delay(st, (i * 3) as u16);
                    }
                }
            }
            Sound::FileIn | Sound::FileOut => {
                let d = deg(n, n + 2);
                let (a, b) = if h.sound == Sound::FileIn {
                    (d, d + 2)
                } else {
                    (d + 2, d)
                };
                self.start(one(h.sound, s(a), 0.0), true);
                self.delay(one(h.sound, s(b), 0.0), 1);
            }
            Sound::Arp => {
                let d = deg(2 * n, n);
                self.start(one(Sound::Arp, s(d), 0.0), false);
            }
        }
    }

    fn delay(&mut self, s: Start, steps: u16) {
        if self.n_delayed < DELAYED {
            self.delayed[self.n_delayed] = (steps, s);
            self.n_delayed += 1;
        }
    }

    /// Allocate a voice; steal the quietest less-important one if needed.
    fn start(&mut self, s: Start, may_steal: bool) {
        if !self.scheme.plays(s.sound) || self.scheme == Scheme::Off {
            return;
        }
        if let Some(v) = self.voices.iter_mut().find(|v| !v.busy()) {
            v.next = Some(s);
            self.stats.played += 1;
            self.stats.by_sound[s.sound as usize] += 1;
            return;
        }
        if !may_steal {
            self.stats.sampled_out += 1;
            return;
        }
        let p = prio(s.sound);
        let sr = self.sr;
        let victim = self
            .voices
            .iter_mut()
            .filter(|v| !v.stealing && v.next.is_none() && prio(v.sound) <= p)
            .min_by(|a, b| {
                (prio(a.sound), a.env.level * a.gain)
                    .partial_cmp(&(prio(b.sound), b.env.level * b.gain))
                    .unwrap_or(std::cmp::Ordering::Equal)
            });
        match victim {
            Some(v) => {
                // Fade the old note out quickly; the new one starts after it.
                v.env.release(sr, 0.003);
                v.stealing = true;
                v.next = Some(s);
                self.stats.stolen += 1;
                self.stats.played += 1;
                self.stats.by_sound[s.sound as usize] += 1;
            }
            None => self.stats.sampled_out += 1,
        }
    }
}

/// Chord root (scale degree) of a traffic category: encrypted web on the
/// tonic, tunnels on the iv, plaintext on the v, media on the III, disk on
/// the VII (whatever the scale has there).
fn chord_root_deg(sc: Scale, cat: u8) -> i32 {
    let n = sc.size();
    let roots = [0, n / 2, (n * 3) / 5, 1, n - 1];
    roots[(cat as usize).min(roots.len() - 1)]
}

/// Pad chord for (dominant category, second category, phase), three
/// tones around A2–A3, every one in the scale:
/// - the root from the dominant category (`chord_root_deg`);
/// - phase 0–1 (idle, calm): an open fifth with the octave's third above;
///   2 (normal): a triad; 3 (busy): root, fifth and the seventh;
/// - a second category that carries at least a quarter of the bytes
///   lifts the middle tone to its own colour (the fourth for tunnels, the
///   sixth for plaintext, the second for media, the third for web).
fn pad_chord(sc: Scale, key: (u8, u8, u8)) -> [f32; 3] {
    let (cat, second, phase) = key;
    let root = sc.semis(chord_root_deg(sc, cat));
    let up = |iv: i32| sc.snap_down(root + iv);
    let third = if sc.contains(root + 3) {
        root + 3
    } else {
        up(4)
    };
    let fifth = up(7);
    let mut mid = match phase {
        0 | 1 => fifth,
        2 => third,
        _ => fifth,
    };
    let mut top = match phase {
        0 | 1 => third + 12,
        2 => fifth,
        _ => up(11),
    };
    if (second as usize) < crate::CATEGORIES && second != cat {
        let iv = [4, 5, 9, 2, 7][second as usize];
        let colour = up(iv);
        if phase >= 2 {
            mid = colour;
        } else {
            top = colour + 12;
        }
    }
    [root as f32, mid as f32, top as f32]
}

/// Set a voice up for a new note.
fn start_voice(v: &mut Voice, s: Start, sr: f32) {
    let seed = v.noise;
    *v = Voice::idle(1);
    v.noise = seed;
    v.sound = s.sound;
    v.retro = s.retro;
    v.f = s.f;
    v.f2 = s.f2;
    v.fc = s.f;
    v.pan = s.pan;
    v.gain = s.gain.clamp(0.0, 1.0);
    let k = |tau: f32| dsp::coef(tau, sr);
    match s.sound {
        Sound::Pluck | Sound::Fin => {
            v.env.start(sr, 0.002, 0.22, 0.0, 0.05, 2.0);
            v.index = if s.sound == Sound::Pluck { 2.4 } else { 1.4 };
            v.index_k = k(0.06);
            v.gain *= 0.32;
            v.send = 0.25;
        }
        Sound::Rst => {
            v.env.start(sr, 0.0015, 0.05, 0.0, 0.02, 0.5);
            v.gain *= 0.16;
            v.send = 0.1;
        }
        Sound::Bell => {
            v.env.start(sr, 0.002, 0.6, 0.0, 0.2, 4.0);
            v.index = 3.0;
            v.index_k = k(0.5);
            v.gain *= 0.17;
            v.send = 0.45;
        }
        Sound::Trill => {
            v.env.start(sr, 0.004, 2.0, 0.8, 0.06, 0.48);
            v.period = (sr * 0.033) as u32;
            v.gain *= 0.13;
            v.send = 0.3;
        }
        Sound::Splash => {
            v.env.start(sr, 0.004, 0.2, 0.0, 0.05, 2.0);
            v.cut = 6_000.0;
            v.cut_k = k(0.12);
            v.hp = OnePole::new(350.0, sr);
            v.lp = OnePole::new(6_000.0, sr);
            // Sweep across the stereo field to the other side in ~0.5 s.
            let from = if s.pan.abs() < 0.1 {
                -0.8
            } else {
                s.pan.signum() * 0.9
            };
            v.pan = from;
            v.pan_step = -from * 2.0 / (0.5 * sr);
            v.gain *= 0.2;
            v.send = 0.5;
        }
        Sound::HiHat => {
            v.env.start(sr, 0.0015, 0.035, 0.0, 0.02, 1.0);
            v.hp = OnePole::new(7_000.0, sr);
            v.hp2 = OnePole::new(7_000.0, sr);
            v.gain *= 0.22;
            v.send = 0.08;
        }
        Sound::Tom => {
            v.env.start(sr, 0.002, 0.2, 0.0, 0.05, 2.0);
            v.sweep = 1.3;
            v.sweep_k = k(0.035);
            v.gain *= 0.3;
            v.send = 0.12;
        }
        Sound::Cymbal => {
            v.env.start(sr, 0.003, 0.6, 0.0, 0.2, 5.0);
            v.hp = OnePole::new(5_000.0, sr);
            v.hp2 = OnePole::new(5_000.0, sr);
            v.f = 540.0;
            v.f2 = 800.0;
            v.gain *= 0.09;
            v.send = 0.4;
        }
        Sound::Cricket => {
            // Three soft pulses (smooth sin^2 shapes), then silence.
            v.env.start(sr, 0.003, 5.0, 1.0, 0.02, 0.15);
            v.period = (sr * 0.05) as u32;
            v.gain *= 0.07;
            v.send = 0.35;
        }
        Sound::Earcon => {
            v.env.start(sr, 0.003, 0.26, 0.0, 0.06, 1.2);
            v.lp = OnePole::new(2_400.0, sr);
            v.gain *= 0.24;
            v.send = 0.3;
        }
        Sound::FileIn | Sound::FileOut => {
            v.env.start(sr, 0.003, 0.25, 0.0, 0.06, 1.0);
            v.index = 0.8;
            v.index_k = k(0.08);
            v.gain *= 0.22;
            v.send = 0.3;
        }
        Sound::Arp => {
            v.env.start(sr, 0.003, 0.12, 0.0, 0.04, 0.5);
            v.gain *= 0.12;
            v.send = 0.3;
        }
        Sound::Chime => {
            v.env.start(sr, 0.004, 0.9, 0.0, 0.2, 1.6);
            v.gain *= 0.13;
            v.send = 0.5;
        }
    }
    if s.retro {
        // Retro terminal: every tone a short square beep, every noise a
        // click; almost dry. The alarm and the chime keep their motifs
        // (pitches, timing), only the timbre changes.
        let noise = matches!(
            s.sound,
            Sound::Splash | Sound::HiHat | Sound::Cymbal | Sound::Tom
        );
        let (dec, g) = match s.sound {
            _ if noise => (0.006, 0.5),
            Sound::Earcon => (0.14, 0.32),
            Sound::Chime => (0.18, 0.2),
            Sound::Cricket => (0.012, 0.12),
            _ => (0.07, 0.24),
        };
        v.env = Adsr::default();
        v.env.start(sr, 0.001, dec, 0.0, 0.004, 0.2);
        v.gain = s.gain.clamp(0.0, 1.0) * g;
        v.send = 0.04;
        v.pan_step = 0.0;
        v.hp = OnePole::new(1_500.0, sr);
        v.lp = OnePole::new(3_200.0, sr);
    }
    v.pan_g = dsp::pan_gains(v.pan);
}

/// Retro voice: a soft-edged square (or two for RST / trill), noise clicks.
#[inline]
fn retro_sample(v: &mut Voice, table: &[f32], sr: f32) -> f32 {
    match v.sound {
        Sound::Splash | Sound::HiHat | Sound::Cymbal | Sound::Tom => v.hp.hp(v.noise.white()),
        _ => {
            let f = match v.sound {
                Sound::Rst | Sound::Trill if (v.t / (sr * 0.03) as u32).is_multiple_of(2) => v.f2,
                _ => v.f,
            };
            let f = if f > 0.0 { f } else { v.f };
            let y = soft(5.0 * sin_t(table, v.ph[0]));
            v.ph[0] = dsp::wrap(v.ph[0] + f / sr);
            v.lp.lp(y) * 0.8
        }
    }
}

#[inline]
fn voice_sample(v: &mut Voice, table: &[f32], sr: f32) -> f32 {
    if v.retro {
        return retro_sample(v, table, sr);
    }
    let inc = |f: f32| f / sr;
    match v.sound {
        Sound::Pluck | Sound::Fin | Sound::Bell | Sound::FileIn | Sound::FileOut => {
            let ratio = match v.sound {
                Sound::Bell => 3.5,
                Sound::FileIn | Sound::FileOut => 2.0,
                _ => 1.0,
            };
            let m = sin_t(table, v.ph[1]) * v.index;
            let y = sin_t(table, v.ph[0] + m * (1.0 / std::f32::consts::TAU));
            v.ph[0] = dsp::wrap(v.ph[0] + inc(v.f));
            v.ph[1] = dsp::wrap(v.ph[1] + inc(v.f * ratio));
            v.index *= v.index_k;
            y
        }
        Sound::Rst => {
            let a = sin_t(table, v.ph[0]);
            let b = sin_t(table, v.ph[1]);
            v.ph[0] = dsp::wrap(v.ph[0] + inc(v.f));
            v.ph[1] = dsp::wrap(v.ph[1] + inc(v.f2));
            soft(2.2 * (a + b)) * 0.8
        }
        Sound::Trill => {
            let target = if (v.t / v.period.max(1)).is_multiple_of(2) {
                v.f
            } else {
                v.f2
            };
            v.fc += (target - v.fc) * 0.02;
            let y = sin_t(table, v.ph[0]) + 0.2 * sin_t(table, v.ph[0] * 2.0);
            v.ph[0] = dsp::wrap(v.ph[0] + inc(v.fc));
            y
        }
        Sound::Splash => {
            if v.t.is_multiple_of(32) {
                v.cut = 500.0 + (v.cut - 500.0) * v.cut_k.powi(32);
                v.lp.set(v.cut, sr);
            }
            let n = v.noise.white();
            v.hp.hp(v.lp.lp(n)) * 1.4
        }
        Sound::HiHat => {
            let n = v.noise.white();
            v.hp2.hp(v.hp.hp(n)) * 1.6
        }
        Sound::Tom => {
            let f = v.f * (1.0 + v.sweep);
            v.sweep *= v.sweep_k;
            let y = sin_t(table, v.ph[0]);
            v.ph[0] = dsp::wrap(v.ph[0] + inc(f));
            y
        }
        Sound::Cymbal => {
            let sq = |p: f32| if p < 0.5 { 1.0 } else { -1.0 };
            let ring = sq(v.ph[0]) * sq(v.ph[1]) * 0.3;
            v.ph[0] = dsp::wrap(v.ph[0] + inc(v.f));
            v.ph[1] = dsp::wrap(v.ph[1] + inc(v.f2));
            v.hp2.hp(v.hp.hp(v.noise.white() + ring))
        }
        Sound::Cricket => {
            let p = v.period.max(1);
            let k = v.t / p;
            let am = if k < 3 {
                let x = (v.t % p) as f32 / p as f32;
                let s = sin_t(table, x * 0.5);
                s * s
            } else {
                0.0
            };
            let y = sin_t(table, v.ph[0]);
            v.ph[0] = dsp::wrap(v.ph[0] + inc(v.f));
            y * am
        }
        Sound::Earcon => {
            let a = dsp::saw(v.ph[0], inc(v.f));
            let b = dsp::saw(v.ph[1], inc(v.f * 1.004));
            v.ph[0] = dsp::wrap(v.ph[0] + inc(v.f));
            v.ph[1] = dsp::wrap(v.ph[1] + inc(v.f * 1.004));
            v.lp.lp(soft(3.0 * (a + b))) * 0.7
        }
        Sound::Arp => {
            let y = sin_t(table, v.ph[0]) + 0.12 * sin_t(table, v.ph[0] * 3.0);
            v.ph[0] = dsp::wrap(v.ph[0] + inc(v.f));
            y
        }
        Sound::Chime => {
            // A bell: the fundamental and a soft inharmonic partial.
            let y = sin_t(table, v.ph[0]) + 0.25 * sin_t(table, v.ph[1]);
            v.ph[0] = dsp::wrap(v.ph[0] + inc(v.f));
            v.ph[1] = dsp::wrap(v.ph[1] + inc(v.f * 2.76));
            y * 0.8
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn synth() -> Synth {
        Synth::new(SynthConfig {
            volume: 1.0,
            ..Default::default()
        })
    }

    fn hit(sound: Sound, key: u32) -> Msg {
        Msg::Hit(Hit {
            sound,
            key,
            pan: 0.3,
            gain: 0.8,
        })
    }

    fn render(s: &mut Synth, secs: f32) -> Vec<f32> {
        let mut v = vec![0.0; (secs * s.sample_rate()) as usize * 2];
        s.render(&mut v);
        v
    }

    #[test]
    fn every_sound_is_audible_finite_and_ends_quietly() {
        let all = [
            Sound::Pluck,
            Sound::Fin,
            Sound::Rst,
            Sound::Bell,
            Sound::Trill,
            Sound::Splash,
            Sound::HiHat,
            Sound::Tom,
            Sound::Cymbal,
            Sound::Cricket,
            Sound::Earcon,
            Sound::FileIn,
            Sound::FileOut,
            Sound::Arp,
            Sound::Chime,
        ];
        for snd in all {
            let mut s = synth();
            s.handle(hit(snd, 443));
            let out = render(&mut s, 7.0);
            let peak = out.iter().fold(0.0f32, |a, x| a.max(x.abs()));
            assert!(out.iter().all(|x| x.is_finite()), "{snd:?}");
            assert!(peak > 0.005, "{snd:?} silent: {peak}");
            assert!(peak <= CEILING + 1e-3, "{snd:?} peak {peak}");
            assert_eq!(s.active_voices(), 0, "{snd:?} still sounding");
            // Click check: the note starts from silence on the grid and the
            // envelope never jumps.
            assert!(out[0].abs() < 1e-6);
            let edge = 1.0 / (dsp::MIN_EDGE * s.sample_rate()) + 1e-4;
            assert!(
                s.stats.max_env_step <= edge,
                "{snd:?} env step {}",
                s.stats.max_env_step
            );
        }
    }

    #[test]
    fn hits_land_on_the_grid() {
        let mut s = synth();
        // Advance a little off the grid, then hit.
        let _ = render(&mut s, 0.05);
        s.handle(hit(Sound::Pluck, 22));
        let out = render(&mut s, 0.5);
        let first = out.iter().position(|x| x.abs() > 1e-4).unwrap() / 2;
        let step = Grid {
            bpm: 112.0,
            sr: 48_000.0,
        }
        .step_samples();
        let abs = first + (0.05 * 48_000.0) as usize;
        let off = (abs as f64 / step).fract() * step;
        // The reverb pre-delay and the limiter look-ahead come on top.
        assert!(
            off < 200.0 || step - off < 2.0,
            "onset {abs} off grid by {off}"
        );
    }

    #[test]
    fn overload_is_sampled_and_polyphony_capped() {
        let mut s = synth();
        for round in 0..50 {
            for k in 0..200u32 {
                s.handle(hit(
                    if k % 3 == 0 {
                        Sound::Bell
                    } else {
                        Sound::Pluck
                    },
                    k + round,
                ));
            }
            let _ = render(&mut s, 0.03);
        }
        let out = render(&mut s, 3.0);
        assert!(s.stats.max_active <= MAX_VOICES);
        assert!(s.stats.sampled_out > 5_000, "{:?}", s.stats);
        // ~33 sixteenths in 4.5 s, at most MAX_PER_STEP new notes each and
        // one note of a kind per step: every step with hits plays.
        assert!(s.stats.played >= 10, "{:?}", s.stats);
        assert!(s.stats.played as usize <= 34 * MAX_PER_STEP);
        assert!(s.stats.stolen > 0 || s.stats.max_active < MAX_VOICES);
        assert!(
            out.iter()
                .all(|x| x.is_finite() && x.abs() <= CEILING + 1e-3)
        );
        let edge = 1.0 / (dsp::MIN_EDGE * 48_000.0) + 1e-4;
        assert!(s.stats.max_env_step <= edge, "{}", s.stats.max_env_step);
    }

    #[test]
    fn mute_fades_out_and_pad_follows_throughput() {
        let mut s = synth();
        s.handle(Msg::Level {
            total_mbps: 80.0,
            plain_mbps: 0.0,
            dominant: crate::Category::Web as u8,
            second: crate::NO_CATEGORY,
            phase: 3,
        });
        let out = render(&mut s, 3.0);
        let tail = &out[out.len() - 48_000..];
        let rms = (tail.iter().map(|x| x * x).sum::<f32>() / tail.len() as f32).sqrt();
        assert!(rms > 0.005, "pad silent: {rms}");
        s.handle(Msg::Mute(true));
        let out = render(&mut s, 1.0);
        // The first samples continue smoothly, the end is silent.
        let d = out
            .windows(2)
            .map(|w| (w[1] - w[0]).abs())
            .fold(0.0f32, f32::max);
        assert!(d < 0.2, "jump {d}");
        assert!(out[out.len() - 2..].iter().all(|x| x.abs() < 1e-4));
    }

    #[test]
    fn scale_changes_the_pitches() {
        let freqs = |sc| {
            let mut s = Synth::new(SynthConfig {
                scale: sc,
                ..Default::default()
            });
            let mut v = Vec::new();
            for k in 0..200u32 {
                s.play(Hit {
                    sound: Sound::Pluck,
                    key: k,
                    pan: 0.0,
                    gain: 0.5,
                });
                for v2 in s.voices.iter_mut() {
                    if let Some(st) = v2.next.take() {
                        v.push((12.0 * (st.f / 110.0).log2()).round() as i32);
                    }
                }
            }
            v
        };
        for sc in [Scale::MinorPentatonic, Scale::Dorian, Scale::Phrygian] {
            let semis = freqs(sc);
            assert!(semis.iter().all(|&x| sc.contains(x)), "{sc:?}");
        }
    }
}
