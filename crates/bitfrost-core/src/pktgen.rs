//! Synthetic packet builder used for test fixtures, the pcap generator and
//! benchmarks (SPEC 10: no foreign or real captures). Not used in the hot
//! path; allocations are fine here.

use crate::Rng;
use crate::parse::{ethertype, ipproto};

#[derive(Clone, Debug)]
pub struct Eth {
    pub src: [u8; 6],
    pub dst: [u8; 6],
    pub vlan: Vec<u16>,
}

impl Default for Eth {
    fn default() -> Self {
        Eth {
            src: [0x02, 0x42, 0xac, 0x11, 0x00, 0x02],
            dst: [0x02, 0x42, 0xac, 0x11, 0x00, 0x01],
            vlan: Vec::new(),
        }
    }
}

impl Eth {
    pub fn new(src: [u8; 6], dst: [u8; 6]) -> Eth {
        Eth {
            src,
            dst,
            vlan: Vec::new(),
        }
    }

    pub fn reversed(&self) -> Eth {
        Eth {
            src: self.dst,
            dst: self.src,
            vlan: self.vlan.clone(),
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub enum Ip {
    V4 {
        src: [u8; 4],
        dst: [u8; 4],
        ttl: u8,
    },
    V6 {
        src: [u8; 16],
        dst: [u8; 16],
        hop: u8,
    },
}

impl Ip {
    pub fn v4(src: [u8; 4], dst: [u8; 4]) -> Ip {
        Ip::V4 { src, dst, ttl: 64 }
    }

    pub fn v6(src: [u8; 16], dst: [u8; 16]) -> Ip {
        Ip::V6 { src, dst, hop: 64 }
    }

    pub fn reversed(self) -> Ip {
        match self {
            Ip::V4 { src, dst, .. } => Ip::V4 {
                src: dst,
                dst: src,
                ttl: 57,
            },
            Ip::V6 { src, dst, .. } => Ip::V6 {
                src: dst,
                dst: src,
                hop: 57,
            },
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub enum Proto {
    Tcp {
        sport: u16,
        dport: u16,
        flags: u8,
        seq: u32,
        ack: u32,
    },
    Udp {
        sport: u16,
        dport: u16,
    },
    Icmp {
        ty: u8,
        code: u8,
    },
    Icmpv6 {
        ty: u8,
        code: u8,
    },
    Raw(u8),
}

fn checksum(data: &[u8]) -> u16 {
    let mut sum = 0u32;
    for c in data.chunks(2) {
        let w = if c.len() == 2 {
            u16::from_be_bytes([c[0], c[1]])
        } else {
            (c[0] as u16) << 8
        };
        sum += w as u32;
    }
    while sum > 0xffff {
        sum = (sum & 0xffff) + (sum >> 16);
    }
    !(sum as u16)
}

/// L4 header + payload.
pub fn l4(proto: Proto, payload: &[u8]) -> (u8, Vec<u8>) {
    let mut v = Vec::with_capacity(payload.len() + 20);
    let num = match proto {
        Proto::Tcp {
            sport,
            dport,
            flags,
            seq,
            ack,
        } => {
            v.extend_from_slice(&sport.to_be_bytes());
            v.extend_from_slice(&dport.to_be_bytes());
            v.extend_from_slice(&seq.to_be_bytes());
            v.extend_from_slice(&ack.to_be_bytes());
            v.push(5 << 4);
            v.push(flags);
            v.extend_from_slice(&64240u16.to_be_bytes());
            v.extend_from_slice(&[0, 0, 0, 0]);
            ipproto::TCP
        }
        Proto::Udp { sport, dport } => {
            v.extend_from_slice(&sport.to_be_bytes());
            v.extend_from_slice(&dport.to_be_bytes());
            v.extend_from_slice(&((8 + payload.len()) as u16).to_be_bytes());
            v.extend_from_slice(&[0, 0]);
            ipproto::UDP
        }
        Proto::Icmp { ty, code } | Proto::Icmpv6 { ty, code } => {
            v.extend_from_slice(&[ty, code, 0, 0, 0x12, 0x34, 0x00, 0x01]);
            if matches!(proto, Proto::Icmp { .. }) {
                ipproto::ICMP
            } else {
                ipproto::ICMPV6
            }
        }
        Proto::Raw(n) => n,
    };
    v.extend_from_slice(payload);
    (num, v)
}

/// IP packet without link header.
pub fn ip_packet(ip: Ip, proto: Proto, payload: &[u8]) -> Vec<u8> {
    let (num, body) = l4(proto, payload);
    let mut v = Vec::with_capacity(body.len() + 40);
    match ip {
        Ip::V4 { src, dst, ttl } => {
            let total = (20 + body.len()) as u16;
            v.extend_from_slice(&[0x45, 0]);
            v.extend_from_slice(&total.to_be_bytes());
            v.extend_from_slice(&[0x1c, 0x46, 0x40, 0x00, ttl, num, 0, 0]);
            v.extend_from_slice(&src);
            v.extend_from_slice(&dst);
            let c = checksum(&v[..20]);
            v[10..12].copy_from_slice(&c.to_be_bytes());
        }
        Ip::V6 { src, dst, hop } => {
            v.extend_from_slice(&[0x60, 0, 0, 0]);
            v.extend_from_slice(&(body.len() as u16).to_be_bytes());
            v.push(num);
            v.push(hop);
            v.extend_from_slice(&src);
            v.extend_from_slice(&dst);
        }
    }
    v.extend_from_slice(&body);
    v
}

fn eth_header(eth: &Eth, et: u16) -> Vec<u8> {
    let mut v = Vec::with_capacity(22);
    v.extend_from_slice(&eth.dst);
    v.extend_from_slice(&eth.src);
    for (i, &id) in eth.vlan.iter().enumerate() {
        let tpid = if i == 0 && eth.vlan.len() > 1 {
            ethertype::QINQ
        } else {
            ethertype::VLAN
        };
        v.extend_from_slice(&tpid.to_be_bytes());
        v.extend_from_slice(&id.to_be_bytes());
    }
    v.extend_from_slice(&et.to_be_bytes());
    v
}

/// Ethernet frame.
pub fn frame(eth: &Eth, ip: Ip, proto: Proto, payload: &[u8]) -> Vec<u8> {
    let et = match ip {
        Ip::V4 { .. } => ethertype::IPV4,
        Ip::V6 { .. } => ethertype::IPV6,
    };
    let mut v = eth_header(eth, et);
    v.extend_from_slice(&ip_packet(ip, proto, payload));
    v
}

fn arp(op: u16, eth: &Eth, smac: [u8; 6], sip: [u8; 4], tmac: [u8; 6], tip: [u8; 4]) -> Vec<u8> {
    let mut v = eth_header(eth, ethertype::ARP);
    v.extend_from_slice(&[0, 1, 0x08, 0x00, 6, 4]);
    v.extend_from_slice(&op.to_be_bytes());
    v.extend_from_slice(&smac);
    v.extend_from_slice(&sip);
    v.extend_from_slice(&tmac);
    v.extend_from_slice(&tip);
    v.resize(v.len().max(60), 0);
    v
}

pub fn arp_request(mac: [u8; 6], sender_ip: [u8; 4], target_ip: [u8; 4]) -> Vec<u8> {
    arp(
        1,
        &Eth::new(mac, [0xff; 6]),
        mac,
        sender_ip,
        [0; 6],
        target_ip,
    )
}

pub fn arp_reply(mac: [u8; 6], ip: [u8; 4], to_mac: [u8; 6], to_ip: [u8; 4]) -> Vec<u8> {
    arp(2, &Eth::new(mac, to_mac), mac, ip, to_mac, to_ip)
}

/// Linux cooked v1 header + L3 packet.
pub fn sll(pkttype: u8, proto: u16, l3: &[u8]) -> Vec<u8> {
    let mut v = vec![0, pkttype, 0, 1, 0, 6, 2, 0x42, 0xac, 0x11, 0, 2, 0, 0];
    v.extend_from_slice(&proto.to_be_bytes());
    v.extend_from_slice(l3);
    v
}

/// Linux cooked v2 header + L3 packet.
pub fn sll2(pkttype: u8, proto: u16, l3: &[u8]) -> Vec<u8> {
    let mut v = Vec::with_capacity(20 + l3.len());
    v.extend_from_slice(&proto.to_be_bytes());
    v.extend_from_slice(&[0, 0]);
    v.extend_from_slice(&2u32.to_be_bytes()); // ifindex
    v.extend_from_slice(&1u16.to_be_bytes()); // hatype
    v.push(pkttype);
    v.push(6);
    v.extend_from_slice(&[2, 0x42, 0xac, 0x11, 0, 2, 0, 0]);
    v.extend_from_slice(l3);
    v
}

// ---------------------------------------------------------------- payloads

fn dns_name(out: &mut Vec<u8>, name: &str) {
    for label in name.split('.').filter(|l| !l.is_empty()) {
        out.push(label.len().min(63) as u8);
        out.extend_from_slice(&label.as_bytes()[..label.len().min(63)]);
    }
    out.push(0);
}

/// DNS query in wire format.
pub fn dns_query(id: u16, name: &str, qtype: u16) -> Vec<u8> {
    let mut v = Vec::with_capacity(32 + name.len());
    v.extend_from_slice(&id.to_be_bytes());
    v.extend_from_slice(&[0x01, 0x00, 0, 1, 0, 0, 0, 0, 0, 0]);
    dns_name(&mut v, name);
    v.extend_from_slice(&qtype.to_be_bytes());
    v.extend_from_slice(&[0, 1]);
    v
}

fn dns_header(v: &mut Vec<u8>, id: u16, flags: u16, counts: [u16; 4]) {
    v.extend_from_slice(&id.to_be_bytes());
    v.extend_from_slice(&flags.to_be_bytes());
    counts
        .iter()
        .for_each(|c| v.extend_from_slice(&c.to_be_bytes()));
}

fn dns_rr(v: &mut Vec<u8>, name: Option<&str>, ty: u16, class: u16, rdata: &[u8]) {
    match name {
        Some(n) => dns_name(v, n),
        None => v.extend_from_slice(&[0xc0, 0x0c]),
    }
    v.extend_from_slice(&ty.to_be_bytes());
    v.extend_from_slice(&class.to_be_bytes());
    v.extend_from_slice(&120u32.to_be_bytes());
    v.extend_from_slice(&(rdata.len() as u16).to_be_bytes());
    v.extend_from_slice(rdata);
}

fn dns_name_bytes(name: &str) -> Vec<u8> {
    let mut v = Vec::new();
    dns_name(&mut v, name);
    v
}

/// DNS response: CNAME chain to one A record.
pub fn dns_response_cname(id: u16, name: &str, cname: &str, addr: [u8; 4]) -> Vec<u8> {
    let mut v = Vec::new();
    dns_header(&mut v, id, 0x8180, [1, 2, 0, 0]);
    dns_name(&mut v, name);
    v.extend_from_slice(&[0, 1, 0, 1]);
    dns_rr(&mut v, None, 5, 1, &dns_name_bytes(cname));
    dns_rr(&mut v, Some(cname), 1, 1, &addr);
    v
}

/// One answer record for [`dns_answer`] (owner, data, TTL).
#[derive(Clone, Copy, Debug)]
pub enum DnsRr<'a> {
    A(&'a str, [u8; 4], u32),
    Aaaa(&'a str, [u8; 16], u32),
    Cname(&'a str, &'a str, u32),
    Ptr(&'a str, &'a str, u32),
    /// Any other type with its data as is.
    Raw(&'a str, u16, &'a [u8], u32),
}

/// DNS response with any response code and answer records (owner names
/// written out, no compression).
pub fn dns_answer(id: u16, name: &str, qtype: u16, rcode: u8, rrs: &[DnsRr<'_>]) -> Vec<u8> {
    let mut v = Vec::new();
    dns_header(
        &mut v,
        id,
        0x8180 | (rcode as u16 & 0xf),
        [1, rrs.len() as u16, 0, 0],
    );
    dns_name(&mut v, name);
    v.extend_from_slice(&qtype.to_be_bytes());
    v.extend_from_slice(&[0, 1]);
    for rr in rrs {
        let (owner, ty, ttl, data) = match *rr {
            DnsRr::A(o, a, t) => (o, 1u16, t, a.to_vec()),
            DnsRr::Aaaa(o, a, t) => (o, 28, t, a.to_vec()),
            DnsRr::Cname(o, n, t) => (o, 5, t, dns_name_bytes(n)),
            DnsRr::Ptr(o, n, t) => (o, 12, t, dns_name_bytes(n)),
            DnsRr::Raw(o, ty, d, t) => (o, ty, t, d.to_vec()),
        };
        dns_name(&mut v, owner);
        v.extend_from_slice(&ty.to_be_bytes());
        v.extend_from_slice(&[0, 1]);
        v.extend_from_slice(&ttl.to_be_bytes());
        v.extend_from_slice(&(data.len() as u16).to_be_bytes());
        v.extend_from_slice(&data);
    }
    v
}

/// DNS response with rcode NXDOMAIN.
pub fn dns_nxdomain(id: u16, name: &str) -> Vec<u8> {
    let mut v = Vec::new();
    dns_header(&mut v, id, 0x8183, [1, 0, 0, 0]);
    dns_name(&mut v, name);
    v.extend_from_slice(&[0, 1, 0, 1]);
    v
}

/// DNS response with one AAAA record.
pub fn dns_response_v6(id: u16, name: &str, addr: [u8; 16]) -> Vec<u8> {
    let mut v = Vec::new();
    dns_header(&mut v, id, 0x8180, [1, 1, 0, 0]);
    dns_name(&mut v, name);
    v.extend_from_slice(&[0, 28, 0, 1]);
    dns_rr(&mut v, None, 28, 1, &addr);
    v
}

/// mDNS announcement: PTR service -> instance, SRV instance -> host,
/// A host -> address.
pub fn mdns_announce(instance: &str, service: &str, host: &str, addr: [u8; 4]) -> Vec<u8> {
    let mut v = Vec::new();
    dns_header(&mut v, 0, 0x8400, [0, 3, 0, 0]);
    let full = format!("{instance}.{service}");
    let mut full_wire = Vec::new();
    full_wire.push(instance.len() as u8);
    full_wire.extend_from_slice(instance.as_bytes());
    full_wire.extend_from_slice(&dns_name_bytes(service));
    let _ = full;
    dns_rr(&mut v, Some(service), 12, 1, &full_wire);
    let mut srv = vec![0, 0, 0, 0, 0x1f, 0x49];
    srv.extend_from_slice(&dns_name_bytes(host));
    v.extend_from_slice(&full_wire);
    v.extend_from_slice(&33u16.to_be_bytes());
    v.extend_from_slice(&0x8001u16.to_be_bytes());
    v.extend_from_slice(&120u32.to_be_bytes());
    v.extend_from_slice(&(srv.len() as u16).to_be_bytes());
    v.extend_from_slice(&srv);
    dns_rr(&mut v, Some(host), 1, 0x8001, &addr);
    v
}

fn netbios_encode(name: &str, suffix: u8) -> Vec<u8> {
    let mut raw = [b' '; 16];
    for (i, b) in name.bytes().take(15).enumerate() {
        raw[i] = b.to_ascii_uppercase();
    }
    raw[15] = suffix;
    let mut v = vec![32u8];
    for b in raw {
        v.push(b'A' + (b >> 4));
        v.push(b'A' + (b & 0xf));
    }
    v.push(0);
    v
}

/// NetBIOS name query (broadcast).
pub fn nbns_query(name: &str, suffix: u8) -> Vec<u8> {
    let mut v = Vec::new();
    dns_header(&mut v, 0x1234, 0x0110, [1, 0, 0, 0]);
    v.extend_from_slice(&netbios_encode(name, suffix));
    v.extend_from_slice(&[0, 0x20, 0, 1]);
    v
}

/// NetBIOS name registration (broadcast).
pub fn nbns_register(name: &str, suffix: u8, addr: [u8; 4]) -> Vec<u8> {
    let mut v = Vec::new();
    dns_header(&mut v, 0x2345, 0x2910, [1, 0, 0, 1]);
    v.extend_from_slice(&netbios_encode(name, suffix));
    v.extend_from_slice(&[0, 0x20, 0, 1]);
    let mut rd = vec![0, 0];
    rd.extend_from_slice(&addr);
    dns_rr(&mut v, None, 0x20, 1, &rd);
    v
}

/// LLMNR query (same wire format as DNS).
pub fn llmnr_query(id: u16, name: &str) -> Vec<u8> {
    let mut v = Vec::new();
    dns_header(&mut v, id, 0x0000, [1, 0, 0, 0]);
    dns_name(&mut v, name);
    v.extend_from_slice(&[0, 1, 0, 1]);
    v
}

/// DHCPv4 message (client messages use op 1, server messages op 2).
pub fn dhcp_v4(
    msg_type: u8,
    mac: [u8; 6],
    hostname: Option<&str>,
    vendor: Option<&str>,
    yiaddr: [u8; 4],
) -> Vec<u8> {
    let op = if matches!(msg_type, 2 | 5 | 6) { 2 } else { 1 };
    let mut v = vec![0u8; 236];
    v[0] = op;
    v[1] = 1;
    v[2] = 6;
    v[4..8].copy_from_slice(&0x3903_f326u32.to_be_bytes());
    v[16..20].copy_from_slice(&yiaddr);
    v[28..34].copy_from_slice(&mac);
    v.extend_from_slice(&[0x63, 0x82, 0x53, 0x63, 53, 1, msg_type]);
    if let Some(h) = hostname {
        v.push(12);
        v.push(h.len() as u8);
        v.extend_from_slice(h.as_bytes());
    }
    if let Some(vc) = vendor {
        v.push(60);
        v.push(vc.len() as u8);
        v.extend_from_slice(vc.as_bytes());
    }
    v.push(255);
    v.resize(v.len().max(300), 0);
    v
}

/// DHCPv4 server message (OFFER 2, ACK 5) with server identifier (54),
/// router (3), DNS server (6) and lease time (51) options.
pub fn dhcp_v4_server(
    msg_type: u8,
    mac: [u8; 6],
    yiaddr: [u8; 4],
    server: [u8; 4],
    router: [u8; 4],
    dns: [u8; 4],
) -> Vec<u8> {
    let mut v = dhcp_v4(msg_type, mac, None, None, yiaddr);
    // Replace the end option and the padding with the server's options.
    v.truncate(243);
    v[20..24].copy_from_slice(&server);
    for (t, val) in [(54u8, server), (3, router), (6, dns)] {
        v.push(t);
        v.push(4);
        v.extend_from_slice(&val);
    }
    v.extend_from_slice(&[51, 4, 0, 0, 0x0e, 0x10, 1, 4, 255, 255, 255, 0]);
    v.push(255);
    v.resize(v.len().max(300), 0);
    v
}

/// NetBIOS name query response (positive, one NB record).
pub fn nbns_response(id: u16, name: &str, suffix: u8, addr: [u8; 4]) -> Vec<u8> {
    let mut v = Vec::new();
    dns_header(&mut v, id, 0x8500, [0, 1, 0, 0]);
    v.extend_from_slice(&netbios_encode(name, suffix));
    v.extend_from_slice(&[0, 0x20, 0, 1]);
    v.extend_from_slice(&300_000u32.to_be_bytes());
    v.extend_from_slice(&6u16.to_be_bytes());
    v.extend_from_slice(&[0, 0]);
    v.extend_from_slice(&addr);
    v
}

/// LLMNR answer: one A record for the question (same wire format as DNS,
/// flags QR only).
pub fn llmnr_response(id: u16, name: &str, addr: [u8; 4]) -> Vec<u8> {
    let mut v = dns_response(id, name, addr);
    v[2] = 0x80;
    v[3] = 0x00;
    v
}

/// IPv6 Router Advertisement (ICMPv6 134) as a whole Ethernet frame from
/// `mac` / link-local `src` to all nodes, with the source link-layer
/// address and optional prefix information (/64) and RDNSS options.
pub fn router_adv(
    mac: [u8; 6],
    src: [u8; 16],
    lifetime: u16,
    prefix: Option<[u8; 16]>,
    rdnss: Option<[u8; 16]>,
) -> Vec<u8> {
    // Hop limit 64, no flags, lifetime; reachable time and retrans timer 0.
    let mut body = vec![64, 0];
    body.extend_from_slice(&lifetime.to_be_bytes());
    body.extend_from_slice(&[0; 8]);
    body.extend_from_slice(&[1, 1]);
    body.extend_from_slice(&mac);
    if let Some(pf) = prefix {
        body.extend_from_slice(&[3, 4, 64, 0xc0]);
        body.extend_from_slice(&86_400u32.to_be_bytes());
        body.extend_from_slice(&14_400u32.to_be_bytes());
        body.extend_from_slice(&[0; 4]);
        body.extend_from_slice(&pf);
    }
    if let Some(d) = rdnss {
        body.extend_from_slice(&[25, 3, 0, 0]);
        body.extend_from_slice(&1_800u32.to_be_bytes());
        body.extend_from_slice(&d);
    }
    let mut all_nodes = [0u8; 16];
    all_nodes[0] = 0xff;
    all_nodes[1] = 0x02;
    all_nodes[15] = 1;
    // The generator writes the ICMPv6 type, code and four "rest" bytes
    // (here: hop limit, flags, lifetime); the remainder is the payload.
    // Checksums are left zero, as everywhere in this generator.
    let mut f = frame(
        &Eth::new(mac, [0x33, 0x33, 0, 0, 0, 1]),
        Ip::v6(src, all_nodes),
        Proto::Icmpv6 { ty: 134, code: 0 },
        &body[4..],
    );
    let l4 = 14 + 40;
    f[l4 + 4..l4 + 8].copy_from_slice(&body[..4]);
    f
}

/// IKEv2 header with an empty body.
pub fn ike_v2(exchange: u8, initiator: bool) -> Vec<u8> {
    let mut v = vec![0u8; 28];
    v[..8].copy_from_slice(&[0x11, 0x22, 0x33, 0x44, 0x55, 0x66, 0x77, 0x88]);
    if exchange != 34 {
        v[8..16].copy_from_slice(&[0x99, 0xaa, 0xbb, 0xcc, 0xdd, 0xee, 0xff, 0x01]);
    }
    v[16] = 33; // SA payload next
    v[17] = 0x20;
    v[18] = exchange;
    v[19] = if initiator { 0x08 } else { 0x20 };
    v[24..28].copy_from_slice(&28u32.to_be_bytes());
    v
}

/// OpenVPN hard reset (client: P_CONTROL_HARD_RESET_CLIENT_V2).
pub fn openvpn_reset(client: bool) -> Vec<u8> {
    let op: u8 = if client { 7 } else { 8 };
    let mut v = vec![op << 3];
    v.extend_from_slice(&[0x5e, 0x11, 0xa0, 0x02, 0x9c, 0x4b, 0x7d, 0x33]);
    v.push(0);
    v.extend_from_slice(&[0, 0, 0, 0]);
    v
}

/// SMB2 message builders (MS-SMB2). Every function returns one TCP
/// payload: NetBIOS session header + SMB2 message(s).
pub mod smb {
    fn utf16(s: &str) -> Vec<u8> {
        s.encode_utf16().flat_map(|u| u.to_le_bytes()).collect()
    }

    fn header(cmd: u16, msgid: u64, tid: u32, response: bool, next: u32, related: bool) -> Vec<u8> {
        let mut h = vec![0xfe, b'S', b'M', b'B'];
        h.extend_from_slice(&64u16.to_le_bytes());
        h.extend_from_slice(&1u16.to_le_bytes());
        h.extend_from_slice(&0u32.to_le_bytes());
        h.extend_from_slice(&cmd.to_le_bytes());
        h.extend_from_slice(&1u16.to_le_bytes());
        let flags = (response as u32) | if related { 4 } else { 0 };
        h.extend_from_slice(&flags.to_le_bytes());
        h.extend_from_slice(&next.to_le_bytes());
        h.extend_from_slice(&msgid.to_le_bytes());
        h.extend_from_slice(&0xfeffu32.to_le_bytes());
        h.extend_from_slice(&tid.to_le_bytes());
        h.extend_from_slice(&0x0000_4000_0000_0011u64.to_le_bytes());
        h.extend_from_slice(&[0; 16]);
        h
    }

    /// NetBIOS session message around `m`.
    pub fn frame(m: &[u8]) -> Vec<u8> {
        let mut v = vec![0];
        v.extend_from_slice(&(m.len() as u32).to_be_bytes()[1..]);
        v.extend_from_slice(m);
        v
    }

    pub fn tree_connect_req(msgid: u64, path: &str) -> Vec<u8> {
        let p = utf16(path);
        let mut m = header(3, msgid, 0, false, 0, false);
        m.extend_from_slice(&9u16.to_le_bytes());
        m.extend_from_slice(&0u16.to_le_bytes());
        m.extend_from_slice(&72u16.to_le_bytes());
        m.extend_from_slice(&(p.len() as u16).to_le_bytes());
        m.extend_from_slice(&p);
        frame(&m)
    }

    pub fn tree_connect_resp(msgid: u64, tid: u32) -> Vec<u8> {
        let mut m = header(3, msgid, tid, true, 0, false);
        m.extend_from_slice(&16u16.to_le_bytes());
        m.extend_from_slice(&[1, 0]);
        m.extend_from_slice(&0u32.to_le_bytes());
        m.extend_from_slice(&0x001f_01ffu32.to_le_bytes());
        m.extend_from_slice(&0u32.to_le_bytes());
        frame(&m)
    }

    fn create_msg(msgid: u64, tid: u32, name: &str, next: u32) -> Vec<u8> {
        let n = utf16(name);
        let mut m = header(5, msgid, tid, false, next, false);
        m.extend_from_slice(&57u16.to_le_bytes());
        m.extend_from_slice(&[0, 0]);
        m.extend_from_slice(&2u32.to_le_bytes());
        m.extend_from_slice(&[0; 16]);
        m.extend_from_slice(&0x0012_0089u32.to_le_bytes());
        m.extend_from_slice(&0x80u32.to_le_bytes());
        m.extend_from_slice(&7u32.to_le_bytes());
        m.extend_from_slice(&1u32.to_le_bytes());
        m.extend_from_slice(&0x40u32.to_le_bytes());
        m.extend_from_slice(&120u16.to_le_bytes());
        m.extend_from_slice(&(n.len() as u16).to_le_bytes());
        m.extend_from_slice(&0u32.to_le_bytes());
        m.extend_from_slice(&0u32.to_le_bytes());
        m.extend_from_slice(&n);
        if n.is_empty() {
            m.push(0);
        }
        m
    }

    pub fn create_req(msgid: u64, tid: u32, name: &str) -> Vec<u8> {
        frame(&create_msg(msgid, tid, name, 0))
    }

    pub fn create_resp(msgid: u64, tid: u32, fid: u128) -> Vec<u8> {
        let mut m = header(5, msgid, tid, true, 0, false);
        m.extend_from_slice(&89u16.to_le_bytes());
        m.extend_from_slice(&[0, 0]);
        m.extend_from_slice(&1u32.to_le_bytes());
        m.extend_from_slice(&[0; 48]);
        m.extend_from_slice(&0x80u32.to_le_bytes());
        m.extend_from_slice(&0u32.to_le_bytes());
        m.extend_from_slice(&fid.to_le_bytes());
        m.extend_from_slice(&[0; 8]);
        frame(&m)
    }

    fn read_msg(msgid: u64, tid: u32, fid: u128, related: bool) -> Vec<u8> {
        let mut m = header(8, msgid, tid, false, 0, related);
        m.extend_from_slice(&49u16.to_le_bytes());
        m.extend_from_slice(&[0x50, 0]);
        m.extend_from_slice(&65536u32.to_le_bytes());
        m.extend_from_slice(&0u64.to_le_bytes());
        m.extend_from_slice(&fid.to_le_bytes());
        m.extend_from_slice(&[0; 17]);
        m
    }

    pub fn read_req(msgid: u64, tid: u32, fid: u128) -> Vec<u8> {
        frame(&read_msg(msgid, tid, fid, false))
    }

    pub fn write_req(msgid: u64, tid: u32, fid: u128, data: &[u8]) -> Vec<u8> {
        let mut m = header(9, msgid, tid, false, 0, false);
        m.extend_from_slice(&49u16.to_le_bytes());
        m.extend_from_slice(&112u16.to_le_bytes());
        m.extend_from_slice(&(data.len() as u32).to_le_bytes());
        m.extend_from_slice(&0u64.to_le_bytes());
        m.extend_from_slice(&fid.to_le_bytes());
        m.extend_from_slice(&[0; 16]);
        m.extend_from_slice(data);
        frame(&m)
    }

    /// CREATE + related READ in one compound request.
    pub fn compound_create_read(msgid: u64, tid: u32, name: &str) -> Vec<u8> {
        let mut c = create_msg(msgid, tid, name, 0);
        let padded = c.len().div_ceil(8) * 8;
        c.resize(padded, 0);
        c[20..24].copy_from_slice(&(padded as u32).to_le_bytes());
        c.extend_from_slice(&read_msg(msgid + 1, tid, u128::MAX, true));
        frame(&c)
    }

    /// SMB3 transform header (encrypted message).
    pub fn transform(ciphertext: &[u8]) -> Vec<u8> {
        let mut m = vec![0xfd, b'S', b'M', b'B'];
        m.extend_from_slice(&[0x5a; 16]);
        m.extend_from_slice(&[0x11; 16]);
        m.extend_from_slice(&(ciphertext.len() as u32).to_le_bytes());
        m.extend_from_slice(&[0, 0, 1, 0]);
        m.extend_from_slice(&0x0000_4000_0000_0011u64.to_le_bytes());
        m.extend_from_slice(ciphertext);
        frame(&m)
    }
}

/// ONC RPC / NFS message builders. v3 helpers return record-marked TCP
/// payloads, `v4_open_call` a bare RPC message.
pub mod nfs {
    fn opaque(v: &mut Vec<u8>, b: &[u8]) {
        v.extend_from_slice(&(b.len() as u32).to_be_bytes());
        v.extend_from_slice(b);
        v.resize(v.len() + (4 - b.len() % 4) % 4, 0);
    }

    fn u32_(v: &mut Vec<u8>, x: u32) {
        v.extend_from_slice(&x.to_be_bytes());
    }

    fn call(xid: u32, vers: u32, proc_: u32) -> Vec<u8> {
        let mut v = Vec::new();
        for x in [xid, 0, 2, 100_003, vers, proc_, 1] {
            u32_(&mut v, x);
        }
        let mut cred = Vec::new();
        u32_(&mut cred, 0x6750_0000);
        opaque(&mut cred, b"client");
        for x in [1000, 1000, 0] {
            u32_(&mut cred, x);
        }
        opaque(&mut v, &cred);
        u32_(&mut v, 0);
        u32_(&mut v, 0);
        v
    }

    /// TCP record marking (last fragment).
    pub fn record(m: &[u8]) -> Vec<u8> {
        let mut v = (0x8000_0000u32 | m.len() as u32).to_be_bytes().to_vec();
        v.extend_from_slice(m);
        v
    }

    pub fn v3_lookup_call(xid: u32, dir: &[u8], name: &str) -> Vec<u8> {
        let mut v = call(xid, 3, 3);
        opaque(&mut v, dir);
        opaque(&mut v, name.as_bytes());
        record(&v)
    }

    pub fn v3_create_call(xid: u32, dir: &[u8], name: &str) -> Vec<u8> {
        let mut v = call(xid, 3, 8);
        opaque(&mut v, dir);
        opaque(&mut v, name.as_bytes());
        for _ in 0..7 {
            u32_(&mut v, 0);
        }
        record(&v)
    }

    pub fn v3_lookup_reply(xid: u32, fh: &[u8]) -> Vec<u8> {
        let mut v = Vec::new();
        for x in [xid, 1, 0, 0, 0, 0, 0] {
            u32_(&mut v, x);
        }
        opaque(&mut v, fh);
        u32_(&mut v, 0);
        u32_(&mut v, 0);
        record(&v)
    }

    pub fn v3_read_call(xid: u32, fh: &[u8]) -> Vec<u8> {
        let mut v = call(xid, 3, 6);
        opaque(&mut v, fh);
        v.extend_from_slice(&0u64.to_be_bytes());
        u32_(&mut v, 131_072);
        record(&v)
    }

    pub fn v3_write_call(xid: u32, fh: &[u8], data: &[u8]) -> Vec<u8> {
        let mut v = call(xid, 3, 7);
        opaque(&mut v, fh);
        v.extend_from_slice(&0u64.to_be_bytes());
        u32_(&mut v, data.len() as u32);
        u32_(&mut v, 2);
        opaque(&mut v, data);
        record(&v)
    }

    /// COMPOUND { PUTROOTFH, LOOKUP dirs..., OPEN name, GETFH }.
    pub fn v4_open_call(xid: u32, dirs: &[&str], name: &str, share_access: u32) -> Vec<u8> {
        let mut v = call(xid, 4, 1);
        opaque(&mut v, b"");
        u32_(&mut v, 0);
        u32_(&mut v, dirs.len() as u32 + 3);
        u32_(&mut v, 24);
        for d in dirs {
            u32_(&mut v, 15);
            opaque(&mut v, d.as_bytes());
        }
        u32_(&mut v, 18);
        u32_(&mut v, 0);
        u32_(&mut v, share_access);
        u32_(&mut v, 0);
        v.extend_from_slice(&0x5f00_0000_0000_0001u64.to_be_bytes());
        opaque(&mut v, b"open id:client");
        u32_(&mut v, 0);
        u32_(&mut v, 0);
        opaque(&mut v, name.as_bytes());
        u32_(&mut v, 10);
        v
    }
}

/// DNS response with one A record.
pub fn dns_response(id: u16, name: &str, addr: [u8; 4]) -> Vec<u8> {
    let mut v = Vec::with_capacity(48 + name.len());
    v.extend_from_slice(&id.to_be_bytes());
    v.extend_from_slice(&[0x81, 0x80, 0, 1, 0, 1, 0, 0, 0, 0]);
    dns_name(&mut v, name);
    v.extend_from_slice(&[0, 1, 0, 1]);
    v.extend_from_slice(&[0xc0, 0x0c, 0, 1, 0, 1, 0, 0, 0x0e, 0x10, 0, 4]);
    v.extend_from_slice(&addr);
    v
}

/// Contents of a generated ClientHello. Extension bodies are derived from
/// the fields; extension types not listed below get an empty body.
#[derive(Clone, Debug, Default)]
pub struct HelloSpec {
    pub sni: Option<String>,
    pub alpn: Vec<String>,
    pub ciphers: Vec<u16>,
    /// Extension types in wire order.
    pub extensions: Vec<u16>,
    pub sig_algs: Vec<u16>,
    pub versions: Vec<u16>,
    /// (group, key length) entries of the key_share extension.
    pub key_share: Vec<(u16, usize)>,
    /// Length of the ECH extension body.
    pub ech_len: usize,
}

impl HelloSpec {
    /// Roughly what a current Chromium sends: GREASE, X25519MLKEM768 key
    /// share (1216 B) placed before the SNI, ECH (GREASE) at the end.
    pub fn chrome_like(sni: &str, pq: bool) -> HelloSpec {
        let mut key_share = vec![(0x6a6a, 1)];
        if pq {
            key_share.push((0x11ec, 1216));
        }
        key_share.push((0x001d, 32));
        HelloSpec {
            sni: Some(sni.to_string()),
            alpn: vec!["h2".into(), "http/1.1".into()],
            ciphers: vec![
                0x8a8a, 0x1301, 0x1302, 0x1303, 0xc02b, 0xc02f, 0xc02c, 0xc030, 0xcca9, 0xcca8,
                0xc013, 0xc014, 0x009c, 0x009d, 0x002f, 0x0035,
            ],
            extensions: vec![
                0x5a5a, 0x0033, 0x002b, 0x000d, 0x0010, 0x0017, 0xff01, 0x000a, 0x000b, 0x0023,
                0x0005, 0x0012, 0x002d, 0x001b, 0x44cd, 0x0000, 0xfe0d, 0x1a1a,
            ],
            sig_algs: vec![
                0x0403, 0x0804, 0x0401, 0x0503, 0x0805, 0x0501, 0x0806, 0x0601,
            ],
            versions: vec![0x7a7a, 0x0304, 0x0303],
            key_share,
            ech_len: 218,
        }
    }

    /// The same for QUIC (ALPN h3, transport parameters, TLS 1.3 only).
    pub fn chrome_quic(sni: &str) -> HelloSpec {
        let mut h = HelloSpec::chrome_like(sni, true);
        h.alpn = vec!["h3".into()];
        h.ciphers = vec![0x1301, 0x1302, 0x1303];
        h.versions = vec![0x0304];
        h.extensions
            .retain(|e| ![0xff01, 0x0023, 0x0017, 0x000b].contains(e));
        h.extensions.push(0x0039);
        h
    }
}

fn ext_body(spec: &HelloSpec, ty: u16, rng: &mut Rng) -> Vec<u8> {
    let mut b = Vec::new();
    match ty {
        0x0000 => {
            if let Some(name) = &spec.sni {
                let n = name.as_bytes();
                b.extend_from_slice(&((n.len() + 3) as u16).to_be_bytes());
                b.push(0);
                b.extend_from_slice(&(n.len() as u16).to_be_bytes());
                b.extend_from_slice(n);
            }
        }
        0x0010 => {
            let mut list = Vec::new();
            for a in &spec.alpn {
                list.push(a.len() as u8);
                list.extend_from_slice(a.as_bytes());
            }
            b.extend_from_slice(&(list.len() as u16).to_be_bytes());
            b.extend_from_slice(&list);
        }
        0x002b => {
            b.push((spec.versions.len() * 2) as u8);
            spec.versions
                .iter()
                .for_each(|v| b.extend_from_slice(&v.to_be_bytes()));
        }
        0x000d => {
            b.extend_from_slice(&((spec.sig_algs.len() * 2) as u16).to_be_bytes());
            spec.sig_algs
                .iter()
                .for_each(|v| b.extend_from_slice(&v.to_be_bytes()));
        }
        0x000a => {
            let groups: Vec<u16> = spec
                .key_share
                .iter()
                .map(|k| k.0)
                .chain([0x0017, 0x0018])
                .collect();
            b.extend_from_slice(&((groups.len() * 2) as u16).to_be_bytes());
            groups
                .iter()
                .for_each(|v| b.extend_from_slice(&v.to_be_bytes()));
        }
        0x0033 => {
            let mut list = Vec::new();
            let shares = if spec.key_share.is_empty() {
                vec![(0x001d, 32)]
            } else {
                spec.key_share.clone()
            };
            for (g, len) in shares {
                list.extend_from_slice(&g.to_be_bytes());
                list.extend_from_slice(&(len as u16).to_be_bytes());
                let start = list.len();
                list.resize(start + len, 0);
                rng.fill(&mut list[start..]);
            }
            b.extend_from_slice(&(list.len() as u16).to_be_bytes());
            b.extend_from_slice(&list);
        }
        0xfe0d => {
            // Outer ECH: type, cipher suite, config id, enc, payload.
            b.extend_from_slice(&[0, 0, 1, 0, 1, rng.below(256) as u8, 0, 32]);
            let start = b.len();
            b.resize(start + 32, 0);
            rng.fill(&mut b[start..]);
            let plen = spec.ech_len.saturating_sub(42);
            b.extend_from_slice(&(plen as u16).to_be_bytes());
            let start = b.len();
            b.resize(start + plen, 0);
            rng.fill(&mut b[start..]);
        }
        0x0039 => b.extend_from_slice(&[
            0x01, 0x04, 0x80, 0x00, 0x75, 0x30, 0x04, 0x04, 0x80, 0xf0, 0x00, 0x00,
        ]),
        0x002d => b.extend_from_slice(&[1, 1]),
        0x000b => b.extend_from_slice(&[1, 0]),
        0x0005 => b.extend_from_slice(&[1, 0, 0, 0, 0]),
        0x001b => b.extend_from_slice(&[2, 0, 2]),
        0xff01 => b.push(0),
        _ => {}
    }
    b
}

/// ClientHello handshake message (type 1) built from `spec`.
pub fn client_hello_msg(spec: &HelloSpec, rng: &mut Rng) -> Vec<u8> {
    let mut hs = Vec::with_capacity(2048);
    hs.extend_from_slice(&[0x03, 0x03]);
    let mut random = [0u8; 32];
    rng.fill(&mut random);
    hs.extend_from_slice(&random);
    hs.push(32);
    let mut sid = [0u8; 32];
    rng.fill(&mut sid);
    hs.extend_from_slice(&sid);
    hs.extend_from_slice(&((spec.ciphers.len() * 2) as u16).to_be_bytes());
    spec.ciphers
        .iter()
        .for_each(|c| hs.extend_from_slice(&c.to_be_bytes()));
    hs.extend_from_slice(&[1, 0]);
    let mut ext = Vec::new();
    for &ty in &spec.extensions {
        if ty == 0 && spec.sni.is_none() {
            continue;
        }
        let body = ext_body(spec, ty, rng);
        ext.extend_from_slice(&ty.to_be_bytes());
        ext.extend_from_slice(&(body.len() as u16).to_be_bytes());
        ext.extend_from_slice(&body);
    }
    hs.extend_from_slice(&(ext.len() as u16).to_be_bytes());
    hs.extend_from_slice(&ext);
    let mut msg = vec![0x01];
    msg.extend_from_slice(&(hs.len() as u32).to_be_bytes()[1..]);
    msg.extend_from_slice(&hs);
    msg
}

/// Wrap handshake bytes in TLS records (16 KiB each).
pub fn tls_record(msg: &[u8]) -> Vec<u8> {
    let mut rec = Vec::with_capacity(msg.len() + 10);
    for chunk in msg.chunks(16384) {
        rec.extend_from_slice(&[0x16, 0x03, 0x01]);
        rec.extend_from_slice(&(chunk.len() as u16).to_be_bytes());
        rec.extend_from_slice(chunk);
    }
    rec
}

/// ServerHello handshake message selecting `version`.
pub fn server_hello_msg(version: u16, rng: &mut Rng) -> Vec<u8> {
    let mut hs = vec![0x03, 0x03];
    let mut random = [0u8; 32];
    rng.fill(&mut random);
    hs.extend_from_slice(&random);
    hs.push(0);
    hs.extend_from_slice(&[0x13, 0x01, 0]);
    let mut ext = Vec::new();
    if version == 0x0304 {
        ext.extend_from_slice(&[0, 0x2b, 0, 2, 0x03, 0x04]);
        ext.extend_from_slice(&[0, 0x33, 0, 36, 0, 0x1d, 0, 32]);
        let start = ext.len();
        ext.resize(start + 32, 0);
        rng.fill(&mut ext[start..]);
    } else {
        hs[0..2].copy_from_slice(&version.to_be_bytes());
    }
    hs.extend_from_slice(&(ext.len() as u16).to_be_bytes());
    hs.extend_from_slice(&ext);
    let mut msg = vec![0x02];
    msg.extend_from_slice(&(hs.len() as u32).to_be_bytes()[1..]);
    msg.extend_from_slice(&hs);
    msg
}

/// TLS 1.3 ClientHello record (classic key share, fits one segment).
pub fn tls_client_hello(sni: &str, rng: &mut Rng) -> Vec<u8> {
    let mut spec = HelloSpec::chrome_like(sni, false);
    spec.extensions.retain(|e| *e != 0xfe0d);
    tls_record(&client_hello_msg(&spec, rng))
}

/// TLS application data record with random (encrypted-looking) body.
pub fn tls_app_data(len: usize, rng: &mut Rng) -> Vec<u8> {
    let body = len.saturating_sub(5).max(1);
    let mut v = vec![0x17, 0x03, 0x03];
    v.extend_from_slice(&(body as u16).to_be_bytes());
    let start = v.len();
    v.resize(start + body, 0);
    rng.fill(&mut v[start..]);
    v
}

/// QUIC v1 long-header Initial packet (header + random protected payload).
pub fn quic_initial(len: usize, rng: &mut Rng) -> Vec<u8> {
    let mut v = vec![0xc3, 0x00, 0x00, 0x00, 0x01, 8];
    let mut dcid = [0u8; 8];
    rng.fill(&mut dcid);
    v.extend_from_slice(&dcid);
    v.push(0);
    v.push(0);
    let start = v.len();
    v.resize(len.max(start + 20), 0);
    rng.fill(&mut v[start..]);
    v
}

/// QUIC short-header (1-RTT) packet.
pub fn quic_short(len: usize, rng: &mut Rng) -> Vec<u8> {
    let mut v = vec![0u8; len.max(24)];
    rng.fill(&mut v);
    v[0] = 0x40 | (v[0] & 0x3f);
    v
}

/// WireGuard message of the given type (1 init, 2 response, 3 cookie, 4 data).
pub fn wireguard(ty: u8, data_len: usize, rng: &mut Rng) -> Vec<u8> {
    let len = match ty {
        1 => 148,
        2 => 92,
        3 => 64,
        _ => 32 + data_len.div_ceil(16) * 16,
    };
    let mut v = vec![0u8; len];
    rng.fill(&mut v[4..]);
    v[0] = ty;
    v
}

/// Random bytes (encrypted / unknown high entropy payload).
pub fn random(len: usize, rng: &mut Rng) -> Vec<u8> {
    let mut v = vec![0u8; len];
    rng.fill(&mut v);
    v
}

/// Start of a JPEG file followed by entropy-coded-looking data.
pub fn jpeg_chunk(len: usize, rng: &mut Rng) -> Vec<u8> {
    let mut v = vec![
        0xff, 0xd8, 0xff, 0xe0, 0x00, 0x10, b'J', b'F', b'I', b'F', 0, 1, 1, 0, 0, 1, 0, 1, 0, 0,
    ];
    let start = v.len();
    v.resize(len.max(start), 0);
    rng.fill(&mut v[start..]);
    v
}

/// Client Initial datagrams of a QUIC connection whose ClientHello (built
/// from `spec`) is split over `packets` Initials. CRYPTO frames are cut
/// into pieces and shuffled across and within the packets, with PING and
/// PADDING in between, like Chromium's "chaos protection".
pub fn quic_client_initials(
    version: u32,
    dcid: &[u8],
    spec: &HelloSpec,
    packets: usize,
    rng: &mut Rng,
) -> Vec<Vec<u8>> {
    use crate::app::quic;
    let ch = client_hello_msg(spec, rng);
    let pieces = (packets * 3).max(2);
    let step = ch.len().div_ceil(pieces);
    let mut chunks: Vec<(usize, &[u8])> = ch
        .chunks(step)
        .enumerate()
        .map(|(i, c)| (i * step, c))
        .collect();
    // Deterministic shuffle.
    for i in (1..chunks.len()).rev() {
        let j = rng.below(i as u32 + 1) as usize;
        chunks.swap(i, j);
    }
    let per = chunks.len().div_ceil(packets.max(1));
    let scid: Vec<u8> = (0..8).map(|_| rng.below(256) as u8).collect();
    chunks
        .chunks(per)
        .enumerate()
        .map(|(pn, group)| {
            let mut frames = Vec::new();
            for (off, data) in group {
                frames.extend_from_slice(&quic::crypto_frame(*off as u64, data));
                if rng.chance(0.5) {
                    frames.push(0x01); // PING
                }
                if rng.chance(0.3) {
                    frames.extend_from_slice(&[0, 0, 0]); // PADDING
                }
            }
            quic::seal_initial(version, dcid, &scid, true, pn as u32, &frames, 1200)
        })
        .collect()
}
