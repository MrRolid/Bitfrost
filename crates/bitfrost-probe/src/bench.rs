//! `bitfrost bench file.pcap` (SPEC 6): classifier throughput and latency.
//!
//! The file is loaded into memory first (I/O is not measured). Each pass
//! starts with an empty flow table. Throughput is measured over whole passes
//! without per-packet clock reads; the per-packet distribution (median,
//! p99) times each packet individually and subtracts the measured cost of
//! reading the clock.

use std::hint::black_box;
use std::path::Path;
use std::time::Instant;

use anyhow::{Result, bail};
use bitfrost_core::classifier::{Classifier, Config, RawPacket};
use bitfrost_core::parse::{self, LinkDir};
use bitfrost_core::{VisualClass, classify};

use crate::pcap::PcapReader;

pub struct Loaded {
    pub recs: Vec<(u64, u32, u32, usize, usize)>,
    pub data: Vec<u8>,
}

pub fn load(path: &Path) -> Result<Loaded> {
    let mut r = PcapReader::open(path)?;
    let mut l = Loaded {
        recs: Vec::new(),
        data: Vec::new(),
    };
    while let Some(rec) = r.next_record()? {
        l.recs.push((
            rec.ts_ns,
            rec.linktype,
            rec.wire_len,
            l.data.len(),
            rec.data.len(),
        ));
        l.data.extend_from_slice(rec.data);
    }
    if l.recs.is_empty() {
        bail!("{}: no packets", path.display());
    }
    Ok(l)
}

#[derive(Clone, Debug)]
pub struct BenchReport {
    pub packets: usize,
    pub bytes_captured: u64,
    pub passes: u32,
    pub flows: u64,
    pub parse_errors: u64,
    pub entropy_samples: u64,
    /// Whole-pass throughput (best pass).
    pub pps: f64,
    pub mean_ns: f64,
    pub parse_only_ns: f64,
    pub median_ns: f64,
    pub p90_ns: f64,
    pub p99_ns: f64,
    pub p999_ns: f64,
    pub max_ns: f64,
    pub timer_overhead_ns: f64,
    pub classes: Vec<(VisualClass, u64)>,
}

fn percentile(sorted: &[u32], p: f64) -> f64 {
    if sorted.is_empty() {
        return 0.0;
    }
    let i = ((sorted.len() - 1) as f64 * p).round() as usize;
    sorted[i] as f64
}

pub fn run(l: &Loaded, passes: u32) -> BenchReport {
    let passes = passes.max(1);
    let n = l.recs.len();
    let mut classes = [0u64; VisualClass::COUNT];
    // Warm-up pass + class statistics.
    let (flows, parse_errors, entropy_samples) = {
        let mut c = Classifier::new(Config::default());
        for &(ts, lt, wire, off, len) in &l.recs {
            if let Some(ev) = c.process(
                &RawPacket {
                    ts_ns: ts,
                    linktype: lt,
                    data: &l.data[off..off + len],
                    wire_len: wire,
                    dir: LinkDir::Unknown,
                    source_id: 0,
                },
                &mut |_| {},
            ) {
                classes[classify(&ev).index()] += 1;
            }
        }
        (
            c.flows().stats.created,
            c.stats.parse_errors,
            c.stats.entropy_samples,
        )
    };

    // Throughput: whole passes, no per-packet clock.
    let mut best = f64::MAX;
    for _ in 0..passes {
        let mut c = Classifier::new(Config::default());
        let t = Instant::now();
        for &(ts, lt, wire, off, len) in &l.recs {
            black_box(c.process(
                &RawPacket {
                    ts_ns: ts,
                    linktype: lt,
                    data: &l.data[off..off + len],
                    wire_len: wire,
                    dir: LinkDir::Unknown,
                    source_id: 0,
                },
                &mut |s| {
                    black_box(s);
                },
            ));
        }
        best = best.min(t.elapsed().as_nanos() as f64);
    }
    let mean_ns = best / n as f64;

    // Parse only (for reference).
    let t = Instant::now();
    for &(_, lt, wire, off, len) in &l.recs {
        let _ = black_box(parse::parse(lt, black_box(&l.data[off..off + len]), wire));
    }
    let parse_only_ns = t.elapsed().as_nanos() as f64 / n as f64;

    // Clock overhead: median of back-to-back reads.
    let mut over: Vec<u32> = (0..20_000)
        .map(|_| {
            let a = Instant::now();
            let b = Instant::now();
            (b - a).as_nanos() as u32
        })
        .collect();
    over.sort_unstable();
    let timer = percentile(&over, 0.5);

    // Per-packet latency distribution.
    let mut lat: Vec<u32> = Vec::with_capacity(n * passes as usize);
    for _ in 0..passes {
        let mut c = Classifier::new(Config::default());
        for &(ts, lt, wire, off, len) in &l.recs {
            let d = &l.data[off..off + len];
            let a = Instant::now();
            black_box(c.process(
                &RawPacket {
                    ts_ns: ts,
                    linktype: lt,
                    data: d,
                    wire_len: wire,
                    dir: LinkDir::Unknown,
                    source_id: 0,
                },
                &mut |s| {
                    black_box(s);
                },
            ));
            let e = a.elapsed().as_nanos() as f64 - timer;
            lat.push(e.max(0.0) as u32);
        }
    }
    lat.sort_unstable();

    let mut cls: Vec<(VisualClass, u64)> = VisualClass::ALL
        .iter()
        .map(|&v| (v, classes[v.index()]))
        .filter(|&(_, c)| c > 0)
        .collect();
    cls.sort_by_key(|a| std::cmp::Reverse(a.1));

    BenchReport {
        packets: n,
        bytes_captured: l.data.len() as u64,
        passes,
        flows,
        parse_errors,
        entropy_samples,
        pps: 1e9 / mean_ns,
        mean_ns,
        parse_only_ns,
        median_ns: percentile(&lat, 0.5),
        p90_ns: percentile(&lat, 0.9),
        p99_ns: percentile(&lat, 0.99),
        p999_ns: percentile(&lat, 0.999),
        max_ns: lat.last().copied().unwrap_or(0) as f64,
        timer_overhead_ns: timer,
        classes: cls,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fixtures;

    #[test]
    fn bench_runs_on_generated_capture() {
        let dir = std::env::temp_dir().join(format!("bitfrost-bench-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let p = dir.join("b.pcap");
        fixtures::write_pcap(&p, &fixtures::office(4, 1.0, 1.0)).unwrap();
        let l = load(&p).unwrap();
        let r = run(&l, 1);
        std::fs::remove_dir_all(&dir).unwrap();
        assert_eq!(r.packets, l.recs.len());
        assert!(r.pps > 0.0 && r.median_ns <= r.p99_ns && r.p99_ns <= r.max_ns);
        assert_eq!(r.parse_errors, 0);
        assert!(r.classes.len() >= 6);
    }
}
