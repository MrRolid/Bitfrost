//! Quality presets (rc5): Low, Medium, High, Ultra.
//!
//! A higher preset shows more of the real data – lower sampling ratios
//! (more payload points, comets, pulses and tracks from real events), a
//! longer real history in the trigram cube – and renders sharper (full
//! resolution, bloom, trails; Ultra renders at 1.5× and scales down, i.e.
//! supersampling anti-aliasing). It never adds an effect that is not bound
//! to data (SCENES 0.1).
//!
//! In the window the preset is chosen automatically from the GPU time
//! measured during the first seconds and steps down one level when the
//! frame rate stays below [`TARGET_FPS`]; the HUD says so. Settings can fix
//! a preset. Snapshots and tests use a fixed preset (deterministic).

use crate::renderer::Quality;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Preset {
    Low = 0,
    Medium = 1,
    #[default]
    High = 2,
    Ultra = 3,
}

/// Frames per second below which the automatic preset steps down.
pub const TARGET_FPS: f32 = 30.0;
/// The frame rate must stay below the target this long (seconds).
pub const LOW_FPS_HOLD_S: f64 = 5.0;
/// Frames measured at start for the automatic choice (after a warm-up).
pub const MEASURE_WARMUP: u32 = 30;
pub const MEASURE_FRAMES: u32 = 60;

impl Preset {
    pub const ALL: [Preset; 4] = [Preset::Low, Preset::Medium, Preset::High, Preset::Ultra];

    pub fn id(self) -> &'static str {
        match self {
            Preset::Low => "low",
            Preset::Medium => "medium",
            Preset::High => "high",
            Preset::Ultra => "ultra",
        }
    }

    /// Message id of the name ("quality-low", …).
    pub fn key(self) -> &'static str {
        match self {
            Preset::Low => "quality-low",
            Preset::Medium => "quality-medium",
            Preset::High => "quality-high",
            Preset::Ultra => "quality-ultra",
        }
    }

    pub fn parse(s: &str) -> Option<Preset> {
        match s.trim().to_ascii_lowercase().as_str() {
            "low" | "0" => Some(Preset::Low),
            "medium" | "med" | "1" => Some(Preset::Medium),
            "high" | "2" => Some(Preset::High),
            "ultra" | "3" => Some(Preset::Ultra),
            _ => None,
        }
    }

    pub fn from_index(i: u8) -> Preset {
        Preset::ALL[(i as usize).min(3)]
    }

    pub fn lower(self) -> Option<Preset> {
        (self as u8).checked_sub(1).map(Preset::from_index)
    }

    pub fn next(self) -> Preset {
        Preset::from_index((self as u8 + 1) % 4)
    }

    /// Render targets of the preset.
    pub fn render(self) -> Quality {
        match self {
            Preset::Low => Quality {
                scale: 0.5,
                bloom: false,
                trails: true,
            },
            Preset::Medium => Quality {
                scale: 0.75,
                bloom: true,
                trails: true,
            },
            Preset::High => Quality::FULL,
            Preset::Ultra => Quality {
                scale: 1.5,
                bloom: true,
                trails: true,
            },
        }
    }

    /// Share of the sampling budgets (points, comets, pulses, tracks per
    /// second): more of the real events are drawn on higher presets.
    pub fn budget(self) -> f32 {
        match self {
            Preset::Low => 0.4,
            Preset::Medium => 0.7,
            Preset::High => 1.0,
            Preset::Ultra => 1.6,
        }
    }

    /// How long a trigram point stays (real history, seconds).
    pub fn trigram_fade_s(self) -> f32 {
        match self {
            Preset::Low => 4.0,
            Preset::Medium => 6.0,
            Preset::High => 8.0,
            Preset::Ultra => 12.0,
        }
    }

    /// The preset for a measured GPU time per frame (ms) at High.
    pub fn for_gpu_ms(ms: f32) -> Preset {
        if ms < 5.0 {
            Preset::Ultra
        } else if ms < 11.0 {
            Preset::High
        } else if ms < 20.0 {
            Preset::Medium
        } else {
            Preset::Low
        }
    }
}

/// Why the current preset is in effect (HUD, Settings).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reason {
    /// Chosen in Settings / the config.
    Fixed,
    /// Automatic: still measuring.
    Measuring,
    /// Automatic: from the measured GPU time.
    Measured,
    /// Automatic: lowered because the frame rate stayed below the target.
    LowFps,
}

/// Automatic choice and step-down.
#[derive(Clone, Debug)]
pub struct Auto {
    pub preset: Preset,
    pub reason: Reason,
    auto: bool,
    frames: u32,
    gpu: Vec<f32>,
    wall: Vec<f32>,
    /// Seconds the frame rate has been below the target.
    low_for: f64,
    /// Wall seconds of the last second's window (fps estimate).
    win: (f64, u32),
    /// Lowest preset allowed to be chosen upward (reduced mode: Low).
    ceiling: Preset,
}

impl Auto {
    /// `fixed`: a preset from Settings (None = automatic). `reduced`: a
    /// software renderer or a weak adapter – the automatic choice starts and
    /// stays at Low.
    pub fn new(fixed: Option<Preset>, reduced: bool) -> Auto {
        let ceiling = if reduced { Preset::Low } else { Preset::Ultra };
        match fixed {
            Some(p) => Auto {
                preset: p,
                reason: Reason::Fixed,
                auto: false,
                frames: 0,
                gpu: Vec::new(),
                wall: Vec::new(),
                low_for: 0.0,
                win: (0.0, 0),
                ceiling,
            },
            None => Auto {
                preset: if reduced { Preset::Low } else { Preset::High },
                reason: Reason::Measuring,
                auto: true,
                frames: 0,
                gpu: Vec::with_capacity(MEASURE_FRAMES as usize),
                wall: Vec::with_capacity(MEASURE_FRAMES as usize),
                low_for: 0.0,
                win: (0.0, 0),
                ceiling,
            },
        }
    }

    pub fn automatic(&self) -> bool {
        self.auto
    }

    /// One frame: wall time and the GPU time (if the adapter measures it).
    /// Returns a new preset when it changes.
    pub fn frame(&mut self, wall_dt: f32, gpu_ms: Option<f32>) -> Option<Preset> {
        if !self.auto || !wall_dt.is_finite() || wall_dt <= 0.0 {
            return None;
        }
        self.frames += 1;
        if self.reason == Reason::Measuring {
            if self.frames > MEASURE_WARMUP {
                self.wall.push(wall_dt * 1000.0);
                if let Some(g) = gpu_ms {
                    self.gpu.push(g);
                }
            }
            if self.frames < MEASURE_WARMUP + MEASURE_FRAMES {
                return None;
            }
            self.reason = Reason::Measured;
            let want = if self.gpu.len() as u32 >= MEASURE_FRAMES / 2 {
                Preset::for_gpu_ms(median(&mut self.gpu))
            } else {
                // No GPU timestamps: the wall clock is capped by vsync, so
                // it can only tell a too slow frame rate.
                let ms = median(&mut self.wall);
                if ms > 1000.0 / 20.0 {
                    Preset::Low
                } else if ms > 1000.0 / TARGET_FPS {
                    Preset::Medium
                } else {
                    Preset::High
                }
            };
            let want = want.min(self.ceiling).max(Preset::Low);
            return (want != self.preset).then(|| {
                self.preset = want;
                want
            });
        }
        // Step down when the frame rate stays below the target.
        self.win.0 += wall_dt as f64;
        self.win.1 += 1;
        if self.win.0 >= 1.0 {
            let fps = self.win.1 as f64 / self.win.0;
            if fps < TARGET_FPS as f64 * 0.9 {
                self.low_for += self.win.0;
            } else {
                self.low_for = 0.0;
            }
            self.win = (0.0, 0);
            if self.low_for >= LOW_FPS_HOLD_S
                && let Some(p) = self.preset.lower()
            {
                self.low_for = 0.0;
                self.preset = p;
                self.reason = Reason::LowFps;
                return Some(p);
            }
        }
        None
    }

    /// A preset chosen in Settings (None = back to automatic).
    pub fn set(&mut self, fixed: Option<Preset>) {
        let reduced = self.ceiling == Preset::Low;
        let keep = self.preset;
        *self = Auto::new(fixed, reduced);
        if fixed.is_none() {
            // Automatic again: start from the current preset and measure.
            self.preset = keep.min(self.ceiling);
        }
    }
}

fn median(v: &mut [f32]) -> f32 {
    if v.is_empty() {
        return 0.0;
    }
    v.sort_by(|a, b| a.total_cmp(b));
    v[v.len() / 2]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn higher_presets_show_more_data_and_render_sharper() {
        for w in Preset::ALL.windows(2) {
            let (a, b) = (w[0], w[1]);
            assert!(b.budget() > a.budget());
            assert!(b.trigram_fade_s() > a.trigram_fade_s());
            assert!(b.render().scale >= a.render().scale);
            assert!(b.render().bloom >= a.render().bloom);
        }
        assert_eq!(Preset::High.render(), Quality::FULL);
        for p in Preset::ALL {
            assert_eq!(Preset::parse(p.id()), Some(p));
        }
    }

    #[test]
    fn automatic_choice_from_the_gpu_time() {
        let run = |ms: f32| {
            let mut a = Auto::new(None, false);
            let mut out = None;
            for _ in 0..MEASURE_WARMUP + MEASURE_FRAMES {
                if let Some(p) = a.frame(1.0 / 60.0, Some(ms)) {
                    out = Some(p);
                }
            }
            (a.preset, a.reason, out)
        };
        assert_eq!(run(3.0).0, Preset::Ultra);
        assert_eq!(run(8.0), (Preset::High, Reason::Measured, None));
        assert_eq!(run(15.0).0, Preset::Medium);
        assert_eq!(run(40.0).0, Preset::Low);
        // Reduced mode never goes up.
        let mut a = Auto::new(None, true);
        for _ in 0..200 {
            a.frame(1.0 / 60.0, Some(1.0));
        }
        assert_eq!(a.preset, Preset::Low);
        // A fixed preset never changes.
        let mut a = Auto::new(Some(Preset::Ultra), false);
        for _ in 0..2000 {
            assert_eq!(a.frame(0.2, Some(90.0)), None);
        }
        assert_eq!(a.preset, Preset::Ultra);
    }

    #[test]
    fn steps_down_after_five_seconds_below_the_target() {
        let mut a = Auto::new(None, false);
        for _ in 0..MEASURE_WARMUP + MEASURE_FRAMES {
            a.frame(1.0 / 60.0, Some(8.0));
        }
        assert_eq!(a.preset, Preset::High);
        // 20 fps for 4 s: not yet.
        let mut changed = None;
        for _ in 0..80 {
            changed = changed.or(a.frame(0.05, None));
        }
        assert_eq!(changed, None);
        // Two more seconds: one step down, the reason says why.
        for _ in 0..40 {
            changed = changed.or(a.frame(0.05, None));
        }
        assert_eq!(changed, Some(Preset::Medium));
        assert_eq!(a.reason, Reason::LowFps);
        // A good frame rate resets the count.
        for _ in 0..600 {
            assert_eq!(a.frame(1.0 / 60.0, None), None);
        }
        // Never below Low.
        for _ in 0..10_000 {
            a.frame(0.1, None);
        }
        assert_eq!(a.preset, Preset::Low);
    }
}
