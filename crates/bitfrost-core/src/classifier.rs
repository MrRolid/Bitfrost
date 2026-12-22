//! Per-packet hot path (SPEC 5.4): parse -> flow lookup -> L7 signature on
//! the first packets of each direction -> payload class (known protocol
//! first, sampled entropy / chi-square otherwise) -> fixed-size `Event`.
//!
//! One `Classifier` per capture thread. No allocation per packet except the
//! rare decoded string, which goes through the rate-limited side channel.
//! The L7 engine (M2) sees payload packets until a flow has told it what it
//! needs; its strings and flow records leave through [`Output`].

use std::net::IpAddr;

use crate::app::detect::{self as l7detect, Strength};
use crate::app::{self as l7engine, Note};
use crate::entropy;
use crate::event::{
    Event, FlowRecord, NameKind, Output, PayloadSample, StrKind, StringEvent, class, flags, kind,
    l7,
};
use crate::flow::{Flow, FlowKey, FlowTable, LocalSide};
use crate::parse::{self, L3, L4, LinkDir, Packet, tcpflag};
use crate::rtt::{self, ReqResp, Vantage};
use crate::visual::VisualClass;

/// Payload packets per direction inspected for an L7 verdict (SPEC: ~4).
pub const L7_TRIES: u8 = 4;
/// A packet that carries a login counts as this many bytes, whatever its
/// real length: that would tell the length of the password.
pub const LOGIN_LEN: u16 = 64;
/// Bytes of payload used for the entropy sample (SPEC 2.3: up to 256 B).
pub const SAMPLE_BYTES: usize = 256;
/// After the first RTT sample a flow record carries new RTT statistics at
/// most this often.
pub const RTT_RECORD_NS: u64 = 1_000_000_000;

/// Request / response role of a packet for the RTT: DNS (port 53, by id),
/// ICMP echo (by identifier and sequence), QUIC (the first long-header
/// packet of the client, answered by the server's first packet). `pkts`
/// already counts this packet.
fn req_resp(p: &Packet<'_>, pkts: [u32; 2]) -> ReqResp {
    match p.l4 {
        L4::Icmp | L4::Icmpv6 => match (p.l4, p.icmp_type) {
            (L4::Icmp, 8) | (L4::Icmpv6, 128) => ReqResp::Request(p.icmp_rest),
            (L4::Icmp, 0) | (L4::Icmpv6, 129) => ReqResp::Response(p.icmp_rest),
            _ => ReqResp::None,
        },
        L4::Udp if (p.sport == 53 || p.dport == 53) && !p.ip_mcast && p.payload.len() >= 12 => {
            let id = u16::from_be_bytes([p.payload[0], p.payload[1]]) as u32;
            if p.payload[2] & 0x80 == 0 {
                ReqResp::Request(id)
            } else {
                ReqResp::Response(id)
            }
        }
        L4::Udp if p.sport == 443 || p.dport == 443 => {
            let total = pkts[0] + pkts[1];
            let long = p.payload.first().is_some_and(|b| b & 0xc0 == 0xc0);
            if total == 1 && long && p.dport == 443 {
                ReqResp::Request(u32::MAX)
            } else if p.sport == 443 && (pkts[0] == 1 || pkts[1] == 1) && total > 1 {
                ReqResp::Response(u32::MAX)
            } else {
                ReqResp::None
            }
        }
        _ => ReqResp::None,
    }
}

#[derive(Clone, Debug)]
pub struct Config {
    pub flow_slots: usize,
    pub idle_ns: u64,
    /// Analyse the payload of every n-th packet of a flow (after the first 4).
    pub sample_every: u32,
    /// Anomaly detectors (SPEC 2.7).
    pub watch: crate::watch::WatchConfig,
}

impl Default for Config {
    fn default() -> Self {
        Config {
            flow_slots: crate::flow::DEFAULT_SLOTS,
            idle_ns: 120_000_000_000,
            sample_every: 8,
            watch: crate::watch::WatchConfig::default(),
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Stats {
    pub packets: u64,
    pub parse_errors: u64,
    pub events: u64,
    pub entropy_samples: u64,
    pub l7_inspected: u64,
    pub flow_records: u64,
}

/// One captured frame as handed over by a source.
#[derive(Clone, Copy, Debug)]
pub struct RawPacket<'a> {
    pub ts_ns: u64,
    /// pcap LINKTYPE_* of `data`.
    pub linktype: u32,
    pub data: &'a [u8],
    /// Original length on the wire (`data` may be cut by the snaplen).
    pub wire_len: u32,
    /// Direction from the link layer, if the source knows it.
    pub dir: LinkDir,
    pub source_id: u8,
}

pub struct Classifier {
    table: FlowTable,
    local_v4: Vec<[u8; 4]>,
    local_v6: Vec<[u8; 16]>,
    cfg: Config,
    engine: l7engine::Engine,
    notes: Vec<Note>,
    pub watch: crate::watch::Watch,
    /// Capture mode, local networks and gateways (rc7).
    pub net: crate::netmodel::NetModel,
    pub stats: Stats,
}

/// Private / local-scope address: used as a direction heuristic when the
/// host's own addresses are unknown (pcap replay).
pub fn is_private(ip: &[u8; 16], v6: bool) -> bool {
    if v6 {
        (ip[0] & 0xfe) == 0xfc
            || (ip[0] == 0xfe && ip[1] & 0xc0 == 0x80)
            || ip == &[0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1]
    } else {
        ip[0] == 10
            || (ip[0] == 172 && (16..32).contains(&ip[1]))
            || (ip[0] == 192 && ip[1] == 168)
            || (ip[0] == 100 && (64..128).contains(&ip[1]))
            || (ip[0] == 169 && ip[1] == 254)
            || ip[0] == 127
    }
}

impl Classifier {
    pub fn new(cfg: Config) -> Classifier {
        let watch = crate::watch::Watch::new(cfg.watch.clone());
        let net = crate::netmodel::NetModel::new(
            cfg.watch.capture.clone(),
            crate::netmodel::Vantage::Replay,
            &[],
        );
        Classifier {
            net,
            table: FlowTable::new(cfg.flow_slots, cfg.idle_ns),
            local_v4: Vec::new(),
            local_v6: Vec::new(),
            cfg,
            engine: l7engine::Engine::new(),
            notes: Vec::with_capacity(8),
            watch,
            stats: Stats::default(),
        }
    }

    /// This host's addresses (for exact in/out direction).
    pub fn set_local_addrs(&mut self, addrs: impl IntoIterator<Item = IpAddr>) {
        self.local_v4.clear();
        self.local_v6.clear();
        for a in addrs {
            match a {
                IpAddr::V4(v) => self.local_v4.push(v.octets()),
                IpAddr::V6(v) => self.local_v6.push(v.octets()),
            }
        }
    }

    /// Where the source sits (a live interface with these addresses, a
    /// replay, the demo): the capture mode depends on it.
    pub fn set_vantage(&mut self, v: crate::netmodel::Vantage, addrs: &[IpAddr]) {
        self.net.set_vantage(v, addrs);
    }

    /// The capture interface's own subnets and default-route gateways
    /// (live capture, rc8): on-link pairing and the gateway label.
    pub fn set_iface_nets(&mut self, nets: Vec<crate::netmodel::Cidr>, routes: Vec<IpAddr>) {
        self.net.set_iface_nets(nets);
        self.net.set_routes(routes);
    }

    /// Publish the capture mode and the observed network to the viewer.
    pub fn set_net_shared(&mut self, s: crate::netmodel::Shared) {
        self.net.set_shared(s);
    }

    pub fn flows(&self) -> &FlowTable {
        &self.table
    }

    pub fn engine(&self) -> &l7engine::Engine {
        &self.engine
    }

    fn is_local(&self, ip: &[u8; 16], v6: bool) -> bool {
        if v6 {
            self.local_v6.iter().any(|a| a == ip)
        } else {
            self.local_v4.iter().any(|a| a[..] == ip[..4])
        }
    }

    /// Classify one frame; decoded strings go to `strings`, flow records
    /// are discarded.
    #[inline]
    pub fn process<S: FnMut(StringEvent)>(
        &mut self,
        f: &RawPacket<'_>,
        strings: &mut S,
    ) -> Option<Event> {
        self.process_with(f, strings)
    }

    /// Classify one frame; strings and flow records go to `out`.
    #[inline]
    pub fn process_with<O: Output + ?Sized>(
        &mut self,
        f: &RawPacket<'_>,
        out: &mut O,
    ) -> Option<Event> {
        let RawPacket {
            ts_ns,
            linktype,
            data,
            wire_len,
            dir,
            source_id,
        } = *f;
        self.stats.packets += 1;
        let mut p = match parse::parse(linktype, data, wire_len) {
            Ok(p) => p,
            Err(_) => {
                self.stats.parse_errors += 1;
                return None;
            }
        };
        if p.link_dir == LinkDir::Unknown {
            p.link_dir = dir;
        }
        self.net.observe(&p, ts_ns);
        let mut ev = Event {
            ts_ns,
            len: p.wire_len.min(u16::MAX as u32) as u16,
            source_id,
            ..Default::default()
        };
        if p.l2_bcast || p.l2_mcast || p.ip_bcast || p.ip_mcast {
            ev.flags |= flags::BCAST;
        }
        match p.l3 {
            L3::Arp => self.arp(&p, &mut ev, out),
            L3::Other | L3::None => {
                ev.kind = kind::OTHER;
                ev.class = class::PLAIN_BINARY;
                ev.flow_id = 0x4000_0000 | p.ethertype as u32;
                if p.link_dir == LinkDir::Out {
                    ev.flags |= flags::OUT;
                }
                copy_sample(&mut ev, p.payload);
                // A switch announcing itself (Topology map).
                if let Some(a) = crate::l2::announce(&p) {
                    out.string(StringEvent {
                        ts_ns,
                        flow_id: ev.flow_id,
                        source_id,
                        kind: StrKind::Device,
                        vclass: VisualClass::Broadcast,
                        text: crate::l2::summary(&a),
                    });
                }
            }
            L3::Ipv4 | L3::Ipv6 => {
                // First of all: may this packet's bytes be shown?
                let seen = self.watch.inspect_login(&p, ts_ns);
                self.ip(&p, seen, &mut ev, out);
            }
        }
        // Anomaly detectors: the only source of anomalies (SCENES 0.1).
        // A source address reached through a router is not its MAC's
        // (rc8): the Watcher binds MACs to on-link addresses only.
        let on_link = match p.l3 {
            L3::Ipv4 | L3::Ipv6 => self.net.is_on_link(&p.src_ip, p.is_v6()),
            _ => true,
        };
        self.watch.set_src_on_link(on_link);
        self.watch.set_link_known(self.net.link_known());
        let v = self.watch.check_from(&p, ts_ns, source_id);
        if v.mark {
            ev.flags |= flags::ANOMALY;
        }
        self.notes(ts_ns, ev.flow_id, source_id, out);
        self.stats.events += 1;
        Some(ev)
    }

    fn notes<O: Output + ?Sized>(&mut self, ts_ns: u64, flow_id: u32, source_id: u8, out: &mut O) {
        for n in self.watch.drain_notes() {
            out.string(StringEvent {
                ts_ns,
                flow_id,
                source_id,
                kind: StrKind::Anomaly,
                vclass: VisualClass::Anomaly,
                text: n.text,
            });
        }
    }

    /// The source ended at `ts_ns`: the Watcher's last counters.
    pub fn finish<O: Output + ?Sized>(&mut self, ts_ns: u64, out: &mut O) {
        self.watch.finish();
        self.notes(ts_ns, 0, 0, out);
    }

    fn arp<O: Output + ?Sized>(&mut self, p: &Packet<'_>, ev: &mut Event, out_: &mut O) {
        let a = &p.arp;
        ev.kind = kind::ARP;
        ev.class = class::PLAIN_BINARY;
        ev.entropy = 100;
        let mut s = [0u8; 8];
        s[..4].copy_from_slice(&a.sender_ip);
        s[4..].copy_from_slice(&a.target_ip);
        ev.sample = s;
        ev.flow_id = 0x5000_0000 | (u32::from_be_bytes(a.sender_ip) & 0x0fff_ffff);
        let out = p.link_dir == LinkDir::Out
            || (p.link_dir == LinkDir::Unknown && self.local_v4.contains(&a.sender_ip));
        if out {
            ev.flags |= flags::OUT;
        }
        let ip = |v: [u8; 4]| crate::markup::ip(&format!("{}.{}.{}.{}", v[0], v[1], v[2], v[3]));
        let mac = |m: [u8; 6]| {
            crate::markup::mac(&format!(
                "{:02x}:{:02x}:{:02x}:{:02x}:{:02x}:{:02x}",
                m[0], m[1], m[2], m[3], m[4], m[5]
            ))
        };
        let text = match a.op {
            1 if a.sender_ip == a.target_ip => {
                format!("gratuitous {} is-at {}", ip(a.sender_ip), mac(a.sender_mac))
            }
            1 => format!("who-has {} tell {}", ip(a.target_ip), ip(a.sender_ip)),
            2 => format!("{} is-at {}", ip(a.sender_ip), mac(a.sender_mac)),
            _ => return,
        };
        out_.string(StringEvent {
            ts_ns: ev.ts_ns,
            flow_id: ev.flow_id,
            source_id: ev.source_id,
            kind: StrKind::Arp,
            vclass: VisualClass::Broadcast,
            text,
        });
    }

    fn ip<O: Output + ?Sized>(
        &mut self,
        p: &Packet<'_>,
        seen: crate::watch::login::Seen,
        ev: &mut Event,
        out_: &mut O,
    ) {
        if seen.secret || seen.login.is_some() {
            ev.len = LOGIN_LEN;
        }
        let Some((key, fwd)) = FlowKey::from_packet(p) else {
            return;
        };
        let v6 = key.v6;
        // Local side must be computed before borrowing the flow mutably.
        let lo_local = self.is_local(&key.lo_ip, v6);
        let hi_local = self.is_local(&key.hi_ip, v6);
        let sample_every = self.cfg.sample_every.max(1);
        // Mirror port: we know our addresses, neither side is one of them
        // and the link layer does not say the packet is ours.
        // In mirror mode every flow is an observed pair.
        let mirror = self.net.mirror()
            || ((!self.local_v4.is_empty() || !self.local_v6.is_empty())
                && !lo_local
                && !hi_local
                && p.link_dir == LinkDir::Unknown);
        let (flow, new) = self.table.get_or_insert(&key, ev.ts_ns);
        let d = if fwd { 0 } else { 1 };
        if new {
            flow.lo_initiated = fwd;
            flow.macs = if fwd {
                [p.src_mac, p.dst_mac]
            } else {
                [p.dst_mac, p.src_mac]
            };
            flow.local = if lo_local {
                LocalSide::Lo
            } else if hi_local {
                LocalSide::Hi
            } else {
                LocalSide::Unknown
            };
        }
        // Learn the local side from the link direction when available.
        if flow.local == LocalSide::Unknown {
            flow.local = match (p.link_dir, fwd) {
                (LinkDir::Out, true) | (LinkDir::In, false) => LocalSide::Lo,
                (LinkDir::Out, false) | (LinkDir::In, true) => LocalSide::Hi,
                _ => {
                    // Heuristic: the local-network side, else the initiator.
                    let lp = self.net.is_local(&key.lo_ip, v6);
                    let hp = self.net.is_local(&key.hi_ip, v6);
                    match (lp, hp) {
                        (true, false) => LocalSide::Lo,
                        (false, true) => LocalSide::Hi,
                        _ => {
                            if flow.lo_initiated {
                                LocalSide::Lo
                            } else {
                                LocalSide::Hi
                            }
                        }
                    }
                }
            };
        }
        flow.last_ns = ev.ts_ns;
        flow.pkts[d] = flow.pkts[d].saturating_add(1);
        flow.bytes[d] += p.wire_len as u64;

        let src_is_lo = fwd;
        let out = match p.link_dir {
            LinkDir::Out => true,
            LinkDir::In => false,
            LinkDir::Unknown => {
                (src_is_lo && flow.local == LocalSide::Lo)
                    || (!src_is_lo && flow.local == LocalSide::Hi)
            }
        };
        if out {
            ev.flags |= flags::OUT;
        }
        ev.src_port = p.sport;
        ev.dst_port = p.dport;
        if matches!(p.l4, L4::Icmp | L4::Icmpv6) {
            // ICMP has no ports: carry type and code (echo request vs reply).
            ev.src_port = (p.icmp_type as u16) << 8 | p.icmp_code as u16;
            ev.dst_port = 0;
        }
        ev.kind = match p.l4 {
            L4::Tcp => kind::TCP,
            L4::Udp => kind::UDP,
            L4::Icmp | L4::Icmpv6 => kind::ICMP,
            _ => kind::OTHER,
        };
        if p.l4 == L4::Tcp {
            let f = p.tcp_flags;
            flow.tcp_flags_seen |= f;
            if f & tcpflag::SYN != 0 {
                ev.flags |= flags::SYN;
            }
            if f & tcpflag::ACK != 0 {
                ev.flags |= flags::ACK;
            }
            if f & tcpflag::FIN != 0 {
                ev.flags |= flags::FIN;
            }
            if f & tcpflag::RST != 0 {
                ev.flags |= flags::RST;
            }
            if f & tcpflag::PSH != 0 {
                ev.flags |= flags::PSH;
            }
        }

        // Passive RTT (we never send anything).
        let vantage = if mirror {
            Vantage::Mirror
        } else {
            Vantage::Local
        };
        let away = if flow.local == LocalSide::Hi { 1 } else { 0 };
        flow.rtt.configure(vantage, away);
        flow.rtt.on_packet(&rtt::Seen {
            ts_ns: ev.ts_ns,
            dir: d,
            tcp: (p.l4 == L4::Tcp).then_some(rtt::TcpSeen {
                flags: p.tcp_flags,
                seq: p.tcp_seq,
                ack: p.tcp_ack,
                payload_len: p.payload_len,
            }),
            req: req_resp(p, flow.pkts),
        });

        // L7: port at flow start, signatures on the first payload packets.
        if !flow.l7_final {
            if new && let Some((proto, s)) = l7detect::detect(&Packet { payload: &[], ..*p }) {
                flow.l7 = proto;
                flow.l7_final = s == Strength::Signature;
            }
            if !p.payload.is_empty() && flow.l7_tries[d] < L7_TRIES {
                flow.l7_tries[d] += 1;
                // What a user types must not look like a signature.
                let seen_p = if seen.secret && flow.l7 != l7::HTTP {
                    Packet { payload: &[], ..*p }
                } else {
                    *p
                };
                if let Some((proto, s)) = l7detect::detect(&seen_p) {
                    if s == Strength::Signature {
                        flow.l7 = proto;
                        flow.l7_final = true;
                    } else if flow.l7 == l7::UNKNOWN {
                        flow.l7 = proto;
                    }
                }
            }
            if flow.l7_tries[0] >= L7_TRIES && flow.l7_tries[1] >= L7_TRIES {
                flow.l7_final = true;
            }
        }
        ev.l7 = flow.l7;
        ev.flow_id = flow.id;
        if !seen.redact {
            copy_sample(ev, p.payload);
        }

        // L7 parsers (M2).
        let local_is_lo = flow.local != LocalSide::Hi;
        let remote_ip = if local_is_lo { key.hi_ip } else { key.lo_ip };
        self.notes.clear();
        if p.payload_len > 0 {
            flow.payload_pkts[d] = flow.payload_pkts[d].saturating_add(1);
        }
        if !flow.deep_done
            && !p.payload.is_empty()
            && !seen.secret
            && matches!(p.l4, L4::Tcp | L4::Udp)
        {
            self.stats.l7_inspected += 1;
            let ctx = l7engine::Ctx {
                ts_ns: ev.ts_ns,
                flow_id: flow.id,
                l7: flow.l7,
                tcp: p.l4 == L4::Tcp,
                sport: p.sport,
                dport: p.dport,
                seq: p.tcp_seq,
                payload: p.payload,
                payload_len: p.payload_len,
                from_client: fwd == flow.lo_initiated,
                out,
                dir_pkts: flow.payload_pkts[d] as u32,
                opened: flow.tcp_flags_seen & tcpflag::SYN != 0,
                remote_ip,
                v6,
            };
            if !self.engine.inspect(&ctx, &mut self.notes) {
                flow.deep_done = true;
            }
        }
        let mut name: Option<(NameKind, &str)> = None;
        for n in &self.notes {
            match n {
                Note::Str(k, vc, text) => out_.string(StringEvent {
                    ts_ns: ev.ts_ns,
                    flow_id: flow.id,
                    source_id: ev.source_id,
                    kind: *k,
                    vclass: *vc,
                    text: text.clone(),
                }),
                Note::Name(k, s) => name = Some((*k, s.as_str())),
                Note::Dns(d) => {
                    let mut d = (**d).clone();
                    d.ts_ns = ev.ts_ns;
                    d.flow_id = flow.id;
                    d.source_id = ev.source_id;
                    out_.dns(d);
                }
            }
        }
        let rtt_due = flow.rtt.dirty
            && (flow.rtt.stats.samples == 1
                || ev.ts_ns.saturating_sub(flow.rtt.rec_ns) >= RTT_RECORD_NS);
        if new || flow.rec_l7 != flow.l7 || name.is_some() || rtt_due {
            flow.rec_l7 = flow.l7;
            flow.rtt.dirty = false;
            flow.rtt.rec_ns = ev.ts_ns;
            self.stats.flow_records += 1;
            let mut r = FlowRecord {
                ts_ns: ev.ts_ns,
                flow_id: flow.id,
                source_id: ev.source_id,
                v6,
                ip_proto: key.proto,
                l7: flow.l7,
                local_ip: if local_is_lo { key.lo_ip } else { key.hi_ip },
                remote_ip,
                local_port: if local_is_lo {
                    key.lo_port
                } else {
                    key.hi_port
                },
                remote_port: if local_is_lo {
                    key.hi_port
                } else {
                    key.lo_port
                },
                local_initiated: local_is_lo == flow.lo_initiated,
                local_mac: flow.macs[if local_is_lo { 0 } else { 1 }],
                remote_mac: flow.macs[if local_is_lo { 1 } else { 0 }],
                rtt: flow.rtt.stats,
                ..Default::default()
            };
            if let Some((k, s)) = name {
                r.set_name(k, s);
            }
            out_.flow(r);
        }

        // Payload class.
        let total = flow.pkts[0] + flow.pkts[1];
        let (cls, ent) = if seen.redact {
            // Nothing is computed from bytes that may hold a login.
            (class::PLAIN_TEXT, 140)
        } else {
            payload_class(
                flow,
                p,
                total,
                sample_every,
                &mut self.stats.entropy_samples,
            )
        };
        ev.class = cls;
        ev.entropy = ent;
        if ev.kind == kind::ICMP && ev.class == class::UNKNOWN {
            ev.class = class::PLAIN_BINARY;
        }

        // PayloadSample channel: every n-th payload packet of the flow.
        if !p.payload.is_empty() {
            out_.payload_seen();
            flow.payload_seq = flow.payload_seq.wrapping_add(1).max(1);
            if PayloadSample::due(flow.payload_seq) && !seen.redact {
                out_.payload(PayloadSample::new(
                    ev.ts_ns,
                    flow.id,
                    ev.source_id,
                    ev.class,
                    ent,
                    p.payload,
                ));
            }
        }
    }
}

fn copy_sample(ev: &mut Event, payload: &[u8]) {
    let n = payload.len().min(8);
    ev.sample[..n].copy_from_slice(&payload[..n]);
}

/// Returns (class, entropy) for this packet and updates the flow's cached
/// verdict.
fn payload_class(
    flow: &mut Flow,
    p: &Packet<'_>,
    total: u32,
    every: u32,
    samples: &mut u64,
) -> (u8, u8) {
    let d = p.payload;
    let proto = flow.l7;
    if d.is_empty() {
        return (flow.class, flow.entropy);
    }
    if l7detect::encrypted_protocol(proto) {
        // TLS handshake records are structure, the rest is ciphertext.
        let handshake = proto == l7::TLS && d.first() == Some(&0x16);
        flow.class = class::ENCRYPTED;
        flow.conf = if flow.l7_final { 255 } else { 170 };
        flow.entropy = 250;
        return if handshake {
            (class::PLAIN_BINARY, 180)
        } else {
            (class::ENCRYPTED, 250)
        };
    }
    if proto == l7::SSH {
        if d.starts_with(b"SSH-") {
            return (class::PLAIN_TEXT, 140);
        }
        flow.class = class::ENCRYPTED;
        flow.entropy = 249;
        return (class::ENCRYPTED, 249);
    }
    if l7detect::plaintext_protocol(proto) {
        flow.class = class::PLAIN_TEXT;
        flow.entropy = 140;
        return (class::PLAIN_TEXT, 140);
    }
    // Unknown or content-carrying protocol (HTTP, ...): sampled analysis.
    let sample_now = flow.samples < 4 || total.is_multiple_of(every) || entropy::magic(d).is_some();
    if !sample_now {
        return (flow.class, flow.entropy);
    }
    *samples += 1;
    flow.samples = flow.samples.saturating_add(1);
    let v = entropy::analyze(&d[..d.len().min(SAMPLE_BYTES)]);
    // Flow verdict: keep the more confident one, decay slowly.
    if v.confidence >= flow.conf.saturating_sub(16) || flow.class == class::UNKNOWN {
        flow.class = v.class;
        flow.conf = v.confidence;
    }
    flow.entropy = ((flow.entropy as u16 * 3 + v.entropy as u16) / 4) as u8;
    if flow.samples == 1 {
        flow.entropy = v.entropy;
    }
    (v.class, v.entropy)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Rng;
    use crate::parse::linktype;
    use crate::pktgen::{self, Eth, Ip, Proto};
    use crate::visual::classify as vclass;

    fn run(c: &mut Classifier, frames: &[Vec<u8>]) -> (Vec<Event>, Vec<StringEvent>) {
        let mut strings = Vec::new();
        let evs = frames
            .iter()
            .enumerate()
            .filter_map(|(i, f)| {
                c.process(
                    &RawPacket {
                        ts_ns: i as u64 * 1_000_000,
                        linktype: linktype::ETHERNET,
                        data: f,
                        wire_len: f.len() as u32,
                        dir: LinkDir::Unknown,
                        source_id: 0,
                    },
                    &mut |s| strings.push(s),
                )
            })
            .collect();
        (evs, strings)
    }

    const ME: [u8; 4] = [192, 168, 1, 10];
    const SRV: [u8; 4] = [140, 82, 121, 4];

    fn tcp(out: bool, flags: u8, payload: &[u8]) -> Vec<u8> {
        let (ip, sp, dp) = if out {
            (Ip::v4(ME, SRV), 50000, 443)
        } else {
            (Ip::v4(SRV, ME), 443, 50000)
        };
        pktgen::frame(
            &Eth::default(),
            ip,
            Proto::Tcp {
                sport: sp,
                dport: dp,
                flags,
                seq: 1,
                ack: 1,
            },
            payload,
        )
    }

    #[test]
    fn tls_flow_is_encrypted_with_direction_and_handshake() {
        let mut rng = Rng::new(1);
        let frames = vec![
            tcp(true, tcpflag::SYN, b""),
            tcp(false, tcpflag::SYN | tcpflag::ACK, b""),
            tcp(true, tcpflag::ACK, b""),
            tcp(
                true,
                tcpflag::ACK | tcpflag::PSH,
                &pktgen::tls_client_hello("github.com", &mut rng),
            ),
            tcp(false, tcpflag::ACK, &pktgen::tls_app_data(1200, &mut rng)),
            tcp(true, tcpflag::FIN | tcpflag::ACK, b""),
        ];
        let mut c = Classifier::new(Config {
            flow_slots: 1024,
            ..Default::default()
        });
        let (evs, _) = run(&mut c, &frames);
        assert_eq!(evs.len(), 6);
        assert!(evs.iter().all(|e| e.flow_id == evs[0].flow_id));
        assert!(evs.iter().all(|e| e.l7 == l7::TLS));
        assert!(evs[0].has(flags::SYN) && evs[0].is_outbound());
        assert!(!evs[1].is_outbound() && evs[1].has(flags::ACK));
        assert_eq!(evs[4].class, class::ENCRYPTED);
        assert!(evs[5].has(flags::FIN));
        assert_eq!(vclass(&evs[4]), VisualClass::Tls);
        assert_eq!(c.flows().len(), 1);
    }

    #[test]
    fn local_addresses_decide_direction() {
        let mut c = Classifier::new(Config {
            flow_slots: 1024,
            ..Default::default()
        });
        // Public-to-public: without local info the initiator is "local".
        c.set_local_addrs(["8.8.8.8".parse().unwrap()]);
        let f = pktgen::frame(
            &Eth::default(),
            Ip::v4([1, 2, 3, 4], [8, 8, 8, 8]),
            Proto::Udp {
                sport: 999,
                dport: 53,
            },
            &pktgen::dns_query(1, "example.com", 1),
        );
        let (evs, _) = run(&mut c, &[f]);
        assert!(
            !evs[0].is_outbound(),
            "8.8.8.8 is us, so this packet is inbound"
        );
        assert_eq!(evs[0].l7, l7::DNS);
        assert_eq!(evs[0].class, class::PLAIN_TEXT);
    }

    #[test]
    fn arp_emits_string_and_broadcast() {
        let mut c = Classifier::new(Config {
            flow_slots: 64,
            ..Default::default()
        });
        let f = pktgen::arp_request([2, 0, 0, 0, 0, 9], [192, 168, 1, 1], [192, 168, 1, 77]);
        let (evs, strings) = run(&mut c, &[f]);
        assert_eq!(evs[0].kind, kind::ARP);
        assert!(evs[0].has(flags::BCAST));
        assert_eq!(
            crate::markup::plain(&strings[0].text),
            "who-has 192.168.1.77 tell 192.168.1.1"
        );
        assert_eq!(vclass(&evs[0]), VisualClass::Broadcast);
    }

    #[test]
    fn signatures_and_entropy_fallback() {
        let mut rng = Rng::new(3);
        let udp = |sp, dp, pl: &[u8]| {
            pktgen::frame(
                &Eth::default(),
                Ip::v4(ME, [9, 9, 9, 9]),
                Proto::Udp {
                    sport: sp,
                    dport: dp,
                },
                pl,
            )
        };
        let tcpp = |sp, dp, pl: &[u8]| {
            pktgen::frame(
                &Eth::default(),
                Ip::v4(ME, [9, 9, 9, 9]),
                Proto::Tcp {
                    sport: sp,
                    dport: dp,
                    flags: tcpflag::ACK,
                    seq: 1,
                    ack: 1,
                },
                pl,
            )
        };
        let frames = vec![
            udp(40001, 443, &pktgen::quic_initial(1200, &mut rng)),
            udp(40002, 51820, &pktgen::wireguard(1, 0, &mut rng)),
            udp(40003, 33333, &pktgen::wireguard(4, 512, &mut rng)),
            tcpp(40004, 22, b"SSH-2.0-OpenSSH_9.9\r\n"),
            tcpp(40005, 8000, b"GET /index.html HTTP/1.1\r\nHost: x\r\n\r\n"),
            tcpp(40006, 8000, &pktgen::jpeg_chunk(600, &mut rng)),
            udp(40007, 40008, &pktgen::random(900, &mut rng)),
        ];
        let mut c = Classifier::new(Config {
            flow_slots: 1024,
            ..Default::default()
        });
        let (evs, _) = run(&mut c, &frames);
        assert_eq!(evs[0].l7, l7::QUIC);
        assert_eq!(vclass(&evs[0]), VisualClass::Quic);
        assert_eq!(evs[1].l7, l7::WIREGUARD);
        assert_eq!(
            evs[2].l7,
            l7::WIREGUARD,
            "WireGuard data on a non-standard port"
        );
        assert_eq!(vclass(&evs[2]), VisualClass::Vpn);
        assert_eq!(evs[3].l7, l7::SSH);
        assert_eq!(evs[4].l7, l7::HTTP);
        assert_eq!(evs[4].class, class::PLAIN_TEXT);
        assert_eq!(evs[5].class, class::MEDIA);
        assert_eq!(vclass(&evs[5]), VisualClass::Compressed);
        assert_eq!(evs[6].l7, l7::UNKNOWN);
        assert_eq!(evs[6].class, class::ENCRYPTED);
        assert_eq!(vclass(&evs[6]), VisualClass::UnknownHigh);
    }

    fn run_all(c: &mut Classifier, frames: &[Vec<u8>]) -> (Vec<Event>, crate::Collect) {
        let mut out = crate::Collect::default();
        let evs = frames
            .iter()
            .enumerate()
            .filter_map(|(i, f)| {
                c.process_with(
                    &RawPacket {
                        ts_ns: 1_000_000_000 + i as u64 * 1_000_000,
                        linktype: linktype::ETHERNET,
                        data: f,
                        wire_len: f.len() as u32,
                        dir: LinkDir::Unknown,
                        source_id: 0,
                    },
                    &mut out,
                )
            })
            .collect();
        (evs, out)
    }

    fn tcp_seq(out: bool, sport: u16, dport: u16, seq: u32, payload: &[u8]) -> Vec<u8> {
        let (ip, sp, dp) = if out {
            (Ip::v4(ME, SRV), sport, dport)
        } else {
            (Ip::v4(SRV, ME), dport, sport)
        };
        pktgen::frame(
            &Eth::default(),
            ip,
            Proto::Tcp {
                sport: sp,
                dport: dp,
                flags: tcpflag::ACK | tcpflag::PSH,
                seq,
                ack: 1,
            },
            payload,
        )
    }

    fn texts(o: &crate::Collect) -> Vec<String> {
        o.strings
            .iter()
            .map(|s| format!("{} {}", s.kind.tag(), crate::markup::plain(&s.text)))
            .collect()
    }

    #[test]
    fn split_post_quantum_client_hello_yields_sni_and_ja4() {
        let mut rng = Rng::new(11);
        let rec = pktgen::tls_record(&pktgen::client_hello_msg(
            &pktgen::HelloSpec::chrome_like("portal.corp.test", true),
            &mut rng,
        ));
        let (a, b) = rec.split_at(1448);
        let sh = pktgen::tls_record(&pktgen::server_hello_msg(0x0304, &mut rng));
        let frames = vec![
            tcp(true, tcpflag::SYN, b""),
            tcp(false, tcpflag::SYN | tcpflag::ACK, b""),
            tcp_seq(true, 50000, 443, 1, a),
            tcp_seq(true, 50000, 443, 1 + a.len() as u32, b),
            tcp_seq(false, 50000, 443, 1, &sh),
            tcp_seq(
                false,
                50000,
                443,
                1 + sh.len() as u32,
                &pktgen::tls_app_data(1400, &mut rng),
            ),
        ];
        let mut c = Classifier::new(Config {
            flow_slots: 1024,
            ..Default::default()
        });
        let (evs, out) = run_all(&mut c, &frames);
        let t = texts(&out);
        assert!(
            t.contains(&"sni portal.corp.test · h2 · TLS1.3 · PQ · ECH".to_string()),
            "{t:?}"
        );
        assert!(
            t.iter()
                .any(|s| s.starts_with("ja4 t13d1516h2_8daaf6152771_")),
            "{t:?}"
        );
        let rec = out
            .flows
            .iter()
            .rev()
            .find(|r| r.name_kind == NameKind::Sni)
            .unwrap();
        assert_eq!(rec.name(), "portal.corp.test");
        assert_eq!(rec.flow_id, evs[0].flow_id);
        assert_eq!(rec.remote_port, 443);
        assert!(rec.local_initiated);
        assert_eq!(rec.remote_addr().to_string(), "140.82.121.4");
        // The flow is no longer inspected after the handshake.
        assert!(c.flows().len() == 1 && c.engine().live_states() == 0);
    }

    #[test]
    fn quic_initials_split_over_packets() {
        let mut rng = Rng::new(12);
        let dcid = [0xd1, 0x7a, 0x55, 0x01, 0x02, 0x03, 0x04, 0x05];
        for version in [crate::app::quic::V1, crate::app::quic::V2] {
            let spec = pktgen::HelloSpec::chrome_quic("video.example.net");
            let dgrams = pktgen::quic_client_initials(version, &dcid, &spec, 3, &mut rng);
            assert_eq!(dgrams.len(), 3);
            let frames: Vec<Vec<u8>> = dgrams
                .iter()
                .map(|d| {
                    pktgen::frame(
                        &Eth::default(),
                        Ip::v4(ME, SRV),
                        Proto::Udp {
                            sport: 50123,
                            dport: 443,
                        },
                        d,
                    )
                })
                .collect();
            let mut c = Classifier::new(Config {
                flow_slots: 1024,
                ..Default::default()
            });
            let (evs, out) = run_all(&mut c, &frames);
            assert!(evs.iter().all(|e| e.l7 == l7::QUIC));
            let t = texts(&out);
            assert!(
                t.contains(&"sni video.example.net · h3 · TLS1.3 · PQ · ECH · QUIC".to_string()),
                "{t:?}"
            );
            assert!(t.iter().any(|s| s.starts_with("ja4 q13d03")), "{t:?}");
            // Only the last packet completes the hello.
            assert!(out.strings.iter().all(|s| s.ts_ns == evs[2].ts_ns));
        }
    }

    #[test]
    fn smb_files_with_direction_and_peer() {
        use pktgen::smb;
        let frames = vec![
            tcp_seq(
                true,
                50001,
                445,
                1,
                &smb::tree_connect_req(1, r"\\nas\photos"),
            ),
            tcp_seq(false, 50001, 445, 1, &smb::tree_connect_resp(1, 9)),
            tcp_seq(
                true,
                50001,
                445,
                2,
                &smb::create_req(2, 9, r"2026\holiday.jpg"),
            ),
            tcp_seq(false, 50001, 445, 2, &smb::create_resp(2, 9, 0xabc)),
            tcp_seq(true, 50001, 445, 3, &smb::read_req(3, 9, 0xabc)),
            tcp_seq(true, 50001, 445, 4, &smb::write_req(4, 9, 0xabc, b"data")),
            tcp_seq(false, 50001, 445, 5, &smb::transform(&[7; 40])),
        ];
        let mut c = Classifier::new(Config {
            flow_slots: 1024,
            ..Default::default()
        });
        let (_, out) = run_all(&mut c, &frames);
        assert_eq!(
            texts(&out),
            [
                r"file share · 140.82.121.4 · \\nas\photos",
                r"file to-us · 140.82.121.4 · \\nas\photos\2026\holiday.jpg",
                r"file from-us · 140.82.121.4 · \\nas\photos\2026\holiday.jpg",
                "file SMB encrypted · 140.82.121.4",
            ]
        );
    }

    #[test]
    fn dns_and_http_strings() {
        let udp = |out: bool, pl: &[u8]| {
            let ip = if out {
                Ip::v4(ME, [192, 168, 1, 1])
            } else {
                Ip::v4([192, 168, 1, 1], ME)
            };
            let (sp, dp) = if out { (40000, 53) } else { (53, 40000) };
            pktgen::frame(
                &Eth::default(),
                ip,
                Proto::Udp {
                    sport: sp,
                    dport: dp,
                },
                pl,
            )
        };
        let frames = vec![
            udp(true, &pktgen::dns_query(5, "intranet.corp.test", 1)),
            udp(false, &pktgen::dns_response(5, "intranet.corp.test", [10, 1, 2, 3])),
            tcp_seq(true, 50002, 80, 1, b"POST /api/upload HTTP/1.1\r\nHost: intranet.corp.test\r\nContent-Type: application/json\r\nContent-Length: 2048\r\n\r\n"),
            tcp_seq(false, 50002, 80, 1, b"HTTP/1.1 201 Created\r\nContent-Type: text/plain\r\nContent-Length: 2\r\n\r\nok"),
        ];
        let mut c = Classifier::new(Config {
            flow_slots: 1024,
            ..Default::default()
        });
        let (_, out) = run_all(&mut c, &frames);
        assert_eq!(
            texts(&out),
            [
                "dns intranet.corp.test A",
                "dns intranet.corp.test › 10.1.2.3",
                "file from-us · 140.82.121.4 · POST http://intranet.corp.test/api/upload",
                "http POST application/json 2048 B",
                "http 201 text/plain 2 B",
            ]
        );
        let dns_rec = out
            .flows
            .iter()
            .find(|r| r.name_kind == NameKind::Dns)
            .unwrap();
        assert_eq!(dns_rec.name(), "intranet.corp.test");
        assert_eq!(dns_rec.l7, l7::DNS);
    }

    #[test]
    fn private_ranges() {
        let v4 = |a: [u8; 4]| {
            let mut x = [0u8; 16];
            x[..4].copy_from_slice(&a);
            x
        };
        assert!(is_private(&v4([10, 1, 2, 3]), false));
        assert!(is_private(&v4([172, 20, 0, 1]), false));
        assert!(!is_private(&v4([172, 32, 0, 1]), false));
        assert!(!is_private(&v4([8, 8, 8, 8]), false));
        let mut fe80 = [0u8; 16];
        fe80[0] = 0xfe;
        fe80[1] = 0x80;
        assert!(is_private(&fe80, true));
    }

    /// RTT through the classifier: on the host (outgoing handshake) and on
    /// a mirror port (neither side is us: both legs are summed).
    #[test]
    fn rtt_on_the_host_and_on_a_mirror_port() {
        let seg = |src: [u8; 4], dst: [u8; 4], sp, dp, flags, seq, ack| {
            pktgen::frame(
                &Eth::default(),
                Ip::v4(src, dst),
                Proto::Tcp {
                    sport: sp,
                    dport: dp,
                    flags,
                    seq,
                    ack,
                },
                b"",
            )
        };
        let feed = |c: &mut Classifier, frames: &[(u64, Vec<u8>)]| {
            let mut out = crate::event::Collect::default();
            for (t, f) in frames {
                c.process_with(
                    &RawPacket {
                        ts_ns: 1_000_000_000 + t,
                        linktype: linktype::ETHERNET,
                        data: f,
                        wire_len: f.len() as u32,
                        dir: LinkDir::Unknown,
                        source_id: 0,
                    },
                    &mut out,
                );
            }
            out.flows
        };
        let a = [10, 0, 0, 5];
        let b = [192, 0, 2, 7];
        let hs = [
            (0, seg(a, b, 40000, 443, tcpflag::SYN, 100, 0)),
            (
                20_000_000,
                seg(b, a, 443, 40000, tcpflag::SYN | tcpflag::ACK, 900, 101),
            ),
            (23_000_000, seg(a, b, 40000, 443, tcpflag::ACK, 101, 901)),
        ];
        // On the host 10.0.0.5: SYN -> SYN-ACK.
        let mut c = Classifier::new(Config {
            flow_slots: 1024,
            ..Default::default()
        });
        c.set_local_addrs(["10.0.0.5".parse().unwrap()]);
        let recs = feed(&mut c, &hs);
        let r = recs.last().unwrap();
        assert_eq!(
            (r.rtt.samples, r.rtt.min_us, r.rtt.mirror),
            (1, 20_000, false)
        );
        // Mirror: we are 10.0.0.99, so both legs (20 ms + 3 ms).
        let mut c = Classifier::new(Config {
            flow_slots: 1024,
            ..Default::default()
        });
        c.set_local_addrs(["10.0.0.99".parse().unwrap()]);
        let recs = feed(&mut c, &hs);
        let r = recs.last().unwrap();
        assert_eq!(
            (r.rtt.samples, r.rtt.min_us, r.rtt.mirror),
            (1, 23_000, true)
        );
    }
}
