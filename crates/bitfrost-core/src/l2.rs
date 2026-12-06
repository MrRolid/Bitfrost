//! Switches that announce themselves (Topology map): LLDP, CDP and STP
//! bridge PDUs. A switch is only ever known from its own announcement –
//! never inferred from traffic patterns (SCENES 4.3).
//!
//! The probe turns an announcement into a device string:
//! `lldp <mac> <host:name> port <id>` (name and port only when announced),
//! `cdp ...` likewise, `stp <mac> bridge` for a spanning-tree bridge.

use crate::parse::Packet;

/// Which protocol announced the switch.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Proto {
    Lldp,
    Cdp,
    Stp,
}

impl Proto {
    pub fn tag(self) -> &'static str {
        match self {
            Proto::Lldp => "lldp",
            Proto::Cdp => "cdp",
            Proto::Stp => "stp",
        }
    }

    pub fn from_tag(s: &str) -> Option<Proto> {
        match s {
            "lldp" => Some(Proto::Lldp),
            "cdp" => Some(Proto::Cdp),
            "stp" => Some(Proto::Stp),
            _ => None,
        }
    }
}

/// One announcement.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Announce {
    pub proto: Proto,
    /// The announcing switch: its bridge MAC (STP), the chassis MAC (LLDP
    /// when the chassis id is a MAC) or the frame's source MAC.
    pub mac: [u8; 6],
    pub name: Option<String>,
    pub port: Option<String>,
}

pub const LLDP_ETHERTYPE: u16 = 0x88cc;
const CDP_DST: [u8; 6] = [0x01, 0x00, 0x0c, 0xcc, 0xcc, 0xcc];
const STP_DST: [u8; 6] = [0x01, 0x80, 0xc2, 0x00, 0x00, 0x00];

fn text(b: &[u8]) -> Option<String> {
    let s: String = String::from_utf8_lossy(b)
        .chars()
        .filter(|c| !c.is_control())
        .take(48)
        .collect();
    let s = s.trim().to_string();
    (!s.is_empty()).then_some(s)
}

/// The announcement in a non-IP frame (`p.payload` = the bytes after the
/// ethertype / 802.3 length field).
pub fn announce(p: &Packet<'_>) -> Option<Announce> {
    if !p.has_eth {
        return None;
    }
    let d = p.payload;
    if p.ethertype == LLDP_ETHERTYPE {
        return lldp(p.src_mac, d);
    }
    // 802.3 length + LLC
    if p.ethertype > 1500 {
        return None;
    }
    if p.dst_mac == CDP_DST && d.len() >= 8 && d[..8] == [0xaa, 0xaa, 0x03, 0, 0, 0x0c, 0x20, 0] {
        return cdp(p.src_mac, &d[8..]);
    }
    if p.dst_mac == STP_DST && d.len() >= 3 && d[..3] == [0x42, 0x42, 0x03] {
        return stp(p.src_mac, &d[3..]);
    }
    None
}

fn lldp(src: [u8; 6], mut d: &[u8]) -> Option<Announce> {
    let mut a = Announce {
        proto: Proto::Lldp,
        mac: src,
        name: None,
        port: None,
    };
    let mut chassis = false;
    while d.len() >= 2 {
        let h = u16::from_be_bytes([d[0], d[1]]);
        let (t, n) = (h >> 9, (h & 0x1ff) as usize);
        let Some(v) = d.get(2..2 + n) else { break };
        match t {
            0 => break,
            // Chassis id, subtype 4 = MAC address.
            1 if n == 7 && v[0] == 4 => {
                a.mac.copy_from_slice(&v[1..7]);
                chassis = true;
            }
            1 => chassis = true,
            2 if n > 1 => a.port = text(&v[1..]),
            5 => a.name = text(v),
            _ => {}
        }
        d = &d[2 + n..];
    }
    chassis.then_some(a)
}

fn cdp(src: [u8; 6], d: &[u8]) -> Option<Announce> {
    // version, ttl, checksum
    let mut d = d.get(4..)?;
    let mut a = Announce {
        proto: Proto::Cdp,
        mac: src,
        name: None,
        port: None,
    };
    while d.len() >= 4 {
        let t = u16::from_be_bytes([d[0], d[1]]);
        let n = u16::from_be_bytes([d[2], d[3]]) as usize;
        if n < 4 {
            break;
        }
        let Some(v) = d.get(4..n) else { break };
        match t {
            1 => a.name = text(v),
            3 => a.port = text(v),
            _ => {}
        }
        d = &d[n..];
    }
    Some(a)
}

fn stp(src: [u8; 6], d: &[u8]) -> Option<Announce> {
    // protocol id 0, version, type; configuration / RST BPDUs carry the
    // bridge id at offset 17 (priority 2 bytes + MAC).
    if d.len() < 4 || d[0] != 0 || d[1] != 0 {
        return None;
    }
    let mac = match d.get(19..25) {
        Some(m) if d[3] == 0x00 || d[3] == 0x02 => {
            let mut b = [0u8; 6];
            b.copy_from_slice(m);
            b
        }
        _ => src,
    };
    Some(Announce {
        proto: Proto::Stp,
        mac,
        name: None,
        port: None,
    })
}

/// The device string of an announcement (see the module doc).
pub fn summary(a: &Announce) -> String {
    let m = a.mac;
    let mut s = format!(
        "{} {}",
        a.proto.tag(),
        crate::markup::mac(&format!(
            "{:02x}:{:02x}:{:02x}:{:02x}:{:02x}:{:02x}",
            m[0], m[1], m[2], m[3], m[4], m[5]
        ))
    );
    if let Some(n) = &a.name {
        s.push(' ');
        s.push_str(&crate::markup::host(n));
    }
    match (&a.port, a.proto) {
        (Some(p), _) => {
            s.push_str(" port ");
            s.push_str(p);
        }
        (None, Proto::Stp) => s.push_str(" bridge"),
        _ => {}
    }
    s
}

/// Parse a device string back (Topology map): None for any other string.
pub fn parse_summary(s: &str) -> Option<Announce> {
    use crate::markup::{Piece, SpanKind, pieces};
    let (tag, _) = s.split_once(' ')?;
    let proto = Proto::from_tag(tag)?;
    let mut mac = None;
    let mut name = None;
    for p in pieces(s) {
        match p {
            Piece::Span(SpanKind::Mac, m) if mac.is_none() => mac = crate::watch::parse_mac(m),
            Piece::Span(SpanKind::Host, h) if name.is_none() => name = Some(h.to_string()),
            _ => {}
        }
    }
    let port = s
        .rsplit_once(" port ")
        .map(|(_, p)| p.to_string())
        .filter(|p| !p.is_empty());
    Some(Announce {
        proto,
        mac: mac?,
        name,
        port,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::parse::{self, linktype};

    fn frame(dst: [u8; 6], src: [u8; 6], et: u16, body: &[u8]) -> Vec<u8> {
        let mut f = dst.to_vec();
        f.extend_from_slice(&src);
        f.extend_from_slice(&et.to_be_bytes());
        f.extend_from_slice(body);
        f.resize(f.len().max(60), 0);
        f
    }

    fn ann(f: &[u8]) -> Option<Announce> {
        let p = parse::parse(linktype::ETHERNET, f, f.len() as u32).unwrap();
        announce(&p)
    }

    const SW: [u8; 6] = [0x00, 0x1b, 0x21, 0x0a, 0x0b, 0x0c];

    #[test]
    fn lldp_cdp_stp_announcements() {
        // LLDP: chassis MAC, port "g1", system name "sw-core".
        let mut b = vec![0x02, 0x07, 0x04];
        b.extend_from_slice(&SW);
        b.extend_from_slice(&[0x04, 0x03, 0x05, b'g', b'1', 0x06, 0x02, 0x00, 0x78]);
        b.extend_from_slice(&[0x0a, 0x07]);
        b.extend_from_slice(b"sw-core");
        b.extend_from_slice(&[0, 0]);
        let a = ann(&frame([0x01, 0x80, 0xc2, 0, 0, 0x0e], [2; 6], 0x88cc, &b)).unwrap();
        assert_eq!(a.proto, Proto::Lldp);
        assert_eq!(a.mac, SW);
        assert_eq!(a.name.as_deref(), Some("sw-core"));
        assert_eq!(a.port.as_deref(), Some("g1"));
        let s = summary(&a);
        assert_eq!(parse_summary(&s), Some(a));
        // CDP: device id and port.
        let mut c = vec![0xaa, 0xaa, 0x03, 0, 0, 0x0c, 0x20, 0, 2, 180, 0, 0];
        c.extend_from_slice(&[0, 1, 0, 9]);
        c.extend_from_slice(b"sw-2a");
        c.extend_from_slice(&[0, 3, 0, 8]);
        c.extend_from_slice(b"Gi0/");
        let len = c.len() as u16;
        let a = ann(&frame(CDP_DST, SW, len, &c)).unwrap();
        assert_eq!(a.proto, Proto::Cdp);
        assert_eq!(a.name.as_deref(), Some("sw-2a"));
        assert_eq!(a.port.as_deref(), Some("Gi0/"));
        // STP configuration BPDU: bridge id priority 0x8000 + MAC.
        let mut s = vec![0x42, 0x42, 0x03, 0, 0, 0, 0, 0];
        s.extend_from_slice(&[0x80, 0x00]);
        s.extend_from_slice(&[9; 6]);
        s.extend_from_slice(&[0, 0, 0, 0, 0x80, 0x00]);
        s.extend_from_slice(&SW);
        s.extend_from_slice(&[0x80, 0x01, 0, 0, 0x14, 0, 0x02, 0, 0x0f, 0]);
        let a = ann(&frame(STP_DST, [3; 6], 38, &s)).unwrap();
        assert_eq!(a.proto, Proto::Stp);
        assert_eq!(a.mac, SW);
        assert!(summary(&a).ends_with(" bridge"));
        // Anything else announces nothing.
        assert_eq!(ann(&frame([0xff; 6], SW, 0x88b5, &[1, 2, 3])), None);
        assert_eq!(parse_summary("who-has 1.2.3.4"), None);
    }
}
