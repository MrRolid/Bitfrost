//! Payload classification (SPEC 2.3): magic bytes, Shannon entropy via a
//! precomputed `c * log2(c)` table (no float `log` in the hot path), a
//! chi-square uniformity test, printable ASCII ratio and UTF-8 validity.
//!
//! Entropy thresholds from the spec (5 and 7.2 bits per byte) assume long
//! samples. A sample of N bytes cannot exceed log2(N) bits and random data of
//! N bytes has a known expected entropy, so the thresholds are scaled by the
//! exact expected entropy of uniform random data of the same length
//! (computed once from the binomial distribution).

use std::sync::OnceLock;

use crate::event::class;

/// Largest sample analysed at once.
pub const MAX_SAMPLE: usize = 2048;

struct Tables {
    /// c * log2(c)
    clog: Vec<f32>,
    /// log2(n)
    log2: Vec<f32>,
    /// Expected Shannon entropy (bits/byte) of n uniform random bytes.
    rand_h: Vec<f32>,
}

fn tables() -> &'static Tables {
    static T: OnceLock<Tables> = OnceLock::new();
    T.get_or_init(|| {
        let n = MAX_SAMPLE + 1;
        let clog = (0..n)
            .map(|c| {
                if c < 2 {
                    0.0
                } else {
                    (c as f64 * (c as f64).log2()) as f32
                }
            })
            .collect();
        let log2 = (0..n)
            .map(|c| {
                if c == 0 {
                    0.0
                } else {
                    (c as f64).log2() as f32
                }
            })
            .collect();
        let rand_h = (0..n)
            .map(|len| expected_random_entropy(len) as f32)
            .collect();
        Tables { clog, log2, rand_h }
    })
}

/// E[H] for `n` i.i.d. uniform bytes: log2 n - 256/n * E[c log2 c], with
/// c ~ Binomial(n, 1/256).
fn expected_random_entropy(n: usize) -> f64 {
    if n < 2 {
        return 0.0;
    }
    let nf = n as f64;
    let p: f64 = 1.0 / 256.0;
    let q = 1.0 - p;
    // pmf(0) = q^n, then pmf(k+1) = pmf(k) * (n-k)/(k+1) * p/q
    let mut pmf = q.powf(nf);
    let mut e = 0.0;
    for k in 0..n {
        let kf = k as f64;
        if k >= 2 {
            e += pmf * kf * kf.log2();
        }
        pmf *= (nf - kf) / (kf + 1.0) * (p / q);
        if k > 8 && pmf < 1e-18 {
            break;
        }
    }
    nf.log2() - 256.0 / nf * e
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Verdict {
    /// One of `event::class::*`.
    pub class: u8,
    /// 0-255.
    pub confidence: u8,
    /// Shannon entropy scaled 0-255 = 0-8 bits/byte.
    pub entropy: u8,
    pub bits: f32,
    /// Entropy relative to random data of the same length (1.0 = random).
    pub rel: f32,
    /// Chi-square z-score against uniform (≈ N(0,1) for random data).
    pub chi_z: f32,
    pub printable: f32,
}

impl Verdict {
    pub const EMPTY: Verdict = Verdict {
        class: class::UNKNOWN,
        confidence: 0,
        entropy: 0,
        bits: 0.0,
        rel: 0.0,
        chi_z: 0.0,
        printable: 0.0,
    };
}

/// Known file signatures (SPEC 2.3 point 5).
pub fn magic(d: &[u8]) -> Option<u8> {
    let s = |m: &[u8]| d.starts_with(m);
    if s(&[0xff, 0xd8, 0xff])
        || s(&[0x89, b'P', b'N', b'G'])
        || s(b"GIF87a")
        || s(b"GIF89a")
        || s(b"%PDF")
        || s(b"OggS")
        || s(b"ID3")
        || s(&[0x1a, 0x45, 0xdf, 0xa3])
        || (d.len() >= 8 && &d[4..8] == b"ftyp")
        || (d.len() >= 12
            && s(b"RIFF")
            && (&d[8..12] == b"WEBP" || &d[8..12] == b"WAVE" || &d[8..12] == b"AVI "))
    {
        return Some(class::MEDIA);
    }
    if s(&[0x1f, 0x8b])
        || s(&[b'P', b'K', 3, 4])
        || s(&[0x28, 0xb5, 0x2f, 0xfd])
        || s(&[0xfd, b'7', b'z', b'X', b'Z', 0])
        || s(b"BZh")
        || s(&[b'7', b'z', 0xbc, 0xaf, 0x27, 0x1c])
    {
        return Some(class::COMPRESSED);
    }
    None
}

#[inline]
fn is_printable(b: u8) -> bool {
    (0x20..0x7f).contains(&b) || b == b'\n' || b == b'\r' || b == b'\t'
}

/// Shannon entropy in bits/byte (table based).
pub fn shannon(d: &[u8]) -> f32 {
    let d = &d[..d.len().min(MAX_SAMPLE)];
    if d.len() < 2 {
        return 0.0;
    }
    let mut counts = [0u16; 256];
    for &b in d {
        counts[b as usize] += 1;
    }
    entropy_from_counts(&counts, d.len())
}

fn entropy_from_counts(counts: &[u16; 256], n: usize) -> f32 {
    let t = tables();
    let mut s = 0.0f32;
    for &c in counts {
        s += t.clog[c as usize];
    }
    (t.log2[n] - s / n as f32).max(0.0)
}

/// Classify a payload sample (at most `MAX_SAMPLE` bytes are used).
pub fn analyze(sample: &[u8]) -> Verdict {
    let d = &sample[..sample.len().min(MAX_SAMPLE)];
    let n = d.len();
    if n == 0 {
        return Verdict::EMPTY;
    }
    let t = tables();
    let mut counts = [0u16; 256];
    let mut printable = 0usize;
    for &b in d {
        counts[b as usize] += 1;
        printable += is_printable(b) as usize;
    }
    let bits = if n < 2 {
        0.0
    } else {
        entropy_from_counts(&counts, n)
    };
    let rand_h = t.rand_h[n].max(1e-3);
    let rel = bits / rand_h;
    // chi^2 = sum (c - E)^2 / E = 256/n * sum c^2 - n
    let mut sq = 0u64;
    for &c in &counts {
        sq += (c as u64) * (c as u64);
    }
    let chi = 256.0 * sq as f32 / n as f32 - n as f32;
    let sd = (510.0 * (1.0 - 1.0 / n as f32)).max(1.0).sqrt();
    let chi_z = (chi - 255.0) / sd;
    let pr = printable as f32 / n as f32;
    let entropy = (bits * 32.0).round().clamp(0.0, 255.0) as u8;
    let mut v = Verdict {
        class: class::UNKNOWN,
        confidence: 0,
        entropy,
        bits,
        rel,
        chi_z,
        printable: pr,
    };

    if let Some(c) = magic(d) {
        v.class = c;
        v.confidence = 240;
        return v;
    }
    // Readable text: mostly printable and valid UTF-8 (allow a code point cut
    // at the end of the sample).
    let valid = match std::str::from_utf8(d) {
        Ok(s) => Some(s),
        Err(e) if e.error_len().is_none() => std::str::from_utf8(&d[..e.valid_up_to()]).ok(),
        Err(_) => None,
    };
    // Non-ASCII text (Czech, ...): count printable characters, not bytes.
    let mut pr = pr;
    if pr < 0.85
        && pr > 0.4
        && let Some(s) = valid
    {
        let (mut chars, mut ok) = (0usize, 0usize);
        for c in s.chars() {
            chars += 1;
            ok += (!c.is_control() || c == '\n' || c == '\r' || c == '\t') as usize;
        }
        if chars > 0 {
            pr = ok as f32 / chars as f32;
        }
    }
    if n >= 4 && pr >= 0.85 && valid.is_some() {
        v.class = class::PLAIN_TEXT;
        v.confidence = (130.0 + 125.0 * ((pr - 0.85) / 0.15)).min(255.0) as u8;
        return v;
    }
    // Sample-length-aware thresholds: 5/8 and 7.2/8 of the random level.
    let lo = 5.0 / 8.0;
    let hi = 0.9;
    let len_conf = (n as f32 / 256.0).min(1.0);
    if rel < lo {
        v.class = if pr >= 0.6 {
            class::PLAIN_TEXT
        } else {
            class::PLAIN_BINARY
        };
        v.confidence = (80.0 + 140.0 * len_conf) as u8;
    } else if rel < hi {
        v.class = class::PLAIN_BINARY;
        v.confidence = (60.0 + 120.0 * len_conf) as u8;
    } else if n < 48 {
        // Too short to tell encrypted from compressed.
        v.class = class::UNKNOWN_HIGH_ENTROPY;
        v.confidence = (60.0 * len_conf + 40.0) as u8;
    } else if chi_z < 3.0 {
        // Indistinguishable from uniform: probably encrypted.
        v.class = class::ENCRYPTED;
        v.confidence = (90.0 + 150.0 * len_conf * (1.0 - (chi_z.max(0.0) / 3.0) * 0.5)) as u8;
    } else if chi_z > 6.0 {
        v.class = class::COMPRESSED;
        v.confidence = (90.0 + 130.0 * len_conf).min(255.0) as u8;
    } else {
        v.class = class::UNKNOWN_HIGH_ENTROPY;
        v.confidence = (50.0 + 80.0 * len_conf) as u8;
    }
    v
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Rng;
    use std::io::Write;

    fn random(n: usize, seed: u64) -> Vec<u8> {
        let mut v = vec![0; n];
        Rng::new(seed).fill(&mut v);
        v
    }

    const TEXT: &str = "Lorem ipsum dolor sit amet, consectetur adipiscing elit. Bitfrost is a rainbow bridge between worlds, \
        along which the data flows. GET /index.html HTTP/1.1\r\nHost: intranet.corp.local\r\nUser-Agent: curl/8.11\r\n\r\n\
        The quick brown fox jumps over the lazy dog. Pack my box with five dozen liquor jugs. ";

    fn gzip(data: &[u8]) -> Vec<u8> {
        let mut e = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::best());
        e.write_all(data).unwrap();
        e.finish().unwrap()
    }

    fn deflate(data: &[u8]) -> Vec<u8> {
        let mut e = flate2::write::DeflateEncoder::new(Vec::new(), flate2::Compression::best());
        e.write_all(data).unwrap();
        e.finish().unwrap()
    }

    /// Varied, non-repetitive English-ish text so deflate output is not tiny.
    fn long_text(n: usize) -> Vec<u8> {
        let words = [
            "packet", "flow", "entropy", "matrix", "rain", "bridge", "kernel", "socket", "frame",
            "header", "payload", "router", "switch", "office", "screen", "glyph", "column",
            "stream", "cipher", "plain", "compress", "random", "sample", "window", "buffer",
            "thread", "queue", "render", "shader", "bloom",
        ];
        let mut r = Rng::new(99);
        let mut s = String::new();
        while s.len() < n {
            s.push_str(r.pick(&words));
            s.push(if r.chance(0.1) { '.' } else { ' ' });
            if r.chance(0.05) {
                s.push_str(&format!("{} ", r.below(100000)));
            }
        }
        s.into_bytes()
    }

    #[test]
    fn table_entropy_matches_float() {
        for (seed, n) in [(1u64, 16usize), (2, 256), (3, 2048)] {
            let d = random(n, seed);
            let mut counts = [0usize; 256];
            d.iter().for_each(|&b| counts[b as usize] += 1);
            let exact: f64 = counts
                .iter()
                .filter(|&&c| c > 0)
                .map(|&c| {
                    let p = c as f64 / n as f64;
                    -p * p.log2()
                })
                .sum();
            assert!((shannon(&d) as f64 - exact).abs() < 1e-3, "n={n}");
        }
    }

    #[test]
    fn expected_random_entropy_is_sane() {
        let t = tables();
        assert!(
            t.rand_h[256] > 7.0 && t.rand_h[256] < 7.3,
            "{}",
            t.rand_h[256]
        );
        assert!(t.rand_h[2048] > 7.85);
        assert!(t.rand_h[16] < 4.0);
        // Empirical mean over random samples agrees with the formula.
        let mean: f32 = (0..64).map(|s| shannon(&random(256, s))).sum::<f32>() / 64.0;
        assert!(
            (mean - t.rand_h[256]).abs() < 0.03,
            "{mean} vs {}",
            t.rand_h[256]
        );
    }

    #[test]
    fn random_is_encrypted() {
        let mut enc = 0;
        for s in 0..50 {
            let v = analyze(&random(256, s));
            assert!(v.rel > 0.9);
            assert_ne!(v.class, class::COMPRESSED, "seed {s}: {v:?}");
            enc += (v.class == class::ENCRYPTED) as u32;
        }
        assert!(
            enc >= 45,
            "only {enc}/50 random samples classified as encrypted"
        );
        assert_eq!(analyze(&random(2048, 7)).class, class::ENCRYPTED);
    }

    #[test]
    fn text_is_plain() {
        let v = analyze(TEXT.as_bytes());
        assert_eq!(v.class, class::PLAIN_TEXT);
        assert!(v.bits < 5.0, "{}", v.bits);
        assert!(v.confidence > 200);
        // Non-ASCII UTF-8 text too.
        let v =
            analyze("Zwölf Boxkämpfer jagen Viktor quer über den großen Sylter Deich.".as_bytes());
        assert_eq!(v.class, class::PLAIN_TEXT);
    }

    #[test]
    fn gzip_and_jpeg_by_magic() {
        let gz = gzip(&long_text(4000));
        assert_eq!(analyze(&gz).class, class::COMPRESSED);
        let jpeg = crate::pktgen::jpeg_chunk(400, &mut Rng::new(5));
        assert_eq!(analyze(&jpeg).class, class::MEDIA);
        assert_eq!(magic(b"\x89PNG\r\n\x1a\n"), Some(class::MEDIA));
        assert_eq!(magic(&[0x28, 0xb5, 0x2f, 0xfd, 0]), Some(class::COMPRESSED));
        assert_eq!(magic(b"hello"), None);
    }

    #[test]
    fn headerless_deflate_is_high_entropy_but_not_text() {
        let z = deflate(&long_text(20000));
        assert!(z.len() > 2048);
        // A long window shows the non-uniformity of deflate output.
        let v = analyze(&z[100..100 + 2048]);
        assert!(v.rel > 0.9, "{v:?}");
        assert!(
            v.class == class::COMPRESSED || v.class == class::UNKNOWN_HIGH_ENTROPY,
            "deflate 2048 B classified as {v:?}"
        );
        // Random of the same size stays well within the uniform band.
        assert!(analyze(&random(2048, 3)).chi_z < 3.0);
        assert!(v.chi_z > analyze(&random(2048, 3)).chi_z);
    }

    #[test]
    fn binary_structure() {
        // Zero-heavy struct-like data.
        let mut d = vec![0u8; 256];
        for (i, b) in d.iter_mut().enumerate() {
            if i % 8 == 0 {
                *b = (i / 8) as u8;
            }
            if i % 16 == 5 {
                *b = 0x80 | (i as u8);
            }
        }
        let v = analyze(&d);
        assert_eq!(v.class, class::PLAIN_BINARY, "{v:?}");
    }

    #[test]
    fn short_and_empty_samples() {
        assert_eq!(analyze(&[]).class, class::UNKNOWN);
        let v = analyze(&random(24, 1));
        assert_ne!(
            v.class,
            class::ENCRYPTED,
            "24 B is too short to call it encrypted: {v:?}"
        );
        assert_eq!(analyze(b"GET / HTTP/1.1").class, class::PLAIN_TEXT);
    }
}
