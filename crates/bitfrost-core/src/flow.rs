//! Flow table (SPEC 5.4 step 2): bidirectional 5-tuple key, 64-bit hash,
//! open addressing in 8-way buckets (a probe never leaves its bucket), LRU
//! eviction within the bucket and idle expiry. A bucket's tags and
//! last-seen times share one cache line. One table per capture thread,
//! no locks, no allocation after construction.

use crate::parse::{L3, L4, Packet};

pub const WAYS: usize = 8;
/// Default number of slots (SPEC: 256k).
pub const DEFAULT_SLOTS: usize = 256 * 1024;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct FlowKey {
    pub lo_ip: [u8; 16],
    pub hi_ip: [u8; 16],
    pub lo_port: u16,
    pub hi_port: u16,
    pub proto: u8,
    pub v6: bool,
}

impl FlowKey {
    /// Canonical key for the packet and whether the packet travels
    /// lo -> hi (`true`) or hi -> lo.
    pub fn from_packet(p: &Packet<'_>) -> Option<(FlowKey, bool)> {
        if !p.is_ip() {
            return None;
        }
        let (sp, dp) = match p.l4 {
            L4::Tcp | L4::Udp => (p.sport, p.dport),
            // ICMP echo: identifier would be nicer; type groups well enough.
            _ => (0, 0),
        };
        let a = (p.src_ip, sp);
        let b = (p.dst_ip, dp);
        let fwd = a <= b;
        let (lo, hi) = if fwd { (a, b) } else { (b, a) };
        Some((
            FlowKey {
                lo_ip: lo.0,
                hi_ip: hi.0,
                lo_port: lo.1,
                hi_port: hi.1,
                proto: p.ip_proto,
                v6: p.l3 == L3::Ipv6,
            },
            fwd,
        ))
    }

    #[inline]
    pub fn hash(&self) -> u64 {
        #[inline]
        fn mix(h: u64, w: u64) -> u64 {
            let x = (h ^ w).wrapping_mul(0x9e37_79b9_7f4a_7c15);
            x ^ (x >> 29)
        }
        let w = |b: &[u8; 16], i: usize| {
            u64::from_le_bytes([
                b[i],
                b[i + 1],
                b[i + 2],
                b[i + 3],
                b[i + 4],
                b[i + 5],
                b[i + 6],
                b[i + 7],
            ])
        };
        let mut h = 0x243f_6a88_85a3_08d3u64;
        h = mix(h, w(&self.lo_ip, 0));
        h = mix(h, w(&self.lo_ip, 8));
        h = mix(h, w(&self.hi_ip, 0));
        h = mix(h, w(&self.hi_ip, 8));
        h = mix(
            h,
            (self.lo_port as u64)
                | (self.hi_port as u64) << 16
                | (self.proto as u64) << 32
                | (self.v6 as u64) << 40,
        );
        h.wrapping_mul(0xff51_afd7_ed55_8ccd) ^ (h >> 33)
    }
}

/// Which side of the key is this host.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum LocalSide {
    #[default]
    Unknown,
    Lo,
    Hi,
}

/// Per-flow state, cached verdicts and counters.
#[derive(Clone, Copy, Debug, Default)]
pub struct Flow {
    pub id: u32,
    pub first_ns: u64,
    pub last_ns: u64,
    /// [lo->hi, hi->lo]
    pub pkts: [u32; 2],
    pub bytes: [u64; 2],
    /// L7 verdict (`event::l7::*`), final once `l7_final`.
    pub l7: u8,
    pub l7_final: bool,
    /// Payload packets inspected for L7, per direction.
    pub l7_tries: [u8; 2],
    /// Payload class (`event::class::*`) and its confidence.
    pub class: u8,
    pub conf: u8,
    pub entropy: u8,
    pub samples: u16,
    pub local: LocalSide,
    /// The lo side sent the first packet.
    pub lo_initiated: bool,
    /// Passive RTT (handshake, data/ACK, request/response).
    pub rtt: crate::rtt::RttTracker,
    pub tcp_flags_seen: u8,
    /// Packets with payload, per direction (saturating).
    pub payload_pkts: [u16; 2],
    /// Packets with payload, both directions (PayloadSample cadence).
    pub payload_seq: u32,
    /// The L7 engine has seen all it needs from this flow.
    pub deep_done: bool,
    /// L7 verdict last reported in a flow record (one is always sent when
    /// the flow is created).
    pub rec_l7: u8,
    /// MAC addresses of the lo and the hi side (first packet; zero when
    /// the link layer has none).
    pub macs: [[u8; 6]; 2],
}

#[derive(Clone, Copy, Debug, Default)]
struct Slot {
    key: FlowKey,
    flow: Flow,
}

/// One cache line per bucket: hash tags (0 = empty) and coarse last-seen
/// times (~1 ms units, wrapping), so a lookup touches the slot itself only
/// on a tag match.
#[derive(Clone, Copy, Debug, Default)]
#[repr(C, align(64))]
struct Meta {
    tags: [u32; WAYS],
    seen: [u32; WAYS],
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct TableStats {
    pub lookups: u64,
    pub created: u64,
    pub evicted_lru: u64,
    pub expired: u64,
}

pub struct FlowTable {
    meta: Vec<Meta>,
    slots: Vec<Slot>,
    bucket_mask: usize,
    idle_ns: u64,
    idle_units: u32,
    next_id: u32,
    live: usize,
    pub stats: TableStats,
}

#[inline]
fn units(ns: u64) -> u32 {
    (ns >> 20) as u32
}

impl FlowTable {
    /// `slots` is rounded up to a power of two (at least one bucket).
    pub fn new(slots: usize, idle_ns: u64) -> FlowTable {
        let buckets = (slots / WAYS).max(1).next_power_of_two();
        FlowTable {
            meta: vec![Meta::default(); buckets],
            slots: vec![Slot::default(); buckets * WAYS],
            bucket_mask: buckets - 1,
            idle_ns,
            idle_units: (idle_ns >> 20).min(u32::MAX as u64 / 2) as u32,
            next_id: 1,
            live: 0,
            stats: TableStats::default(),
        }
    }

    pub fn capacity(&self) -> usize {
        self.slots.len()
    }

    /// Slots currently holding a flow (including idle ones not yet reused).
    pub fn len(&self) -> usize {
        self.live
    }

    pub fn is_empty(&self) -> bool {
        self.live == 0
    }

    /// Find the flow for `key` or create it, evicting the least recently
    /// used flow of the bucket when full. Returns (flow, created).
    #[inline]
    pub fn get_or_insert(&mut self, key: &FlowKey, now_ns: u64) -> (&mut Flow, bool) {
        self.stats.lookups += 1;
        let h = key.hash();
        let b = h as usize & self.bucket_mask;
        let tag = ((h >> 32) as u32) | 1;
        let now_u = units(now_ns);
        let m = &mut self.meta[b];
        for w in 0..WAYS {
            if m.tags[w] != tag {
                continue;
            }
            let i = b * WAYS + w;
            if self.slots[i].key != *key {
                continue;
            }
            m.seen[w] = now_u;
            let last = self.slots[i].flow.last_ns;
            if now_ns.saturating_sub(last) > self.idle_ns {
                // Same 5-tuple after a long pause: a new flow.
                self.stats.expired += 1;
                self.init(i, key, now_ns);
                return (&mut self.slots[i].flow, true);
            }
            let f = &mut self.slots[i].flow;
            f.last_ns = last.max(now_ns);
            return (f, false);
        }
        // Miss: an empty way, else an idle one, else the least recently used.
        let mut victim = None;
        let mut oldest = 0u32;
        let mut lru = 0;
        for w in 0..WAYS {
            if m.tags[w] == 0 {
                victim = Some((w, false));
                break;
            }
            let age = now_u.wrapping_sub(m.seen[w]);
            // Ages beyond half the range come from out-of-order timestamps.
            let age = if age > u32::MAX / 2 { 0 } else { age };
            if age > oldest || w == 0 {
                oldest = age;
                lru = w;
            }
        }
        let w = match victim {
            Some((w, _)) => {
                self.live += 1;
                w
            }
            None if oldest > self.idle_units => {
                self.stats.expired += 1;
                lru
            }
            None => {
                self.stats.evicted_lru += 1;
                lru
            }
        };
        m.tags[w] = tag;
        m.seen[w] = now_u;
        let i = b * WAYS + w;
        self.init(i, key, now_ns);
        (&mut self.slots[i].flow, true)
    }

    fn init(&mut self, i: usize, key: &FlowKey, now_ns: u64) {
        self.stats.created += 1;
        let id = self.next_id;
        self.next_id = self.next_id.wrapping_add(1).max(1);
        self.slots[i] = Slot {
            key: *key,
            flow: Flow {
                id,
                first_ns: now_ns,
                last_ns: now_ns,
                ..Default::default()
            },
        };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn key(n: u32) -> FlowKey {
        let mut k = FlowKey::default();
        k.lo_ip[..4].copy_from_slice(&n.to_be_bytes());
        k.hi_ip[..4].copy_from_slice(&[10, 0, 0, 1]);
        k.lo_port = 1000;
        k.hi_port = 443;
        k.proto = 6;
        k
    }

    #[test]
    fn insert_and_find() {
        let mut t = FlowTable::new(1024, 1_000_000_000);
        let (f, new) = t.get_or_insert(&key(1), 10);
        assert!(new);
        let id = f.id;
        f.pkts[0] = 5;
        let (f, new) = t.get_or_insert(&key(1), 20);
        assert!(!new);
        assert_eq!(f.id, id);
        assert_eq!(f.pkts[0], 5);
        assert_eq!(t.len(), 1);
    }

    #[test]
    fn both_directions_share_a_flow() {
        use crate::parse::{linktype, parse};
        use crate::pktgen::{self, Ip, Proto};
        let a = pktgen::frame(
            &pktgen::Eth::default(),
            Ip::v4([192, 168, 1, 2], [1, 1, 1, 1]),
            Proto::Udp {
                sport: 40000,
                dport: 53,
            },
            b"q",
        );
        let b = pktgen::frame(
            &pktgen::Eth::default(),
            Ip::v4([1, 1, 1, 1], [192, 168, 1, 2]),
            Proto::Udp {
                sport: 53,
                dport: 40000,
            },
            b"r",
        );
        let pa = parse(linktype::ETHERNET, &a, a.len() as u32).unwrap();
        let pb = parse(linktype::ETHERNET, &b, b.len() as u32).unwrap();
        let (ka, fa) = FlowKey::from_packet(&pa).unwrap();
        let (kb, fb) = FlowKey::from_packet(&pb).unwrap();
        assert_eq!(ka, kb);
        assert_ne!(fa, fb);
    }

    #[test]
    fn lru_eviction_in_full_bucket() {
        // One bucket only: 8 slots.
        const MS: u64 = 1_000_000;
        let mut t = FlowTable::new(8, u64::MAX);
        for n in 0..8u32 {
            t.get_or_insert(&key(n), (10 + n as u64 * 10) * MS);
        }
        // Touch flow 0 so flow 1 becomes the LRU.
        t.get_or_insert(&key(0), 200 * MS);
        let (_, new) = t.get_or_insert(&key(99), 210 * MS);
        assert!(new);
        assert_eq!(t.stats.evicted_lru, 1);
        assert_eq!(t.len(), 8);
        // Flow 0 survived, flow 1 did not.
        assert!(!t.get_or_insert(&key(0), 220 * MS).1);
        assert!(t.get_or_insert(&key(1), 230 * MS).1);
    }

    #[test]
    fn idle_flows_expire() {
        let mut t = FlowTable::new(8, 100);
        let id = t.get_or_insert(&key(1), 0).0.id;
        let (f, new) = t.get_or_insert(&key(1), 1000);
        assert!(new);
        assert_ne!(f.id, id);
        assert_eq!(t.stats.expired, 1);
    }

    #[test]
    fn idle_way_is_reused_before_lru() {
        const S: u64 = 1_000_000_000;
        let mut t = FlowTable::new(8, 10 * S);
        t.get_or_insert(&key(0), 0);
        for n in 1..8u32 {
            t.get_or_insert(&key(n), 20 * S);
        }
        // Flow 0 has been idle for 21 s (> 10 s): reused without an LRU eviction.
        assert!(t.get_or_insert(&key(50), 21 * S).1);
        assert_eq!(t.stats.evicted_lru, 0);
        assert_eq!(t.stats.expired, 1);
        assert!(!t.get_or_insert(&key(7), 21 * S).1);
    }

    #[test]
    fn many_flows_spread_over_buckets() {
        let mut t = FlowTable::new(DEFAULT_SLOTS, u64::MAX);
        for n in 0..100_000u32 {
            t.get_or_insert(&key(n), n as u64);
        }
        // With a decent hash almost nothing is evicted at ~38 % load.
        assert!(t.stats.evicted_lru < 200, "evicted {}", t.stats.evicted_lru);
        assert_eq!(t.capacity(), DEFAULT_SLOTS);
    }
}
