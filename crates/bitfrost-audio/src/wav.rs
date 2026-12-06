//! WAV writer (16-bit PCM, TPDF dither) and a small analysis used by
//! `audio-render` and the tests.

use std::io::{self, Write};
use std::path::Path;

use crate::dsp::Noise;

/// Write interleaved stereo f32 as 16-bit PCM WAV.
pub fn write_wav(path: &Path, sample_rate: u32, stereo: &[f32]) -> io::Result<()> {
    let mut f = io::BufWriter::new(std::fs::File::create(path)?);
    write_wav_to(&mut f, sample_rate, stereo)?;
    f.flush()
}

pub fn write_wav_to(w: &mut impl Write, sample_rate: u32, stereo: &[f32]) -> io::Result<()> {
    let channels = 2u16;
    let bits = 16u16;
    let data_len = (stereo.len() * 2) as u32;
    let block = channels * bits / 8;
    w.write_all(b"RIFF")?;
    w.write_all(&(36 + data_len).to_le_bytes())?;
    w.write_all(b"WAVEfmt ")?;
    w.write_all(&16u32.to_le_bytes())?;
    w.write_all(&1u16.to_le_bytes())?; // PCM
    w.write_all(&channels.to_le_bytes())?;
    w.write_all(&sample_rate.to_le_bytes())?;
    w.write_all(&(sample_rate * block as u32).to_le_bytes())?;
    w.write_all(&block.to_le_bytes())?;
    w.write_all(&bits.to_le_bytes())?;
    w.write_all(b"data")?;
    w.write_all(&data_len.to_le_bytes())?;
    let mut rng = Noise::new(0x000d_17e7);
    let mut buf = Vec::with_capacity(stereo.len() * 2);
    for &x in stereo {
        // TPDF dither of one LSB; digital silence stays digital silence.
        let d = if x == 0.0 {
            0.0
        } else {
            (rng.unit() - rng.unit()) / 32_768.0
        };
        let v = ((x + d).clamp(-1.0, 1.0) * 32_767.0).round() as i16;
        buf.extend_from_slice(&v.to_le_bytes());
    }
    w.write_all(&buf)
}

/// Read back a file written by [`write_wav`] (tests).
pub fn read_wav16(bytes: &[u8]) -> Option<(u32, Vec<f32>)> {
    if bytes.len() < 44 || &bytes[0..4] != b"RIFF" || &bytes[8..16] != b"WAVEfmt " {
        return None;
    }
    let sr = u32::from_le_bytes(bytes[24..28].try_into().ok()?);
    let len = u32::from_le_bytes(bytes[40..44].try_into().ok()?) as usize;
    let data = bytes.get(44..44 + len)?;
    let (pairs, _) = data.as_chunks::<2>();
    Some((
        sr,
        pairs
            .iter()
            .map(|b| i16::from_le_bytes(*b) as f32 / 32_768.0)
            .collect(),
    ))
}

#[derive(Clone, Copy, Debug, Default)]
pub struct Analysis {
    pub seconds: f32,
    pub peak: f32,
    pub peak_dbfs: f32,
    pub rms_dbfs: f32,
    pub nan: usize,
    /// Share of 100 ms windows quieter than -60 dBFS.
    pub silent_windows: f32,
    /// Largest sample-to-sample step at the very start / end of the file.
    pub edge_step: f32,
    pub left_rms: f32,
    pub right_rms: f32,
}

pub fn analyze(stereo: &[f32], sample_rate: u32) -> Analysis {
    let db = |x: f32| 20.0 * x.max(1e-9).log10();
    let mut a = Analysis {
        seconds: stereo.len() as f32 / 2.0 / sample_rate as f32,
        ..Default::default()
    };
    let mut sum = 0.0f64;
    let (mut sl, mut sr) = (0.0f64, 0.0f64);
    for (i, &x) in stereo.iter().enumerate() {
        if !x.is_finite() {
            a.nan += 1;
            continue;
        }
        a.peak = a.peak.max(x.abs());
        sum += (x * x) as f64;
        if i % 2 == 0 {
            sl += (x * x) as f64;
        } else {
            sr += (x * x) as f64;
        }
    }
    let n = stereo.len().max(1) as f64;
    a.peak_dbfs = db(a.peak);
    a.rms_dbfs = db((sum / n).sqrt() as f32);
    a.left_rms = (sl / (n / 2.0)).sqrt() as f32;
    a.right_rms = (sr / (n / 2.0)).sqrt() as f32;
    let win = (sample_rate as usize / 10) * 2;
    let mut quiet = 0;
    let mut total = 0;
    for w in stereo.chunks(win.max(2)) {
        let r = (w.iter().map(|x| x * x).sum::<f32>() / w.len() as f32).sqrt();
        total += 1;
        if r < 1e-3 {
            quiet += 1;
        }
    }
    a.silent_windows = quiet as f32 / total.max(1) as f32;
    let edge = 64.min(stereo.len() / 2);
    let mut step = stereo.first().map_or(0.0, |x| x.abs());
    step = step.max(stereo.last().map_or(0.0, |x| x.abs()));
    for w in stereo[..edge * 2].windows(3) {
        step = step.max((w[2] - w[0]).abs());
    }
    for w in stereo[stereo.len() - edge * 2..].windows(3) {
        step = step.max((w[2] - w[0]).abs());
    }
    a.edge_step = step;
    a
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wav_round_trip() {
        let x: Vec<f32> = (0..2000).map(|i| (i as f32 * 0.01).sin() * 0.5).collect();
        let mut v = Vec::new();
        write_wav_to(&mut v, 48_000, &x).unwrap();
        assert_eq!(v.len(), 44 + x.len() * 2);
        let (sr, y) = read_wav16(&v).unwrap();
        assert_eq!(sr, 48_000);
        assert!(x.iter().zip(&y).all(|(a, b)| (a - b).abs() < 1e-3));
    }
}
