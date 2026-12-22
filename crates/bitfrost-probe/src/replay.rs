//! Replay of pcap/pcapng files through the real classifier into a `Feed`
//! (SPEC 5.2 `bitfrost replay`). Two flavours: a background thread paced by
//! the wall clock (window) and a synchronous one driven by simulated time
//! (snapshot).

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use anyhow::{Context, Result, bail};
use bitfrost_core::classifier::{Classifier, Config, RawPacket};
use bitfrost_core::parse::{LinkDir, linktype};
use bitfrost_core::{SourceInfo, SourceKind};

use crate::feed::{self, Feed, FeedSink};
use crate::pcap::PcapReader;

/// Gaps in the capture longer than this (in capture time) are shortened so
/// the screen does not sit idle.
pub const MAX_GAP_NS: u64 = 1_000_000_000;

#[derive(Clone, Debug)]
pub struct ReplayOptions {
    pub speed: f64,
    /// Start again at the end of the file.
    pub looped: bool,
    /// Wait for a slow reader instead of dropping strings, so no Watcher
    /// note of a fast replay is lost (`bitfrost watch`).
    pub wait: bool,
    pub max_gap_ns: u64,
    /// Watcher settings (`[watch]`).
    pub watch: bitfrost_core::watch::WatchConfig,
}

impl Default for ReplayOptions {
    fn default() -> Self {
        ReplayOptions {
            speed: 1.0,
            looped: false,
            wait: false,
            max_gap_ns: MAX_GAP_NS,
            watch: Default::default(),
        }
    }
}

/// Maps capture timestamps to playback time (ns since start), compressing
/// long gaps and handling timestamps that go backwards.
#[derive(Clone, Debug, Default)]
pub struct Pacer {
    last_ts: Option<u64>,
    play_ns: f64,
    speed: f64,
    max_gap: u64,
}

impl Pacer {
    pub fn new(speed: f64, max_gap_ns: u64) -> Pacer {
        Pacer {
            last_ts: None,
            play_ns: 0.0,
            speed: if speed.is_finite() && speed > 0.0 {
                speed
            } else {
                1.0
            },
            max_gap: max_gap_ns.max(1),
        }
    }

    /// Playback time at which a packet with capture time `ts` is due.
    pub fn due(&mut self, ts: u64) -> u64 {
        if let Some(last) = self.last_ts {
            let gap = ts.saturating_sub(last).min(self.max_gap);
            self.play_ns += gap as f64 / self.speed;
        }
        self.last_ts = Some(ts);
        self.play_ns as u64
    }

    /// Continue after the end of the file (looping): small pause.
    pub fn restart(&mut self) {
        self.last_ts = None;
        self.play_ns += 200_000_000.0 / self.speed;
    }
}

fn file_label(path: &Path) -> String {
    path.file_name()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_else(|| path.display().to_string())
}

/// Opens the file once to validate it and collect the interfaces.
fn probe_file(path: &Path) -> Result<Vec<SourceInfo>> {
    let r = PcapReader::open(path)?;
    let mut r = r;
    // pcapng declares interfaces before their packets: read a little.
    for _ in 0..64 {
        if r.next_record()?.is_none() {
            break;
        }
    }
    let ifaces = r.interfaces();
    if ifaces.is_empty() {
        bail!("{}: file contains no interface", path.display());
    }
    if let Some(i) = ifaces.iter().find(|i| !linktype::is_supported(i.linktype)) {
        log::warn!(
            "{}: link type {} is not supported, its packets are only counted",
            path.display(),
            i.linktype
        );
    }
    let label = file_label(path);
    Ok(ifaces
        .iter()
        .enumerate()
        .take(255)
        .map(|(i, f)| SourceInfo {
            id: i as u8,
            name: match (&f.name, ifaces.len()) {
                (Some(n), _) => format!("{label}:{n}"),
                (None, 1) => label.clone(),
                (None, _) => format!("{label}:if{i}"),
            },
            kind: SourceKind::Net,
        })
        .collect())
}

fn classifier(opts: &ReplayOptions) -> Classifier {
    Classifier::new(Config {
        watch: opts.watch.clone(),
        ..Config::default()
    })
}

#[inline]
fn feed_record(
    c: &mut Classifier,
    sink: &mut FeedSink,
    ts: u64,
    lt: u32,
    data: &[u8],
    wire: u32,
    iface: u32,
) {
    let src = iface.min(254) as u8;
    let ev = c.process_with(
        &RawPacket {
            ts_ns: ts,
            linktype: lt,
            data,
            wire_len: wire,
            dir: LinkDir::Unknown,
            source_id: src,
        },
        sink,
    );
    if let Some(ev) = ev {
        sink.push(ev);
    }
}

/// Replay in a background thread paced by the wall clock.
pub fn spawn_replay(path: &Path, opts: ReplayOptions) -> Result<Feed> {
    let sources = probe_file(path)?;
    let name = format!("replay {} ×{}", file_label(path), opts.speed);
    let (mut sink, mut feed) = feed::channel(
        feed::DEFAULT_EVENT_RING,
        feed::DEFAULT_STRING_RING,
        name,
        sources,
    );
    let net = bitfrost_core::netmodel::shared();
    feed.net = Some(net.clone());
    let stop = Arc::new(AtomicBool::new(false));
    let stop2 = stop.clone();
    let path: PathBuf = path.to_path_buf();
    let handle = std::thread::Builder::new()
        .name("bitfrost-replay".into())
        .spawn(move || {
            if let Err(e) = replay_thread(&path, &opts, &mut sink, net, &stop2) {
                log::error!("replay: {e:#}");
            }
        })
        .context("cannot spawn replay thread")?;
    Ok(feed.with_worker(stop, handle))
}

fn replay_thread(
    path: &Path,
    opts: &ReplayOptions,
    sink: &mut FeedSink,
    net: bitfrost_core::netmodel::Shared,
    stop: &AtomicBool,
) -> Result<()> {
    let mut c = classifier(opts);
    c.set_net_shared(net);
    let mut pacer = Pacer::new(opts.speed, opts.max_gap_ns);
    let start = Instant::now();
    let mut last_ts = 0;
    loop {
        let mut r = PcapReader::open(path)?;
        while let Some(rec) = r.next_record()? {
            if stop.load(Ordering::Relaxed) {
                return Ok(());
            }
            let due = Duration::from_nanos(pacer.due(rec.ts_ns));
            // Sleep in short slices so a stop request is honoured quickly.
            loop {
                let now = start.elapsed();
                if now + Duration::from_micros(500) >= due {
                    break;
                }
                if stop.load(Ordering::Relaxed) {
                    return Ok(());
                }
                std::thread::sleep((due - now).min(Duration::from_millis(20)));
            }
            // One packet gives a few strings at most.
            while opts.wait && sink.string_slots() < 64 {
                if stop.load(Ordering::Relaxed) {
                    return Ok(());
                }
                std::thread::sleep(Duration::from_millis(1));
            }
            last_ts = rec.ts_ns;
            feed_record(
                &mut c,
                sink,
                rec.ts_ns,
                rec.linktype,
                rec.data,
                rec.wire_len,
                rec.iface,
            );
        }
        log::info!(
            "replay {}: end of file ({} packets)",
            path.display(),
            r.packets
        );
        if !opts.looped {
            c.finish(last_ts, sink);
            return Ok(());
        }
        pacer.restart();
    }
}

/// One record loaded in memory.
struct Loaded {
    due_ns: u64,
    ts_ns: u64,
    linktype: u32,
    iface: u32,
    wire_len: u32,
    off: usize,
    len: usize,
}

/// Synchronous replay for offscreen snapshots: the caller advances the
/// playback clock explicitly. The file is loaded in memory.
pub struct SyncReplay {
    sink: FeedSink,
    classifier: Classifier,
    recs: Vec<Loaded>,
    data: Vec<u8>,
    next: usize,
    looped: bool,
    loop_offset: u64,
    duration: u64,
}

impl SyncReplay {
    pub fn open(path: &Path, opts: ReplayOptions) -> Result<(SyncReplay, Feed)> {
        let sources = probe_file(path)?;
        let mut r = PcapReader::open(path)?;
        let mut pacer = Pacer::new(opts.speed, opts.max_gap_ns);
        let mut recs = Vec::new();
        let mut data = Vec::new();
        while let Some(rec) = r.next_record()? {
            if data.len() > 1 << 30 {
                bail!("{}: file is too large for a snapshot", path.display());
            }
            recs.push(Loaded {
                due_ns: pacer.due(rec.ts_ns),
                ts_ns: rec.ts_ns,
                linktype: rec.linktype,
                iface: rec.iface,
                wire_len: rec.wire_len,
                off: data.len(),
                len: rec.data.len(),
            });
            data.extend_from_slice(rec.data);
        }
        if recs.is_empty() {
            bail!("{}: file contains no packets", path.display());
        }
        let duration = recs.last().map(|r| r.due_ns).unwrap_or(0) + 200_000_000;
        let name = format!("replay {} ×{}", file_label(path), opts.speed);
        let (sink, mut feed) = feed::channel(
            feed::DEFAULT_EVENT_RING,
            feed::DEFAULT_STRING_RING,
            name,
            sources,
        );
        let mut classifier = classifier(&opts);
        let net = bitfrost_core::netmodel::shared();
        classifier.set_net_shared(net.clone());
        feed.net = Some(net);
        Ok((
            SyncReplay {
                sink,
                classifier,
                recs,
                data,
                next: 0,
                looped: opts.looped,
                loop_offset: 0,
                duration,
            },
            feed,
        ))
    }

    pub fn len(&self) -> usize {
        self.recs.len()
    }

    pub fn is_empty(&self) -> bool {
        self.recs.is_empty()
    }

    /// Playback duration of one pass in ns.
    pub fn duration_ns(&self) -> u64 {
        self.duration
    }

    /// Feed every packet due at or before playback time `t_ns`.
    pub fn advance_to(&mut self, t_ns: u64) {
        loop {
            if self.next >= self.recs.len() {
                if !self.looped {
                    return;
                }
                self.next = 0;
                self.loop_offset += self.duration;
            }
            let r = &self.recs[self.next];
            if r.due_ns + self.loop_offset > t_ns {
                return;
            }
            let ts = r.ts_ns + self.loop_offset;
            let d = &self.data[r.off..r.off + r.len];
            feed_record(
                &mut self.classifier,
                &mut self.sink,
                ts,
                r.linktype,
                d,
                r.wire_len,
                r.iface,
            );
            self.next += 1;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Replay compresses a long silence, but the Watcher sees the
    /// capture's own timestamps: a device back after 2 h 5 min is a return
    /// notice, one back after 1 h 50 min is not.
    #[test]
    fn replay_raises_a_return_notice_on_capture_time() {
        use bitfrost_core::StrKind;
        use bitfrost_core::pktgen;
        use bitfrost_core::watch::{self, Detector, Severity};
        const S: u64 = 1_000_000_000;
        let dir = std::env::temp_dir().join(format!("bitfrost-return-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("gap.pcap");
        let (a, b) = ([0x02, 0, 0, 0, 0xaa, 1], [0x02, 0, 0, 0, 0xbb, 2]);
        let (ia, ib) = ([10, 9, 8, 7], [10, 9, 8, 6]);
        let t0 = 1_700_000_000 * S;
        let mut w = crate::pcap::PcapWriter::create(&path, 1, 0).unwrap();
        for (t, mac, ip) in [
            (t0, a, ia),
            (t0 + S, b, ib),
            (t0 + 2 * S, a, ia),
            (t0 + 3 * S, b, ib),
            // b: back after 1 h 50 min – nothing.
            (t0 + 3 * S + 6600 * S, b, ib),
            // a: back after 2 h 5 min – one notice.
            (t0 + 2 * S + 7500 * S, a, ia),
            (t0 + 3 * S + 7500 * S, a, ia),
        ] {
            let f = pktgen::arp_request(mac, ip, ip);
            w.write(t, &f, f.len() as u32).unwrap();
        }
        w.finish().unwrap();
        let mut opts = ReplayOptions::default();
        opts.watch.ret.enabled = true;
        let (mut r, mut feed) = SyncReplay::open(&path, opts).unwrap();
        // The gaps are paced down to seconds of playback.
        assert!(r.duration_ns() < 30 * S, "{}", r.duration_ns());
        r.advance_to(r.duration_ns());
        let mut notes = Vec::new();
        feed.drain_events(usize::MAX, |_| {});
        while let Some(s) = feed.pop_string() {
            if s.kind == StrKind::Anomaly {
                let n = watch::decode(&s.text).unwrap();
                if n.new {
                    notes.push((n.det, n.sev, bitfrost_core::markup::plain(&s.text)));
                }
            }
        }
        std::fs::remove_dir_all(&dir).ok();
        assert_eq!(notes.len(), 1, "{notes:?}");
        assert_eq!(
            (notes[0].0, notes[0].1),
            (Detector::Return, Severity::Notice)
        );
        assert!(notes[0].2.contains("2 h 5 min"), "{notes:?}");
    }

    #[test]
    fn pacer_scales_and_caps_gaps() {
        let mut p = Pacer::new(2.0, 1_000_000_000);
        assert_eq!(p.due(10_000_000_000), 0);
        assert_eq!(p.due(10_100_000_000), 50_000_000);
        // 30 s gap is capped at 1 s, at 2x speed = 0.5 s.
        assert_eq!(p.due(40_100_000_000), 550_000_000);
        // Backwards timestamps do not move time back.
        assert_eq!(p.due(40_000_000_000), 550_000_000);
    }
}
