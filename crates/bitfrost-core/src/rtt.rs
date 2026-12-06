//! Passive round-trip time (SCENES 0, 1.1): measured only from packets that
//! pass by anyway – Bitfrost never sends anything.
//!
//! A *leg* is the time between a packet travelling in one direction past
//! the capture point and the packet that answers it in the other direction:
//! the round trip from the capture point to the receiver of the first
//! packet and back. Sources of legs:
//!
//! - TCP handshake: SYN -> SYN-ACK (leg toward the server), SYN-ACK -> ACK
//!   (leg toward the client),
//! - TCP data: a segment carrying new data -> the first ACK covering it,
//!   only when unambiguous (in order, no retransmission in between – Karn's
//!   rule; a retransmitted segment is never timed),
//! - DNS query -> response (same id), ICMP echo request -> reply (same
//!   id/sequence), QUIC client Initial -> the server's first packet.
//!
//! On the host itself ([`Vantage::Local`]) the RTT to the peer is the leg
//! away from us (outgoing connection: SYN -> SYN-ACK; incoming connection:
//! SYN-ACK -> ACK); the leg toward us is only our own stack delay and is
//! ignored. On a mirror port ([`Vantage::Mirror`], neither side is this
//! host) the RTT between the two observed hosts is the sum of both legs of
//! the same flow; a request/response protocol gives only one leg there and
//! produces no sample.

/// Sequence and acknowledgement numbers farther than this from what the
/// flow has shown so far are treated as a resynchronisation, never timed.
pub const SEQ_WINDOW: u32 = 1 << 24;

/// Statistics of one flow (sent in the flow record).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct RttStats {
    pub min_us: u32,
    pub last_us: u32,
    /// Smoothed RTT (RFC 6298, gain 1/8).
    pub srtt_us: u32,
    pub samples: u32,
    /// Measured between two other hosts (mirror port), not from this host.
    pub mirror: bool,
}

impl RttStats {
    pub fn add(&mut self, us: u32) {
        let us = us.max(1);
        if self.samples == 0 {
            self.min_us = us;
            self.srtt_us = us;
        } else {
            self.min_us = self.min_us.min(us);
            self.srtt_us = ((7 * self.srtt_us as u64 + us as u64) / 8) as u32;
        }
        self.last_us = us;
        self.samples = self.samples.saturating_add(1);
    }

    pub fn measured(&self) -> bool {
        self.samples > 0
    }

    /// Merge the statistics of another flow (per-peer aggregates).
    pub fn merge(&mut self, o: &RttStats) {
        if !o.measured() {
            return;
        }
        if !self.measured() {
            *self = *o;
            return;
        }
        self.min_us = self.min_us.min(o.min_us);
        let n = self.samples as u64 + o.samples as u64;
        self.srtt_us = ((self.srtt_us as u64 * self.samples as u64
            + o.srtt_us as u64 * o.samples as u64)
            / n.max(1)) as u32;
        self.last_us = o.last_us;
        self.samples = n.min(u32::MAX as u64) as u32;
        self.mirror |= o.mirror;
    }
}

/// Where the capture point sits relative to the flow.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Vantage {
    /// On one of the two hosts (or assumed so, e.g. pcap replay).
    #[default]
    Local,
    /// On the path between two other hosts (mirror / span port).
    Mirror,
}

/// TCP part of a packet.
#[derive(Clone, Copy, Debug, Default)]
pub struct TcpSeen {
    /// `parse::tcpflag` bits.
    pub flags: u8,
    pub seq: u32,
    pub ack: u32,
    pub payload_len: u32,
}

/// Request / response protocols (DNS, ICMP echo, QUIC Initial).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ReqResp {
    #[default]
    None,
    Request(u32),
    Response(u32),
}

/// What the tracker needs from one packet.
#[derive(Clone, Copy, Debug, Default)]
pub struct Seen {
    pub ts_ns: u64,
    /// Direction: 0 = lo -> hi, 1 = hi -> lo (flow key order).
    pub dir: usize,
    pub tcp: Option<TcpSeen>,
    pub req: ReqResp,
}

const SYN: u8 = 0x02;
const ACK: u8 = 0x10;
const RST: u8 = 0x04;

// Handshake state bits.
const HS_SYN_RETX: u8 = 1;
const HS_SYNACK_RETX: u8 = 2;
const HS_ACK_DONE: u8 = 4;
const HS_SYN: u8 = 8;
const HS_SYNACK: u8 = 16;

/// Per-flow RTT state (lives in the flow table).
#[derive(Clone, Copy, Debug, Default)]
pub struct RttTracker {
    pub stats: RttStats,
    vantage: Vantage,
    /// Direction travelling away from this host.
    away: u8,
    syn_ts: u64,
    synack_ts: u64,
    syn_dir: u8,
    synack_seq: u32,
    hs: u8,
    /// Next expected sequence number per direction.
    nxt: [u32; 2],
    nxt_ok: [bool; 2],
    /// Timed segment per direction: end sequence and time.
    pend_end: [u32; 2],
    pend_ts: [u64; 2],
    pend: [bool; 2],
    /// Outstanding request per direction.
    req_ts: [u64; 2],
    req_key: [u32; 2],
    req: [bool; 2],
    req_retx: [bool; 2],
    /// Last leg per direction (mirror sums).
    legs: [u32; 2],
    /// Clock of the last flow record that carried these statistics.
    pub rec_ns: u64,
    /// New sample since the last flow record.
    pub dirty: bool,
}

#[inline]
fn seq_diff(a: u32, b: u32) -> i32 {
    a.wrapping_sub(b) as i32
}

#[inline]
fn in_window(d: i32) -> bool {
    d.unsigned_abs() < SEQ_WINDOW
}

fn us(from: u64, to: u64) -> Option<u32> {
    (to >= from).then(|| ((to - from) / 1000).min(u32::MAX as u64) as u32)
}

impl RttTracker {
    /// Capture position and the direction away from this host (0/1); may
    /// change while the flow learns its local side.
    pub fn configure(&mut self, vantage: Vantage, away: usize) {
        self.vantage = vantage;
        self.away = away.min(1) as u8;
    }

    pub fn vantage(&self) -> Vantage {
        self.vantage
    }

    /// Whether legs of direction `d` are useful.
    fn wanted(&self, d: usize) -> bool {
        self.vantage == Vantage::Mirror || d == self.away as usize
    }

    fn sample(&mut self, d: usize, v: Option<u32>) {
        let Some(v) = v else { return };
        match self.vantage {
            Vantage::Local => {
                if d == self.away as usize {
                    self.stats.add(v);
                    self.dirty = true;
                }
            }
            Vantage::Mirror => {
                self.legs[d] = v.max(1);
                let other = self.legs[1 - d];
                if other > 0 {
                    self.stats.add(v.saturating_add(other));
                    self.stats.mirror = true;
                    self.dirty = true;
                }
            }
        }
    }

    /// Feed one packet of the flow.
    pub fn on_packet(&mut self, s: &Seen) {
        let d = s.dir.min(1);
        if let Some(t) = s.tcp {
            self.tcp(s.ts_ns, d, t);
        }
        match s.req {
            ReqResp::None => {}
            ReqResp::Request(k) => {
                if !self.wanted(d) {
                    return;
                }
                if self.req[d] && self.req_key[d] == k {
                    // Sent again before an answer: the answer cannot be
                    // attributed to one of them (Karn).
                    self.req_retx[d] = true;
                } else {
                    self.req[d] = true;
                    self.req_retx[d] = false;
                    self.req_key[d] = k;
                    self.req_ts[d] = s.ts_ns;
                }
            }
            ReqResp::Response(k) => {
                let e = 1 - d;
                if self.req[e] && self.req_key[e] == k {
                    self.req[e] = false;
                    if !self.req_retx[e] {
                        let v = us(self.req_ts[e], s.ts_ns);
                        self.sample(e, v);
                    }
                }
            }
        }
    }

    fn tcp(&mut self, ts: u64, d: usize, t: TcpSeen) {
        if t.flags & RST != 0 {
            self.pend = [false; 2];
            return;
        }
        if t.flags & SYN != 0 {
            if t.flags & ACK == 0 {
                if self.hs & HS_SYN != 0 {
                    if self.syn_dir as usize == d {
                        self.hs |= HS_SYN_RETX;
                    }
                } else {
                    self.hs |= HS_SYN;
                    self.syn_ts = ts;
                    self.syn_dir = d as u8;
                }
            } else if self.hs & HS_SYNACK != 0 {
                self.hs |= HS_SYNACK_RETX;
            } else {
                self.hs |= HS_SYNACK;
                self.synack_ts = ts;
                self.synack_seq = t.seq;
                if self.hs & HS_SYN != 0
                    && self.syn_dir as usize != d
                    && self.hs & HS_SYN_RETX == 0
                    && self.wanted(1 - d)
                {
                    let v = us(self.syn_ts, ts);
                    self.sample(1 - d, v);
                }
            }
            self.nxt[d] = t.seq.wrapping_add(1);
            self.nxt_ok[d] = true;
            return;
        }
        // The client's ACK of the SYN-ACK: leg toward the client.
        if self.hs & HS_SYNACK != 0
            && self.hs & HS_ACK_DONE == 0
            && self.syn_dir as usize == d
            && t.flags & ACK != 0
            && t.ack == self.synack_seq.wrapping_add(1)
        {
            self.hs |= HS_ACK_DONE;
            if self.hs & HS_SYNACK_RETX == 0 && self.wanted(1 - d) {
                let v = us(self.synack_ts, ts);
                self.sample(1 - d, v);
            }
        }
        // This packet acknowledges data of the other direction.
        let e = 1 - d;
        if t.flags & ACK != 0 && self.pend[e] {
            let past_end = seq_diff(t.ack, self.pend_end[e]);
            let to_nxt = seq_diff(self.nxt[e], t.ack);
            if past_end >= 0 && to_nxt >= 0 && in_window(past_end) && in_window(to_nxt) {
                self.pend[e] = false;
                let v = us(self.pend_ts[e], ts);
                self.sample(e, v);
            }
        }
        // New data in this direction.
        if t.payload_len == 0 {
            return;
        }
        let end = t.seq.wrapping_add(t.payload_len);
        if !self.nxt_ok[d] {
            self.nxt[d] = end;
            self.nxt_ok[d] = true;
            self.start(d, end, ts);
            return;
        }
        let diff = seq_diff(t.seq, self.nxt[d]);
        if !in_window(diff) {
            // Far away: resynchronise, time nothing.
            self.nxt[d] = end;
            self.pend[d] = false;
        } else if diff >= 0 {
            self.nxt[d] = end;
            self.start(d, end, ts);
        } else {
            // Retransmission (or overlap): a timed segment it covers is no
            // longer unambiguous.
            if self.pend[d] && seq_diff(t.seq, self.pend_end[d]) < 0 {
                self.pend[d] = false;
            }
            if seq_diff(end, self.nxt[d]) > 0 {
                self.nxt[d] = end;
            }
        }
    }

    fn start(&mut self, d: usize, end: u32, ts: u64) {
        if !self.pend[d] && self.wanted(d) {
            self.pend[d] = true;
            self.pend_end[d] = end;
            self.pend_ts[d] = ts;
        }
    }
}

/// Region of a demo / fixture peer (deterministic RTTs so the scenes have
/// data in demo): documentation and private address ranges only.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DemoRegion {
    Lan,
    Cz,
    Eu,
    Us,
    Asia,
}

impl DemoRegion {
    /// Typical round trip in microseconds.
    pub fn rtt_us(self) -> u32 {
        match self {
            DemoRegion::Lan => 300,
            DemoRegion::Cz => 8_000,
            DemoRegion::Eu => 25_000,
            DemoRegion::Us => 110_000,
            DemoRegion::Asia => 250_000,
        }
    }

    /// Region of an address of the demo generator and the fixtures:
    /// private = LAN; 192.0.2.0/24 = CZ; 198.51.100.0/24 = EU;
    /// 203.0.113.0/24 below .128 = US, from .128 = Asia; IPv6: the LAN's
    /// 2001:db8:1::/48 = LAN, the rest of 2001:db8::/32 by the last byte.
    pub fn of(ip: &[u8; 16], v6: bool) -> DemoRegion {
        if crate::classifier::is_private(ip, v6) {
            return DemoRegion::Lan;
        }
        if v6 && ip[..6] == [0x20, 0x01, 0x0d, 0xb8, 0, 1] {
            // 2001:db8:1::/48 is the demo LAN's own prefix.
            return DemoRegion::Lan;
        }
        if v6 {
            return match ip[15] % 4 {
                0 => DemoRegion::Cz,
                1 => DemoRegion::Eu,
                2 => DemoRegion::Us,
                _ => DemoRegion::Asia,
            };
        }
        match (ip[0], ip[1], ip[2]) {
            (192, 0, 2) => DemoRegion::Cz,
            (198, 51, 100) => DemoRegion::Eu,
            (203, 0, 113) if ip[3] < 128 => DemoRegion::Us,
            (203, 0, 113) => DemoRegion::Asia,
            _ if ip[3].is_multiple_of(2) => DemoRegion::Eu,
            _ => DemoRegion::Us,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const MS: u64 = 1_000_000;

    fn tcp(ts: u64, dir: usize, flags: u8, seq: u32, ack: u32, len: u32) -> Seen {
        Seen {
            ts_ns: ts,
            dir,
            tcp: Some(TcpSeen {
                flags,
                seq,
                ack,
                payload_len: len,
            }),
            req: ReqResp::None,
        }
    }

    #[test]
    fn outgoing_handshake_times_syn_to_synack() {
        let mut t = RttTracker::default();
        t.configure(Vantage::Local, 0);
        t.on_packet(&tcp(100 * MS, 0, SYN, 1000, 0, 0));
        t.on_packet(&tcp(125 * MS, 1, SYN | ACK, 5000, 1001, 0));
        t.on_packet(&tcp(125 * MS + 20_000, 0, ACK, 1001, 5001, 0));
        assert_eq!(t.stats.samples, 1);
        assert_eq!(t.stats.min_us, 25_000);
        assert!(!t.stats.mirror);
    }

    #[test]
    fn incoming_handshake_times_synack_to_ack() {
        let mut t = RttTracker::default();
        // We are hi; packets hi -> lo (dir 1) travel away from us.
        t.configure(Vantage::Local, 1);
        t.on_packet(&tcp(0, 0, SYN, 1000, 0, 0));
        t.on_packet(&tcp(50_000, 1, SYN | ACK, 7000, 1001, 0));
        t.on_packet(&tcp(110 * MS + 50_000, 0, ACK, 1001, 7001, 0));
        assert_eq!(t.stats.samples, 1);
        assert_eq!(t.stats.last_us, 110_000);
    }

    #[test]
    fn retransmitted_syn_is_not_timed() {
        let mut t = RttTracker::default();
        t.configure(Vantage::Local, 0);
        t.on_packet(&tcp(0, 0, SYN, 1, 0, 0));
        t.on_packet(&tcp(1000 * MS, 0, SYN, 1, 0, 0));
        t.on_packet(&tcp(1010 * MS, 1, SYN | ACK, 9, 2, 0));
        assert_eq!(t.stats.samples, 0);
    }

    #[test]
    fn data_and_ack_with_karn() {
        let mut t = RttTracker::default();
        t.configure(Vantage::Local, 0);
        t.on_packet(&tcp(0, 0, SYN, 100, 0, 0));
        t.on_packet(&tcp(8 * MS, 1, SYN | ACK, 900, 101, 0));
        t.on_packet(&tcp(8 * MS, 0, ACK, 101, 901, 0));
        // Segment 101..1101, acked 9 ms later.
        t.on_packet(&tcp(10 * MS, 0, ACK, 101, 901, 1000));
        t.on_packet(&tcp(19 * MS, 1, ACK, 901, 1101, 0));
        assert_eq!(t.stats.samples, 2);
        assert_eq!(t.stats.last_us, 9_000);
        assert_eq!(t.stats.min_us, 8_000);
        // Segment 1101..2101 retransmitted before its ACK: not timed.
        t.on_packet(&tcp(30 * MS, 0, ACK, 1101, 901, 1000));
        t.on_packet(&tcp(230 * MS, 0, ACK, 1101, 901, 1000));
        t.on_packet(&tcp(240 * MS, 1, ACK, 901, 2101, 0));
        assert_eq!(t.stats.samples, 2);
        // An ACK far outside the window is ignored.
        t.on_packet(&tcp(250 * MS, 0, ACK, 2101, 901, 500));
        t.on_packet(&tcp(260 * MS, 1, ACK, 901, 0x8000_0000, 0));
        assert_eq!(t.stats.samples, 2);
        t.on_packet(&tcp(261 * MS, 1, ACK, 901, 2601, 0));
        assert_eq!(t.stats.samples, 3);
        assert_eq!(t.stats.last_us, 11_000);
        // Smoothed: 8000 -> 8125 -> 8484 (1/8 gain).
        assert_eq!(t.stats.srtt_us, (7 * 8125 + 11_000) / 8);
    }

    #[test]
    fn inbound_data_is_not_an_rtt_on_the_host() {
        let mut t = RttTracker::default();
        t.configure(Vantage::Local, 0);
        t.on_packet(&tcp(0, 1, ACK, 5000, 100, 1000));
        t.on_packet(&tcp(40 * MS, 0, ACK, 100, 6000, 0));
        assert_eq!(t.stats.samples, 0);
    }

    #[test]
    fn random_sequence_numbers_never_produce_samples() {
        let mut t = RttTracker::default();
        t.configure(Vantage::Local, 0);
        let mut r = crate::Rng::new(5);
        for i in 0..2000u64 {
            let seq = r.next_u32();
            t.on_packet(&tcp(i * MS, (i % 2) as usize, ACK, seq, seq ^ 0x5555, 500));
        }
        assert!(t.stats.samples < 3, "{:?}", t.stats);
    }

    #[test]
    fn mirror_sums_both_legs() {
        let mut t = RttTracker::default();
        t.configure(Vantage::Mirror, 0);
        t.on_packet(&tcp(0, 0, SYN, 1, 0, 0));
        t.on_packet(&tcp(20 * MS, 1, SYN | ACK, 50, 2, 0));
        assert_eq!(t.stats.samples, 0, "one leg is not an RTT");
        t.on_packet(&tcp(25 * MS, 0, ACK, 2, 51, 0));
        assert_eq!(t.stats.samples, 1);
        assert_eq!(t.stats.min_us, 25_000);
        assert!(t.stats.mirror);
        // A request/response gives one leg only.
        let mut u = RttTracker::default();
        u.configure(Vantage::Mirror, 0);
        u.on_packet(&Seen {
            ts_ns: 0,
            dir: 0,
            tcp: None,
            req: ReqResp::Request(7),
        });
        u.on_packet(&Seen {
            ts_ns: 5 * MS,
            dir: 1,
            tcp: None,
            req: ReqResp::Response(7),
        });
        assert_eq!(u.stats.samples, 0);
    }

    #[test]
    fn request_response_and_duplicates() {
        let mut t = RttTracker::default();
        t.configure(Vantage::Local, 0);
        let req = |ts, k| Seen {
            ts_ns: ts,
            dir: 0,
            tcp: None,
            req: ReqResp::Request(k),
        };
        let resp = |ts, k| Seen {
            ts_ns: ts,
            dir: 1,
            tcp: None,
            req: ReqResp::Response(k),
        };
        t.on_packet(&req(0, 1));
        t.on_packet(&resp(300_000, 2));
        assert_eq!(t.stats.samples, 0, "other id");
        t.on_packet(&resp(400_000, 1));
        assert_eq!((t.stats.samples, t.stats.min_us), (1, 400));
        t.on_packet(&req(MS, 3));
        t.on_packet(&req(2 * MS, 3));
        t.on_packet(&resp(3 * MS, 3));
        assert_eq!(t.stats.samples, 1, "a repeated request is not timed");
    }

    #[test]
    fn merge_and_regions() {
        let mut a = RttStats::default();
        a.add(10_000);
        let mut b = RttStats::default();
        b.add(30_000);
        b.add(30_000);
        let mut m = RttStats::default();
        m.merge(&a);
        m.merge(&b);
        assert_eq!(m.min_us, 10_000);
        assert_eq!(m.samples, 3);
        assert_eq!(m.srtt_us, (10_000 + 2 * 30_000) / 3);
        let ip = |a: [u8; 4]| {
            let mut v = [0u8; 16];
            v[..4].copy_from_slice(&a);
            v
        };
        assert_eq!(
            DemoRegion::of(&ip([192, 168, 1, 1]), false),
            DemoRegion::Lan
        );
        assert_eq!(DemoRegion::of(&ip([192, 0, 2, 9]), false), DemoRegion::Cz);
        assert_eq!(
            DemoRegion::of(&ip([198, 51, 100, 9]), false),
            DemoRegion::Eu
        );
        assert_eq!(DemoRegion::of(&ip([203, 0, 113, 9]), false), DemoRegion::Us);
        assert_eq!(
            DemoRegion::of(&ip([203, 0, 113, 200]), false),
            DemoRegion::Asia
        );
    }
}
