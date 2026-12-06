//! Exact counters shared between a source and the viewer. They are updated
//! for every event even when the event ring is full (SPEC 5.4 point 5).

use std::sync::atomic::{AtomicU64, Ordering};

use crate::visual::VisualClass;

#[derive(Debug, Default)]
pub struct ClassCounter {
    pub events: AtomicU64,
    pub bytes: AtomicU64,
}

#[derive(Debug, Default)]
pub struct Counters {
    pub per_class: [ClassCounter; VisualClass::COUNT],
    pub events_total: AtomicU64,
    pub bytes_total: AtomicU64,
    /// Network packets only (excludes disk), for pps / Mbit/s.
    pub net_packets: AtomicU64,
    pub net_bytes: AtomicU64,
    pub disk_ops: AtomicU64,
    pub disk_bytes: AtomicU64,
    pub events_dropped: AtomicU64,
    /// Packets the kernel dropped before we could read them (capture ring full).
    pub capture_dropped: AtomicU64,
    pub strings_total: AtomicU64,
    pub strings_dropped: AtomicU64,
    /// Flow records (M2 side channel).
    pub flows_total: AtomicU64,
    pub flows_dropped: AtomicU64,
    /// Packets with payload (denominator of the payload sample ratio).
    pub payload_packets: AtomicU64,
    /// Payload samples delivered to the viewer.
    pub payload_samples: AtomicU64,
    /// Samples refused by the rate limit or a full ring.
    pub payload_dropped: AtomicU64,
    /// DNS messages delivered to the viewer / lost on a full ring.
    pub dns_samples: AtomicU64,
    pub dns_dropped: AtomicU64,
}

/// Plain copy of [`Counters`] at one instant.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct CounterSnapshot {
    pub class_events: [u64; VisualClass::COUNT],
    pub class_bytes: [u64; VisualClass::COUNT],
    pub events_total: u64,
    pub bytes_total: u64,
    pub net_packets: u64,
    pub net_bytes: u64,
    pub disk_ops: u64,
    pub disk_bytes: u64,
    pub events_dropped: u64,
    pub capture_dropped: u64,
    pub strings_total: u64,
    pub strings_dropped: u64,
    pub flows_total: u64,
    pub flows_dropped: u64,
    pub payload_packets: u64,
    pub payload_samples: u64,
    pub payload_dropped: u64,
    pub dns_samples: u64,
    pub dns_dropped: u64,
}

impl Counters {
    #[inline]
    pub fn record(&self, vc: VisualClass, bytes: u64, is_disk: bool) {
        let c = &self.per_class[vc.index()];
        c.events.fetch_add(1, Ordering::Relaxed);
        c.bytes.fetch_add(bytes, Ordering::Relaxed);
        self.events_total.fetch_add(1, Ordering::Relaxed);
        self.bytes_total.fetch_add(bytes, Ordering::Relaxed);
        if is_disk {
            self.disk_ops.fetch_add(1, Ordering::Relaxed);
            self.disk_bytes.fetch_add(bytes, Ordering::Relaxed);
        } else {
            self.net_packets.fetch_add(1, Ordering::Relaxed);
            self.net_bytes.fetch_add(bytes, Ordering::Relaxed);
        }
    }

    pub fn snapshot(&self) -> CounterSnapshot {
        let mut s = CounterSnapshot::default();
        for (i, c) in self.per_class.iter().enumerate() {
            s.class_events[i] = c.events.load(Ordering::Relaxed);
            s.class_bytes[i] = c.bytes.load(Ordering::Relaxed);
        }
        s.events_total = self.events_total.load(Ordering::Relaxed);
        s.bytes_total = self.bytes_total.load(Ordering::Relaxed);
        s.net_packets = self.net_packets.load(Ordering::Relaxed);
        s.net_bytes = self.net_bytes.load(Ordering::Relaxed);
        s.disk_ops = self.disk_ops.load(Ordering::Relaxed);
        s.disk_bytes = self.disk_bytes.load(Ordering::Relaxed);
        s.events_dropped = self.events_dropped.load(Ordering::Relaxed);
        s.capture_dropped = self.capture_dropped.load(Ordering::Relaxed);
        s.strings_total = self.strings_total.load(Ordering::Relaxed);
        s.strings_dropped = self.strings_dropped.load(Ordering::Relaxed);
        s.flows_total = self.flows_total.load(Ordering::Relaxed);
        s.flows_dropped = self.flows_dropped.load(Ordering::Relaxed);
        s.payload_packets = self.payload_packets.load(Ordering::Relaxed);
        s.payload_samples = self.payload_samples.load(Ordering::Relaxed);
        s.payload_dropped = self.payload_dropped.load(Ordering::Relaxed);
        s.dns_samples = self.dns_samples.load(Ordering::Relaxed);
        s.dns_dropped = self.dns_dropped.load(Ordering::Relaxed);
        s
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn record_and_snapshot() {
        let c = Counters::default();
        c.record(VisualClass::Tls, 1500, false);
        c.record(VisualClass::DiskWrite, 4096, true);
        let s = c.snapshot();
        assert_eq!(s.events_total, 2);
        assert_eq!(s.bytes_total, 5596);
        assert_eq!(s.net_packets, 1);
        assert_eq!(s.disk_bytes, 4096);
        assert_eq!(s.class_bytes[VisualClass::Tls.index()], 1500);
    }
}
