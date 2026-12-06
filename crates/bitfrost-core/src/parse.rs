//! Zero-copy L2-L4 parser (SPEC 2.1, 5.4 step 1). No allocations, never
//! panics: every read is bounds-checked and a truncated packet yields as much
//! as could be decoded (`truncated = true`).
//!
//! Supported link types: Ethernet (with up to two VLAN / QinQ tags), raw IP,
//! Linux cooked v1/v2 (SLL, SLL2), BSD null/loopback. L3: ARP, IPv4, IPv6
//! (extension headers walked). L4: TCP, UDP, ICMP, ICMPv6, other protocols
//! are reported by number.

/// pcap LINKTYPE_* values used throughout the probe.
pub mod linktype {
    pub const NULL: u32 = 0;
    pub const ETHERNET: u32 = 1;
    pub const RAW: u32 = 101;
    pub const LOOP: u32 = 108;
    pub const LINUX_SLL: u32 = 113;
    pub const IPV4: u32 = 228;
    pub const IPV6: u32 = 229;
    pub const LINUX_SLL2: u32 = 276;

    pub fn is_supported(lt: u32) -> bool {
        matches!(
            lt,
            NULL | ETHERNET | RAW | LOOP | LINUX_SLL | IPV4 | IPV6 | LINUX_SLL2
        )
    }
}

pub mod ethertype {
    pub const IPV4: u16 = 0x0800;
    pub const ARP: u16 = 0x0806;
    pub const VLAN: u16 = 0x8100;
    pub const QINQ: u16 = 0x88a8;
    pub const IPV6: u16 = 0x86dd;
    pub const LLDP: u16 = 0x88cc;
}

pub mod ipproto {
    pub const ICMP: u8 = 1;
    pub const TCP: u8 = 6;
    pub const UDP: u8 = 17;
    pub const GRE: u8 = 47;
    pub const ESP: u8 = 50;
    pub const AH: u8 = 51;
    pub const ICMPV6: u8 = 58;
    pub const SCTP: u8 = 132;
}

pub mod tcpflag {
    pub const FIN: u8 = 0x01;
    pub const SYN: u8 = 0x02;
    pub const RST: u8 = 0x04;
    pub const PSH: u8 = 0x08;
    pub const ACK: u8 = 0x10;
}

/// Direction hint from the link layer (Linux packet type), if known.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum LinkDir {
    #[default]
    Unknown,
    /// Addressed to this host (PACKET_HOST) or broadcast/multicast received.
    In,
    /// Sent by this host (PACKET_OUTGOING).
    Out,
}

impl LinkDir {
    /// From Linux `sll_pkttype`.
    pub fn from_pkttype(t: u8) -> LinkDir {
        match t {
            0..=2 => LinkDir::In,
            4 => LinkDir::Out,
            _ => LinkDir::Unknown,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum L3 {
    #[default]
    None,
    Arp,
    Ipv4,
    Ipv6,
    /// Some other ethertype (LLDP, STP via 802.3 length, ...).
    Other,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum L4 {
    #[default]
    None,
    Tcp,
    Udp,
    Icmp,
    Icmpv6,
    Other,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Arp {
    pub op: u16,
    pub sender_mac: [u8; 6],
    pub sender_ip: [u8; 4],
    pub target_mac: [u8; 6],
    pub target_ip: [u8; 4],
}

/// Decoded headers; borrows the payload from the input buffer.
#[derive(Clone, Copy, Debug, Default)]
pub struct Packet<'a> {
    // L2
    pub has_eth: bool,
    pub src_mac: [u8; 6],
    pub dst_mac: [u8; 6],
    pub ethertype: u16,
    /// Outer VLAN id (0 = untagged).
    pub vlan: u16,
    pub vlan_tags: u8,
    pub l2_bcast: bool,
    pub l2_mcast: bool,
    pub link_dir: LinkDir,
    // L3
    pub l3: L3,
    pub arp: Arp,
    /// IPv4 addresses are stored in the first 4 bytes.
    pub src_ip: [u8; 16],
    pub dst_ip: [u8; 16],
    pub ip_proto: u8,
    pub ttl: u8,
    pub fragment: bool,
    /// Non-first fragment: no L4 header present.
    pub frag_tail: bool,
    pub ip_bcast: bool,
    pub ip_mcast: bool,
    // L4
    pub l4: L4,
    pub sport: u16,
    pub dport: u16,
    pub tcp_flags: u8,
    pub tcp_seq: u32,
    pub tcp_ack: u32,
    pub tcp_window: u16,
    pub icmp_type: u8,
    pub icmp_code: u8,
    /// ICMP header bytes 4..8 (echo: identifier << 16 | sequence).
    pub icmp_rest: u32,
    /// Application payload (after the L4 header), possibly truncated by snaplen.
    pub payload: &'a [u8],
    /// Payload length announced by headers (may exceed `payload.len()`).
    pub payload_len: u32,
    /// Original length on the wire.
    pub wire_len: u32,
    pub truncated: bool,
}

impl Packet<'_> {
    pub fn is_v6(&self) -> bool {
        self.l3 == L3::Ipv6
    }

    pub fn is_ip(&self) -> bool {
        matches!(self.l3, L3::Ipv4 | L3::Ipv6)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ParseError {
    UnsupportedLinkType,
    TruncatedLinkHeader,
}

#[inline]
fn be16(d: &[u8], o: usize) -> Option<u16> {
    let b = d.get(o..o + 2)?;
    Some(u16::from_be_bytes([b[0], b[1]]))
}

#[inline]
fn be32(d: &[u8], o: usize) -> Option<u32> {
    let b = d.get(o..o + 4)?;
    Some(u32::from_be_bytes([b[0], b[1], b[2], b[3]]))
}

/// Parse one captured frame.
pub fn parse(linktype: u32, data: &[u8], wire_len: u32) -> Result<Packet<'_>, ParseError> {
    let mut p = Packet {
        wire_len: wire_len.max(data.len() as u32),
        ..Default::default()
    };
    match linktype {
        linktype::ETHERNET => parse_ethernet(&mut p, data),
        linktype::RAW | linktype::IPV4 | linktype::IPV6 => {
            match data.first().map(|b| b >> 4) {
                Some(4) => parse_ipv4(&mut p, data),
                Some(6) => parse_ipv6(&mut p, data),
                Some(_) => p.l3 = L3::Other,
                None => return Err(ParseError::TruncatedLinkHeader),
            }
            Ok(())
        }
        linktype::LINUX_SLL => {
            if data.len() < 16 {
                return Err(ParseError::TruncatedLinkHeader);
            }
            p.link_dir = LinkDir::from_pkttype(data[1]);
            mark_link_cast(&mut p, data[1]);
            let proto = be16(data, 14).unwrap_or(0);
            parse_ethertype(&mut p, proto, &data[16..]);
            Ok(())
        }
        linktype::LINUX_SLL2 => {
            if data.len() < 20 {
                return Err(ParseError::TruncatedLinkHeader);
            }
            let proto = be16(data, 0).unwrap_or(0);
            p.link_dir = LinkDir::from_pkttype(data[10]);
            mark_link_cast(&mut p, data[10]);
            parse_ethertype(&mut p, proto, &data[20..]);
            Ok(())
        }
        linktype::NULL | linktype::LOOP => {
            let Some(h) = data.get(0..4) else {
                return Err(ParseError::TruncatedLinkHeader);
            };
            let fam_le = u32::from_le_bytes([h[0], h[1], h[2], h[3]]);
            let fam_be = u32::from_be_bytes([h[0], h[1], h[2], h[3]]);
            let fam = if fam_le < 256 { fam_le } else { fam_be };
            let rest = &data[4..];
            match fam {
                2 => parse_ipv4(&mut p, rest),
                24 | 28 | 30 => parse_ipv6(&mut p, rest),
                _ => p.l3 = L3::Other,
            }
            Ok(())
        }
        _ => return Err(ParseError::UnsupportedLinkType),
    }
    .map(|()| p)
}

fn mark_link_cast(p: &mut Packet<'_>, pkttype: u8) {
    p.l2_bcast = pkttype == 1;
    p.l2_mcast = pkttype == 2;
}

fn parse_ethernet<'a>(p: &mut Packet<'a>, d: &'a [u8]) -> Result<(), ParseError> {
    if d.len() < 14 {
        return Err(ParseError::TruncatedLinkHeader);
    }
    p.has_eth = true;
    p.dst_mac.copy_from_slice(&d[0..6]);
    p.src_mac.copy_from_slice(&d[6..12]);
    p.l2_bcast = p.dst_mac == [0xff; 6];
    p.l2_mcast = !p.l2_bcast && (p.dst_mac[0] & 1) == 1;
    let mut et = be16(d, 12).unwrap_or(0);
    let mut off = 14;
    while (et == ethertype::VLAN || et == ethertype::QINQ) && p.vlan_tags < 2 {
        let Some(tci) = be16(d, off) else {
            p.ethertype = et;
            p.truncated = true;
            return Ok(());
        };
        if p.vlan_tags == 0 {
            p.vlan = tci & 0x0fff;
        }
        p.vlan_tags += 1;
        et = be16(d, off + 2).unwrap_or(0);
        off += 4;
    }
    if off > d.len() {
        p.truncated = true;
        p.ethertype = et;
        return Ok(());
    }
    parse_ethertype(p, et, &d[off..]);
    Ok(())
}

fn parse_ethertype<'a>(p: &mut Packet<'a>, et: u16, d: &'a [u8]) {
    p.ethertype = et;
    match et {
        ethertype::IPV4 => parse_ipv4(p, d),
        ethertype::IPV6 => parse_ipv6(p, d),
        ethertype::ARP => parse_arp(p, d),
        _ => {
            // LLDP, 802.3 + LLC (STP, CDP), ...: the bytes stay readable
            // for the switch announcements (`l2`).
            p.l3 = L3::Other;
            p.payload = d;
            p.payload_len = d.len() as u32;
        }
    }
}

fn parse_arp<'a>(p: &mut Packet<'a>, d: &'a [u8]) {
    p.l3 = L3::Arp;
    // Ethernet/IPv4 ARP only: htype 1, ptype 0x0800, hlen 6, plen 4.
    if d.len() < 28 {
        p.truncated = true;
        return;
    }
    if be16(d, 0) != Some(1) || be16(d, 2) != Some(0x0800) || d[4] != 6 || d[5] != 4 {
        return;
    }
    p.arp.op = be16(d, 6).unwrap_or(0);
    p.arp.sender_mac.copy_from_slice(&d[8..14]);
    p.arp.sender_ip.copy_from_slice(&d[14..18]);
    p.arp.target_mac.copy_from_slice(&d[18..24]);
    p.arp.target_ip.copy_from_slice(&d[24..28]);
    p.payload = &d[..28];
    p.payload_len = 28;
}

fn parse_ipv4<'a>(p: &mut Packet<'a>, d: &'a [u8]) {
    p.l3 = L3::Ipv4;
    if d.len() < 20 {
        p.truncated = true;
        return;
    }
    let ihl = ((d[0] & 0x0f) as usize) * 4;
    if ihl < 20 {
        return;
    }
    let total = be16(d, 2).unwrap_or(0) as usize;
    let frag = be16(d, 6).unwrap_or(0);
    let mf = frag & 0x2000 != 0;
    let off = frag & 0x1fff;
    p.fragment = mf || off != 0;
    p.frag_tail = off != 0;
    p.ttl = d[8];
    p.ip_proto = d[9];
    p.src_ip[..4].copy_from_slice(&d[12..16]);
    p.dst_ip[..4].copy_from_slice(&d[16..20]);
    let dst = &d[16..20];
    p.ip_mcast = (224..=239).contains(&dst[0]);
    p.ip_bcast = dst == [255, 255, 255, 255] || dst[3] == 255;
    if d.len() < ihl {
        p.truncated = true;
        return;
    }
    // L4 length from the IP header (snaplen may cut the buffer shorter).
    let l4_len = total.saturating_sub(ihl);
    let end = if total >= ihl {
        total.min(d.len())
    } else {
        d.len()
    };
    if total > d.len() {
        p.truncated = true;
    }
    if p.frag_tail {
        p.l4 = L4::Other;
        p.payload = d.get(ihl..end).unwrap_or(&[]);
        p.payload_len = l4_len as u32;
        return;
    }
    let ip_proto = p.ip_proto;
    parse_l4(p, ip_proto, d.get(ihl..end).unwrap_or(&[]), l4_len as u32);
}

fn parse_ipv6<'a>(p: &mut Packet<'a>, d: &'a [u8]) {
    p.l3 = L3::Ipv6;
    if d.len() < 40 {
        p.truncated = true;
        return;
    }
    let plen = be16(d, 4).unwrap_or(0) as usize;
    let mut next = d[6];
    p.ttl = d[7];
    p.src_ip.copy_from_slice(&d[8..24]);
    p.dst_ip.copy_from_slice(&d[24..40]);
    p.ip_mcast = d[24] == 0xff;
    let end = (40 + plen).min(d.len());
    if 40 + plen > d.len() {
        p.truncated = true;
    }
    let mut off = 40usize;
    // Walk extension headers (bounded).
    for _ in 0..8 {
        match next {
            0 | 43 | 60 => {
                let (Some(&nh), Some(&len)) = (d.get(off), d.get(off + 1)) else {
                    p.truncated = true;
                    p.ip_proto = next;
                    return;
                };
                next = nh;
                off += (len as usize + 1) * 8;
            }
            44 => {
                let (Some(&nh), Some(fo)) = (d.get(off), be16(d, off + 2)) else {
                    p.truncated = true;
                    p.ip_proto = next;
                    return;
                };
                p.fragment = true;
                p.frag_tail = (fo >> 3) != 0;
                next = nh;
                off += 8;
            }
            ipproto::AH => {
                let (Some(&nh), Some(&len)) = (d.get(off), d.get(off + 1)) else {
                    p.truncated = true;
                    p.ip_proto = next;
                    return;
                };
                next = nh;
                off += (len as usize + 2) * 4;
            }
            _ => break,
        }
    }
    p.ip_proto = next;
    let l4_len = (40 + plen).saturating_sub(off) as u32;
    if off > end {
        p.truncated = true;
        return;
    }
    if p.frag_tail {
        p.l4 = L4::Other;
        p.payload = &d[off..end];
        p.payload_len = l4_len;
        return;
    }
    parse_l4(p, next, &d[off..end], l4_len);
}

fn parse_l4<'a>(p: &mut Packet<'a>, proto: u8, d: &'a [u8], l4_len: u32) {
    match proto {
        ipproto::TCP => {
            p.l4 = L4::Tcp;
            if d.len() < 20 {
                p.truncated = true;
                return;
            }
            p.sport = be16(d, 0).unwrap_or(0);
            p.dport = be16(d, 2).unwrap_or(0);
            p.tcp_seq = be32(d, 4).unwrap_or(0);
            p.tcp_ack = be32(d, 8).unwrap_or(0);
            let doff = ((d[12] >> 4) as usize) * 4;
            p.tcp_flags = d[13];
            p.tcp_window = be16(d, 14).unwrap_or(0);
            if doff < 20 {
                return;
            }
            p.payload_len = l4_len.saturating_sub(doff as u32);
            match d.get(doff..) {
                Some(pl) => p.payload = pl,
                None => p.truncated = true,
            }
        }
        ipproto::UDP => {
            p.l4 = L4::Udp;
            if d.len() < 8 {
                p.truncated = true;
                return;
            }
            p.sport = be16(d, 0).unwrap_or(0);
            p.dport = be16(d, 2).unwrap_or(0);
            p.payload_len = l4_len.saturating_sub(8);
            p.payload = &d[8..];
        }
        ipproto::ICMP | ipproto::ICMPV6 => {
            p.l4 = if proto == ipproto::ICMP {
                L4::Icmp
            } else {
                L4::Icmpv6
            };
            if d.len() < 4 {
                p.truncated = true;
                return;
            }
            p.icmp_type = d[0];
            p.icmp_code = d[1];
            if d.len() >= 8 {
                p.icmp_rest = u32::from_be_bytes([d[4], d[5], d[6], d[7]]);
            }
            let hl = 8.min(d.len());
            p.payload = &d[hl..];
            p.payload_len = l4_len.saturating_sub(8);
        }
        _ => {
            p.l4 = L4::Other;
            p.payload = d;
            p.payload_len = l4_len;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pktgen::{self, Ip, Proto};

    #[test]
    fn ethernet_ipv4_tcp() {
        let f = pktgen::frame(
            &pktgen::Eth::default(),
            Ip::v4([192, 168, 1, 10], [140, 82, 121, 4]),
            Proto::Tcp {
                sport: 51000,
                dport: 443,
                flags: tcpflag::SYN,
                seq: 7,
                ack: 0,
            },
            b"",
        );
        let p = parse(linktype::ETHERNET, &f, f.len() as u32).unwrap();
        assert_eq!(p.l3, L3::Ipv4);
        assert_eq!(p.l4, L4::Tcp);
        assert_eq!((p.sport, p.dport), (51000, 443));
        assert_eq!(p.tcp_flags, tcpflag::SYN);
        assert_eq!(p.tcp_seq, 7);
        assert_eq!(&p.src_ip[..4], &[192, 168, 1, 10]);
        assert_eq!(p.ttl, 64);
        assert!(p.payload.is_empty());
        assert!(!p.truncated);
    }

    #[test]
    fn vlan_ipv6_udp_payload() {
        let eth = pktgen::Eth {
            vlan: vec![42, 7],
            ..Default::default()
        };
        let src = [0x20, 0x01, 0x0d, 0xb8, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1];
        let dst = [0x20, 0x01, 0x0d, 0xb8, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 2];
        let f = pktgen::frame(
            &eth,
            Ip::v6(src, dst),
            Proto::Udp {
                sport: 5000,
                dport: 53,
            },
            b"hello",
        );
        let p = parse(linktype::ETHERNET, &f, f.len() as u32).unwrap();
        assert_eq!(p.vlan, 42);
        assert_eq!(p.vlan_tags, 2);
        assert_eq!(p.l3, L3::Ipv6);
        assert_eq!(p.l4, L4::Udp);
        assert_eq!(p.dport, 53);
        assert_eq!(p.payload, b"hello");
        assert_eq!(p.payload_len, 5);
    }

    #[test]
    fn arp_request() {
        let f = pktgen::arp_request([2, 0, 0, 0, 0, 1], [192, 168, 1, 1], [192, 168, 1, 23]);
        let p = parse(linktype::ETHERNET, &f, f.len() as u32).unwrap();
        assert_eq!(p.l3, L3::Arp);
        assert!(p.l2_bcast);
        assert_eq!(p.arp.op, 1);
        assert_eq!(p.arp.target_ip, [192, 168, 1, 23]);
    }

    #[test]
    fn icmp_echo_and_truncation() {
        let f = pktgen::frame(
            &pktgen::Eth::default(),
            Ip::v4([10, 0, 0, 1], [10, 0, 0, 2]),
            Proto::Icmp { ty: 8, code: 0 },
            &[0xab; 56],
        );
        let p = parse(linktype::ETHERNET, &f, f.len() as u32).unwrap();
        assert_eq!(p.l4, L4::Icmp);
        assert_eq!(p.icmp_type, 8);
        assert_eq!(p.payload.len(), 56);
        // Snaplen cut in the middle of the payload.
        let cut = &f[..60];
        let p = parse(linktype::ETHERNET, cut, f.len() as u32).unwrap();
        assert!(p.truncated);
        assert_eq!(p.l4, L4::Icmp);
        assert_eq!(p.payload_len, 56);
        assert_eq!(p.wire_len, f.len() as u32);
    }

    #[test]
    fn raw_and_cooked() {
        let f = pktgen::frame(
            &pktgen::Eth::default(),
            Ip::v4([10, 0, 0, 1], [10, 0, 0, 2]),
            Proto::Udp { sport: 1, dport: 2 },
            b"x",
        );
        let ip = &f[14..];
        let p = parse(linktype::RAW, ip, ip.len() as u32).unwrap();
        assert_eq!((p.l3, p.l4, p.dport), (L3::Ipv4, L4::Udp, 2));
        let sll = pktgen::sll(4, 0x0800, ip);
        let p = parse(linktype::LINUX_SLL, &sll, sll.len() as u32).unwrap();
        assert_eq!(p.link_dir, LinkDir::Out);
        assert_eq!(p.l4, L4::Udp);
        let sll2 = pktgen::sll2(0, 0x0800, ip);
        let p = parse(linktype::LINUX_SLL2, &sll2, sll2.len() as u32).unwrap();
        assert_eq!(p.link_dir, LinkDir::In);
        assert_eq!(p.payload, b"x");
    }

    #[test]
    fn rejects_garbage_without_panicking() {
        assert_eq!(
            parse(linktype::ETHERNET, &[1, 2, 3], 3).unwrap_err(),
            ParseError::TruncatedLinkHeader
        );
        assert_eq!(
            parse(9999, &[0; 64], 64).unwrap_err(),
            ParseError::UnsupportedLinkType
        );
        // IPv4 with bogus IHL and total length.
        let mut f = vec![0u8; 14];
        f[12] = 0x08;
        f.extend_from_slice(&[0x4f, 0, 0xff, 0xff, 0, 0, 0x3f, 0xff, 64, 6]);
        f.extend_from_slice(&[0; 10]);
        let p = parse(linktype::ETHERNET, &f, f.len() as u32).unwrap();
        assert!(p.truncated);
    }
}
