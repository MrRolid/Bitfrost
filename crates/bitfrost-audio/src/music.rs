//! Musical rules (SPEC 4): every pitch comes from the scale, every onset
//! from the rhythmic grid.

/// Scale; intervals in semitones from the root.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Scale {
    #[default]
    MinorPentatonic,
    Dorian,
    Phrygian,
}

impl Scale {
    pub fn intervals(self) -> &'static [i32] {
        match self {
            Scale::MinorPentatonic => &[0, 3, 5, 7, 10],
            Scale::Dorian => &[0, 2, 3, 5, 7, 9, 10],
            Scale::Phrygian => &[0, 1, 3, 5, 7, 8, 10],
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Scale::MinorPentatonic => "minor_pentatonic",
            Scale::Dorian => "dorian",
            Scale::Phrygian => "phrygian",
        }
    }

    pub fn parse(s: &str) -> Option<Scale> {
        match s
            .trim()
            .to_ascii_lowercase()
            .replace(['-', ' '], "_")
            .as_str()
        {
            "minor_pentatonic" | "pentatonic" => Some(Scale::MinorPentatonic),
            "dorian" => Some(Scale::Dorian),
            "phrygian" => Some(Scale::Phrygian),
            _ => None,
        }
    }

    pub fn size(self) -> i32 {
        self.intervals().len() as i32
    }

    /// Semitones above the root of scale degree `d` (any integer; negative
    /// degrees go below the root).
    pub fn semis(self, d: i32) -> i32 {
        let n = self.size();
        let oct = d.div_euclid(n);
        oct * 12 + self.intervals()[d.rem_euclid(n) as usize]
    }

    /// The scale tone at or below `semi` (semitones from the root).
    pub fn snap_down(self, semi: i32) -> i32 {
        let oct = semi.div_euclid(12);
        let pc = semi.rem_euclid(12);
        let mut best = self.intervals()[0];
        for &i in self.intervals() {
            if i <= pc {
                best = i;
            }
        }
        oct * 12 + best
    }

    pub fn contains(self, semi: i32) -> bool {
        self.intervals().contains(&semi.rem_euclid(12))
    }
}

/// Root of everything: A (MIDI 45 = 110 Hz).
pub const ROOT_MIDI: i32 = 45;

pub fn midi_hz(m: f32) -> f32 {
    440.0 * 2f32.powf((m - 69.0) / 12.0)
}

/// Frequency of `semi` semitones above the root.
pub fn semi_hz(semi: i32) -> f32 {
    midi_hz((ROOT_MIDI + semi) as f32)
}

/// Deterministic 32-bit mix (pitch from port numbers and name hashes).
pub fn mix32(mut x: u32) -> u32 {
    x ^= x >> 16;
    x = x.wrapping_mul(0x7feb_352d);
    x ^= x >> 15;
    x = x.wrapping_mul(0x846c_a68b);
    x ^= x >> 16;
    x
}

/// FNV-1a of a string (DNS names, file paths).
pub fn hash_str(s: &str) -> u32 {
    let mut h = 0x811c_9dc5u32;
    for b in s.bytes() {
        h ^= b as u32;
        h = h.wrapping_mul(0x0100_0193);
    }
    h
}

/// Rhythmic grid: tempo in BPM, sixteenth notes.
#[derive(Clone, Copy, Debug)]
pub struct Grid {
    pub bpm: f32,
    pub sr: f32,
}

impl Grid {
    pub fn step_samples(&self) -> f64 {
        self.sr as f64 * 60.0 / self.bpm.clamp(40.0, 240.0) as f64 / 4.0
    }

    pub fn step_secs(&self) -> f32 {
        60.0 / self.bpm.clamp(40.0, 240.0) / 4.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn degrees_stay_in_scale() {
        for sc in [Scale::MinorPentatonic, Scale::Dorian, Scale::Phrygian] {
            for d in -20..40 {
                assert!(sc.contains(sc.semis(d)), "{sc:?} {d}");
                assert!(sc.semis(d + 1) > sc.semis(d));
            }
            for s in -30..30 {
                let t = sc.snap_down(s);
                assert!(t <= s && s - t < 3 && sc.contains(t), "{sc:?} {s} -> {t}");
            }
        }
        assert_eq!(Scale::MinorPentatonic.semis(5), 12);
        assert_eq!(Scale::MinorPentatonic.semis(-1), -2);
    }

    #[test]
    fn parse_names_and_grid() {
        assert_eq!(
            Scale::parse("minor_pentatonic"),
            Some(Scale::MinorPentatonic)
        );
        assert_eq!(Scale::parse("Dorian"), Some(Scale::Dorian));
        assert_eq!(Scale::parse("phrygian"), Some(Scale::Phrygian));
        assert_eq!(Scale::parse("lydian"), None);
        let g = Grid {
            bpm: 112.0,
            sr: 48_000.0,
        };
        assert!((g.step_samples() - 6428.571).abs() < 0.01);
        assert!((midi_hz(69.0) - 440.0).abs() < 1e-3);
        assert!((semi_hz(0) - 110.0).abs() < 1e-3);
    }
}
