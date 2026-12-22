//! The producer/consumer pair between a source thread and the viewer:
//! a lock-free SPSC ring for events (`rtrb`), a second ring for decoded
//! strings (rate limited, de-duplicated), a third for flow records (M2) and
//! exact atomic counters.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread::JoinHandle;

use bitfrost_core::{
    Counters, DnsSample, Event, FlowRecord, Output, PayloadSample, SourceInfo, StrKind,
    StringEvent, StringGate, classify,
};

pub const DEFAULT_EVENT_RING: usize = 1 << 16;
pub const DEFAULT_STRING_RING: usize = 1024;
pub const DEFAULT_FLOW_RING: usize = 8192;
pub const DEFAULT_PAYLOAD_RING: usize = 4096;
pub const DEFAULT_DNS_RING: usize = 4096;
/// PayloadSample rate limit: samples per second and burst (SCENES 2.2).
pub const PAYLOAD_RATE: f64 = 2000.0;
pub const PAYLOAD_BURST: f64 = 400.0;

/// Token bucket on the source clock (deterministic for replays and the demo).
#[derive(Clone, Debug)]
pub struct RateLimit {
    rate: f64,
    burst: f64,
    tokens: f64,
    last_ns: u64,
}

impl RateLimit {
    pub fn new(rate: f64, burst: f64) -> RateLimit {
        RateLimit {
            rate,
            burst,
            tokens: burst,
            last_ns: 0,
        }
    }

    pub fn admit(&mut self, ts_ns: u64) -> bool {
        if ts_ns > self.last_ns {
            let dt = (ts_ns - self.last_ns) as f64 * 1e-9;
            self.tokens = (self.tokens + dt * self.rate).min(self.burst);
            self.last_ns = ts_ns;
        }
        if self.tokens >= 1.0 {
            self.tokens -= 1.0;
            true
        } else {
            false
        }
    }
}

/// Producer side, owned by the source.
pub struct FeedSink {
    events: rtrb::Producer<Event>,
    strings: rtrb::Producer<StringEvent>,
    flows: rtrb::Producer<FlowRecord>,
    payloads: rtrb::Producer<PayloadSample>,
    dns: rtrb::Producer<DnsSample>,
    counters: Arc<Counters>,
    gate: StringGate,
    payload_limit: RateLimit,
}

impl FeedSink {
    /// Count the event (always exact) and try to enqueue it for display.
    #[inline]
    pub fn push(&mut self, ev: Event) {
        self.counters
            .record(classify(&ev), ev.bytes(), ev.is_disk());
        if self.events.push(ev).is_err() {
            self.counters.events_dropped.fetch_add(1, Ordering::Relaxed);
        }
    }

    /// Offer a decoded string; dropped silently when rate limited or a
    /// duplicate within the window.
    pub fn push_string(&mut self, s: StringEvent) {
        // Watcher notes are rare by construction (one per occurrence, an
        // update at most every 2 s) and never deduplicated away.
        if s.kind != StrKind::Anomaly && !self.gate.admit(s.ts_ns, &s.text) {
            return;
        }
        self.counters.strings_total.fetch_add(1, Ordering::Relaxed);
        if self.strings.push(s).is_err() {
            self.counters
                .strings_dropped
                .fetch_add(1, Ordering::Relaxed);
        }
    }

    /// Offer a flow record; dropped (and counted) when the ring is full.
    pub fn push_flow(&mut self, r: FlowRecord) {
        self.counters.flows_total.fetch_add(1, Ordering::Relaxed);
        if self.flows.push(r).is_err() {
            self.counters.flows_dropped.fetch_add(1, Ordering::Relaxed);
        }
    }

    /// Count a packet with payload (sample ratio denominator).
    #[inline]
    pub fn payload_seen(&mut self) {
        self.counters
            .payload_packets
            .fetch_add(1, Ordering::Relaxed);
    }

    /// Offer a payload sample: rate limited, dropped (and counted) when the
    /// ring is full.
    pub fn push_payload(&mut self, s: PayloadSample) {
        if !self.payload_limit.admit(s.ts_ns) || self.payloads.push(s).is_err() {
            self.counters
                .payload_dropped
                .fetch_add(1, Ordering::Relaxed);
            return;
        }
        self.counters
            .payload_samples
            .fetch_add(1, Ordering::Relaxed);
    }

    /// Offer a DNS message; dropped (and counted) when the ring is full.
    pub fn push_dns(&mut self, s: DnsSample) {
        if self.dns.push(s).is_err() {
            self.counters.dns_dropped.fetch_add(1, Ordering::Relaxed);
            return;
        }
        self.counters.dns_samples.fetch_add(1, Ordering::Relaxed);
    }

    /// Free places for strings (Watcher notes are strings).
    pub fn string_slots(&self) -> usize {
        self.strings.slots()
    }

    pub fn counters(&self) -> &Arc<Counters> {
        &self.counters
    }
}

impl Output for FeedSink {
    fn string(&mut self, s: StringEvent) {
        self.push_string(s);
    }
    fn flow(&mut self, r: FlowRecord) {
        self.push_flow(r);
    }
    fn payload_seen(&mut self) {
        FeedSink::payload_seen(self);
    }
    fn payload(&mut self, s: PayloadSample) {
        self.push_payload(s);
    }
    fn dns(&mut self, s: DnsSample) {
        self.push_dns(s);
    }
}

/// Consumer side, owned by the viewer.
pub struct Feed {
    pub events: rtrb::Consumer<Event>,
    pub strings: rtrb::Consumer<StringEvent>,
    pub flows: rtrb::Consumer<FlowRecord>,
    pub payloads: rtrb::Consumer<PayloadSample>,
    pub dns: rtrb::Consumer<DnsSample>,
    pub counters: Arc<Counters>,
    pub sources: Vec<SourceInfo>,
    /// Human readable description for the HUD ("demo (synthetic)").
    pub name: String,
    /// Staged demo phase (`home::Phase` as u8, 0 = none) for the HUD.
    pub stage: Option<Arc<std::sync::atomic::AtomicU8>>,
    /// This host as the operating system reports it, per captured interface
    /// (live capture only; empty for the demo and replay).
    pub identity: Vec<bitfrost_core::identity::LocalIdentity>,
    /// Capture mode, local networks and gateways as the classifier sees
    /// them (rc7; None = the source has no classifier).
    pub net: Option<bitfrost_core::netmodel::Shared>,
    worker: Option<(Arc<AtomicBool>, JoinHandle<()>)>,
}

impl Feed {
    /// Attach a background worker that is stopped and joined on drop.
    pub fn with_worker(mut self, stop: Arc<AtomicBool>, handle: JoinHandle<()>) -> Feed {
        self.worker = Some((stop, handle));
        self
    }

    /// Drain all pending events into `f`, at most `max` of them.
    pub fn drain_events(&mut self, max: usize, mut f: impl FnMut(&Event)) -> usize {
        let n = self.events.slots().min(max);
        if n == 0 {
            return 0;
        }
        if let Ok(chunk) = self.events.read_chunk(n) {
            let (a, b) = chunk.as_slices();
            a.iter().chain(b.iter()).for_each(&mut f);
            chunk.commit_all();
        }
        n
    }

    /// The background worker has ended (a replay without --loop is done).
    pub fn finished(&self) -> bool {
        self.worker.as_ref().is_some_and(|(_, h)| h.is_finished())
    }

    pub fn pop_string(&mut self) -> Option<StringEvent> {
        self.strings.pop().ok()
    }

    pub fn pop_flow(&mut self) -> Option<FlowRecord> {
        self.flows.pop().ok()
    }

    pub fn pop_payload(&mut self) -> Option<PayloadSample> {
        self.payloads.pop().ok()
    }

    pub fn pop_dns(&mut self) -> Option<DnsSample> {
        self.dns.pop().ok()
    }
}

impl Drop for Feed {
    fn drop(&mut self) {
        if let Some((stop, handle)) = self.worker.take() {
            stop.store(true, Ordering::Relaxed);
            let _ = handle.join();
        }
    }
}

/// Create a connected sink/feed pair.
pub fn channel(
    event_cap: usize,
    string_cap: usize,
    name: impl Into<String>,
    sources: Vec<SourceInfo>,
) -> (FeedSink, Feed) {
    let (ep, ec) = rtrb::RingBuffer::new(event_cap);
    let (sp, sc) = rtrb::RingBuffer::new(string_cap);
    let (fp, fc) = rtrb::RingBuffer::new(DEFAULT_FLOW_RING);
    let (pp, pc) = rtrb::RingBuffer::new(DEFAULT_PAYLOAD_RING);
    let (dp, dc) = rtrb::RingBuffer::new(DEFAULT_DNS_RING);
    let counters = Arc::new(Counters::default());
    let sink = FeedSink {
        events: ep,
        strings: sp,
        flows: fp,
        payloads: pp,
        dns: dp,
        counters: counters.clone(),
        // SPEC 5.4: same string at most once per 10 s.
        gate: StringGate::new(10_000_000_000, 40.0, 60.0),
        payload_limit: RateLimit::new(PAYLOAD_RATE, PAYLOAD_BURST),
    };
    let feed = Feed {
        events: ec,
        strings: sc,
        flows: fc,
        payloads: pc,
        dns: dc,
        counters,
        sources,
        name: name.into(),
        stage: None,
        identity: Vec::new(),
        net: None,
        worker: None,
    };
    (sink, feed)
}

#[cfg(test)]
mod tests {
    use super::*;
    use bitfrost_core::{StrKind, VisualClass, kind};

    #[test]
    fn counters_exact_when_ring_full() {
        let (mut sink, mut feed) = channel(4, 4, "t", vec![]);
        for _ in 0..10 {
            sink.push(Event {
                kind: kind::TCP,
                len: 100,
                ..Default::default()
            });
        }
        let s = feed.counters.snapshot();
        assert_eq!(s.events_total, 10);
        assert_eq!(s.events_dropped, 6);
        assert_eq!(s.net_bytes, 1000);
        let mut n = 0;
        feed.drain_events(usize::MAX, |_| n += 1);
        assert_eq!(n, 4);
    }

    #[test]
    fn payload_rate_limited_and_counted() {
        let (mut sink, mut feed) = channel(4, 4, "t", vec![]);
        let n = (PAYLOAD_BURST as u64) + 100;
        for i in 0..n {
            sink.payload_seen();
            // all at the same instant: only the burst passes
            sink.push_payload(PayloadSample::new(1, i as u32, 0, 1, 100, b"hello"));
        }
        let s = feed.counters.snapshot();
        assert_eq!(s.payload_packets, n);
        assert_eq!(s.payload_samples, PAYLOAD_BURST as u64);
        assert_eq!(s.payload_dropped, 100);
        // one second later the bucket refills
        sink.push_payload(PayloadSample::new(1_000_000_001, 0, 0, 1, 100, b"x"));
        assert_eq!(
            feed.counters.snapshot().payload_samples,
            PAYLOAD_BURST as u64 + 1
        );
        let first = feed.pop_payload().unwrap();
        assert_eq!(first.bytes(), b"hello");
    }

    #[test]
    fn strings_deduplicated() {
        let (mut sink, mut feed) = channel(4, 16, "t", vec![]);
        for _ in 0..3 {
            sink.push_string(StringEvent {
                ts_ns: 1,
                flow_id: 1,
                source_id: 0,
                kind: StrKind::Dns,
                vclass: VisualClass::Plain,
                text: "example.com".into(),
            });
        }
        assert!(feed.pop_string().is_some());
        assert!(feed.pop_string().is_none());
    }
}
