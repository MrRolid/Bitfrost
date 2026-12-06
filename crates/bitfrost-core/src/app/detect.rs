//! Lightweight L7 detection by ports and payload signatures (SPEC 2.2): picks
//! the protocol (and with it the class colour) and decides which parser of
//! the `l7` engine sees the flow.

use crate::event::l7;
use crate::parse::{L4, Packet, ipproto};

/// How sure a detection is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Strength {
    /// Well-known port only.
    Port = 1,
    /// Payload signature matched.
    Signature = 2,
}

const HTTP_METHODS: [&[u8]; 9] = [
    b"GET ",
    b"POST ",
    b"HEAD ",
    b"PUT ",
    b"DELETE ",
    b"OPTIONS ",
    b"PATCH ",
    b"CONNECT ",
    b"HTTP/1.",
];

#[inline]
fn either(p: &Packet<'_>, port: u16) -> bool {
    p.sport == port || p.dport == port
}

/// Detect by IP protocol alone (no ports).
pub fn by_ip_proto(proto: u8) -> Option<(u8, Strength)> {
    match proto {
        ipproto::ESP | ipproto::AH => Some((l7::IPSEC, Strength::Signature)),
        _ => None,
    }
}

/// Detection for one packet. `payload` may be empty (then ports only).
pub fn detect(p: &Packet<'_>) -> Option<(u8, Strength)> {
    if let Some(r) = by_ip_proto(p.ip_proto) {
        return Some(r);
    }
    let d = p.payload;
    match p.l4 {
        L4::Tcp => {
            if d.len() >= 3
                && (d[0] == 0x16 || d[0] == 0x17 || d[0] == 0x15 || d[0] == 0x14)
                && d[1] == 0x03
                && d[2] <= 0x04
            {
                return Some((
                    if either(p, 853) { l7::DOT } else { l7::TLS },
                    Strength::Signature,
                ));
            }
            if d.starts_with(b"SSH-") {
                return Some((l7::SSH, Strength::Signature));
            }
            if HTTP_METHODS.iter().any(|m| d.starts_with(m)) {
                return Some((l7::HTTP, Strength::Signature));
            }
            tcp_port(p)
        }
        L4::Udp => {
            // QUIC long header: form bit + fixed bit, known version.
            if d.len() >= 5 && d[0] & 0xc0 == 0xc0 {
                let ver = u32::from_be_bytes([d[1], d[2], d[3], d[4]]);
                if ver == 1 || ver == 0x6b33_43cf || ver >> 8 == 0x00ff_0000 {
                    return Some((l7::QUIC, Strength::Signature));
                }
            }
            // WireGuard: type 1-4, three reserved zero bytes, fixed sizes.
            if d.len() >= 32 && (1..=4).contains(&d[0]) && d[1] == 0 && d[2] == 0 && d[3] == 0 {
                let ok = match d[0] {
                    1 => p.payload_len == 148,
                    2 => p.payload_len == 92,
                    3 => p.payload_len == 64,
                    _ => p.payload_len >= 32 && p.payload_len.is_multiple_of(16),
                };
                if ok {
                    return Some((l7::WIREGUARD, Strength::Signature));
                }
            }
            udp_port(p)
        }
        _ => None,
    }
}

fn tcp_port(p: &Packet<'_>) -> Option<(u8, Strength)> {
    let s = Strength::Port;
    let r = if either(p, 443)
        || either(p, 8443)
        || either(p, 993)
        || either(p, 995)
        || either(p, 465)
    {
        l7::TLS
    } else if either(p, 853) {
        l7::DOT
    } else if either(p, 22) {
        l7::SSH
    } else if either(p, 80) || either(p, 8080) {
        l7::HTTP
    } else if either(p, 53) {
        l7::DNS
    } else if either(p, 445) || either(p, 139) {
        l7::SMB
    } else if either(p, 1194) {
        l7::OPENVPN
    } else if either(p, 21) {
        l7::FTP
    } else if either(p, 2049) {
        l7::NFS
    } else if either(p, 873) {
        l7::RSYNC
    } else {
        return None;
    };
    Some((r, s))
}

fn udp_port(p: &Packet<'_>) -> Option<(u8, Strength)> {
    let s = Strength::Port;
    let r = if either(p, 53) {
        l7::DNS
    } else if either(p, 5353) {
        l7::MDNS
    } else if either(p, 5355) {
        l7::LLMNR
    } else if either(p, 2049) {
        l7::NFS
    } else if either(p, 1900) || either(p, 3702) {
        l7::SSDP
    } else if either(p, 67) || either(p, 68) || either(p, 546) || either(p, 547) {
        l7::DHCP
    } else if either(p, 123) {
        l7::NTP
    } else if either(p, 137) || either(p, 138) {
        l7::NETBIOS
    } else if either(p, 500) || either(p, 4500) {
        l7::IPSEC
    } else if either(p, 1194) {
        l7::OPENVPN
    } else if either(p, 51820) {
        l7::WIREGUARD
    } else if either(p, 443) {
        // UDP 443 without a long header (1-RTT short header).
        l7::QUIC
    } else if either(p, 853) {
        l7::DOT
    } else {
        return None;
    };
    Some((r, s))
}

/// Whether payloads of this protocol are encrypted by definition
/// (SPEC 2.3 point 1: known protocol wins over the entropy estimate).
pub fn encrypted_protocol(proto: u8) -> bool {
    matches!(
        proto,
        l7::TLS | l7::QUIC | l7::WIREGUARD | l7::IPSEC | l7::OPENVPN | l7::DOT
    )
}

/// Protocols whose payload is readable structure (names, headers).
pub fn plaintext_protocol(proto: u8) -> bool {
    matches!(
        proto,
        l7::DNS | l7::MDNS | l7::SSDP | l7::DHCP | l7::NETBIOS | l7::LLMNR | l7::FTP
    )
}
