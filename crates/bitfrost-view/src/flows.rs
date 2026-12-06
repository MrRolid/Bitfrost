//! Per-flow aggregates shared by all panels (SCENES 0: scenes compute
//! nothing twice) and the pick ids drawn into the GPU ID buffer.
//!
//! The aggregates keep counting while bullet time freezes the scenes
//! (SCENES 7.1: the counters run on).

use std::collections::HashMap;

use bitfrost_core::{Event, VisualClass, classify, flags};

/// Flow key across sources.
pub type FlowKey = (u8, u32);

/// Pick ids: small integers for (source, flow), assigned in order of first
/// appearance (deterministic), 0 = nothing.
#[derive(Debug, Default)]
pub struct PickTable {
    ids: HashMap<FlowKey, u32>,
    keys: Vec<FlowKey>,
}

/// Ids are recycled from scratch beyond this many flows.
pub const PICK_MAX: usize = 1 << 20;

impl PickTable {
    pub fn id(&mut self, key: FlowKey) -> u32 {
        if let Some(&id) = self.ids.get(&key) {
            return id;
        }
        if self.keys.len() >= PICK_MAX {
            self.ids.clear();
            self.keys.clear();
        }
        self.keys.push(key);
        let id = self.keys.len() as u32;
        self.ids.insert(key, id);
        id
    }

    pub fn get(&self, key: FlowKey) -> Option<u32> {
        self.ids.get(&key).copied()
    }

    pub fn key(&self, id: u32) -> Option<FlowKey> {
        self.keys.get((id as usize).checked_sub(1)?).copied()
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FlowStats {
    /// Clock of the first and the last event.
    pub first: f64,
    pub last: f64,
    pub packets: u64,
    pub bytes_in: u64,
    pub bytes_out: u64,
    pub vclass: VisualClass,
    /// Entropy of the last payload sample, 0-255 = 0-8 bits per byte.
    pub entropy: u8,
    pub l7: u8,
    pub kind: u8,
    pub src_port: u16,
    pub dst_port: u16,
    pub outbound: bool,
}

impl FlowStats {
    pub fn bytes(&self) -> u64 {
        self.bytes_in + self.bytes_out
    }
}

/// Flows idle for longer than this are forgotten.
pub const STATS_EXPIRY_S: f64 = 120.0;
pub const STATS_MAX: usize = 65_536;

#[derive(Debug, Default)]
pub struct FlowStatsMap {
    map: HashMap<FlowKey, FlowStats>,
}

impl FlowStatsMap {
    pub fn update(&mut self, ev: &Event, clock: f64) {
        let key = (ev.source_id, ev.flow_id);
        let vc = classify(ev);
        let s = self.map.entry(key).or_insert(FlowStats {
            first: clock,
            last: clock,
            packets: 0,
            bytes_in: 0,
            bytes_out: 0,
            vclass: vc,
            entropy: ev.entropy,
            l7: ev.l7,
            kind: ev.kind,
            src_port: ev.src_port,
            dst_port: ev.dst_port,
            outbound: ev.is_outbound(),
        });
        s.last = clock;
        s.packets += 1;
        if ev.is_outbound() {
            s.bytes_out += ev.bytes();
        } else {
            s.bytes_in += ev.bytes();
        }
        // Control packets keep the flow's data class.
        if !(ev.has(flags::SYN) || ev.has(flags::FIN) || ev.has(flags::RST)) || s.packets == 1 {
            s.vclass = vc;
            s.entropy = ev.entropy;
        }
        if ev.l7 != 0 {
            s.l7 = ev.l7;
        }
        s.kind = ev.kind;
        s.src_port = ev.src_port;
        s.dst_port = ev.dst_port;
        s.outbound = ev.is_outbound();
    }

    pub fn get(&self, key: FlowKey) -> Option<&FlowStats> {
        self.map.get(&key)
    }

    pub fn len(&self) -> usize {
        self.map.len()
    }

    pub fn is_empty(&self) -> bool {
        self.map.is_empty()
    }

    /// Flows with an event at or after `since` (sorted, deterministic).
    pub fn active_since(&self, since: f64) -> Vec<FlowKey> {
        let mut v: Vec<FlowKey> = self
            .map
            .iter()
            .filter(|(_, s)| s.last >= since)
            .map(|(k, _)| *k)
            .collect();
        v.sort_unstable();
        v
    }

    /// Drop idle flows; above the cap the least recently seen go first.
    pub fn expire(&mut self, clock: f64) {
        self.map.retain(|_, s| clock - s.last < STATS_EXPIRY_S);
        if self.map.len() > STATS_MAX {
            let mut v: Vec<(FlowKey, f64)> = self.map.iter().map(|(k, s)| (*k, s.last)).collect();
            v.sort_by(|a, b| a.1.total_cmp(&b.1).then(a.0.cmp(&b.0)));
            for (k, _) in v.iter().take(self.map.len() - STATS_MAX) {
                self.map.remove(k);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bitfrost_core::{kind, l7};

    #[test]
    fn pick_ids_are_stable_and_reversible() {
        let mut p = PickTable::default();
        let a = p.id((0, 77));
        let b = p.id((1, 77));
        assert_ne!(a, 0);
        assert_ne!(a, b);
        assert_eq!(p.id((0, 77)), a);
        assert_eq!(p.key(b), Some((1, 77)));
        assert_eq!(p.key(0), None);
    }

    #[test]
    fn stats_count_and_expire() {
        let mut m = FlowStatsMap::default();
        let ev = Event {
            flow_id: 5,
            kind: kind::TCP,
            l7: l7::TLS,
            len: 1000,
            flags: flags::OUT,
            ..Default::default()
        };
        m.update(&ev, 1.0);
        m.update(&Event { flags: 0, ..ev }, 2.0);
        let s = m.get((0, 5)).unwrap();
        assert_eq!((s.packets, s.bytes_out, s.bytes_in), (2, 1000, 1000));
        assert_eq!((s.first, s.last), (1.0, 2.0));
        m.expire(2.0 + STATS_EXPIRY_S);
        assert!(m.is_empty());
    }
}
