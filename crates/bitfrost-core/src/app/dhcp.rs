//! DHCPv4 (RFC 2131/2132) and DHCPv6 (RFC 8415): message type, client
//! hostname / FQDN, vendor class, offered address.

use super::rd::{Rd, text};

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Dhcp {
    pub msg_type: u8,
    pub hostname: Option<String>,
    pub vendor: Option<String>,
    pub requested: Option<[u8; 4]>,
    pub yiaddr: [u8; 4],
    pub v6: bool,
}

fn v4_type(t: u8) -> &'static str {
    match t {
        1 => "DISCOVER",
        2 => "OFFER",
        3 => "REQUEST",
        4 => "DECLINE",
        5 => "ACK",
        6 => "NAK",
        7 => "RELEASE",
        8 => "INFORM",
        _ => "DHCP",
    }
}

fn v6_type(t: u8) -> &'static str {
    match t {
        1 => "SOLICIT",
        2 => "ADVERTISE",
        3 => "REQUEST",
        4 => "CONFIRM",
        5 => "RENEW",
        6 => "REBIND",
        7 => "REPLY",
        8 => "RELEASE",
        11 => "INFO-REQ",
        _ => "DHCPv6",
    }
}

/// DNS-encoded FQDN (option 81 / DHCPv6 option 39).
fn fqdn(b: &[u8]) -> String {
    let mut out = Vec::new();
    let mut r = Rd::new(b);
    while let Some(l) = r.vec8() {
        if l.is_empty() {
            break;
        }
        if !out.is_empty() {
            out.push(b'.');
        }
        out.extend_from_slice(l);
    }
    if out.is_empty() {
        // Some clients send ASCII instead of wire format.
        return text(b, 64);
    }
    text(&out, 64)
}

pub fn parse_v4(d: &[u8]) -> Option<Dhcp> {
    let mut r = Rd::new(d);
    let op = r.u8()?;
    if op != 1 && op != 2 {
        return None;
    }
    r.skip(15)?;
    let yi = r.bytes(4)?;
    if d.get(236..240)? != [0x63, 0x82, 0x53, 0x63] {
        return None;
    }
    let mut m = Dhcp::default();
    m.yiaddr.copy_from_slice(yi);
    let mut o = Rd::at(d, 240);
    while let Some(code) = o.u8() {
        match code {
            0 => continue,
            255 => break,
            _ => {}
        }
        let Some(v) = o.vec8() else { break };
        match code {
            53 if !v.is_empty() => m.msg_type = v[0],
            12 => m.hostname = Some(text(v, 64)),
            81 if v.len() > 3 && m.hostname.is_none() => m.hostname = Some(fqdn(&v[3..])),
            60 => m.vendor = Some(text(v, 40)),
            50 if v.len() == 4 => m.requested = Some([v[0], v[1], v[2], v[3]]),
            _ => {}
        }
    }
    Some(m)
}

pub fn parse_v6(d: &[u8]) -> Option<Dhcp> {
    let mut r = Rd::new(d);
    let t = r.u8()?;
    if !(1..=13).contains(&t) {
        return None;
    }
    r.skip(3)?;
    let mut m = Dhcp {
        msg_type: t,
        v6: true,
        ..Default::default()
    };
    while let (Some(code), Some(v)) = (r.be16(), r.vec16()) {
        match code {
            39 if v.len() > 1 => m.hostname = Some(fqdn(&v[1..])),
            16 if v.len() > 6 => m.vendor = Some(text(&v[6..], 40)),
            _ => {}
        }
    }
    Some(m)
}

pub fn summary(m: &Dhcp) -> String {
    let mut s = if m.v6 {
        v6_type(m.msg_type).to_string()
    } else {
        v4_type(m.msg_type).to_string()
    };
    if let Some(h) = &m.hostname {
        s.push(' ');
        s.push_str(&crate::markup::host(h));
    }
    if let Some(v) = &m.vendor {
        s.push_str(&format!(" ({v})"));
    }
    if let Some(a) = m.requested {
        s.push_str(&format!(
            " {} {}",
            crate::markup::word("wants"),
            crate::markup::ip(&format!("{}.{}.{}.{}", a[0], a[1], a[2], a[3]))
        ));
    }
    if m.yiaddr != [0; 4] && matches!(m.msg_type, 2 | 5) {
        let a = m.yiaddr;
        s.push_str(&format!(
            " › {}",
            crate::markup::ip(&format!("{}.{}.{}.{}", a[0], a[1], a[2], a[3]))
        ));
    }
    s
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pktgen;

    #[test]
    fn v4_request_and_ack() {
        let d = pktgen::dhcp_v4(
            3,
            [2, 0, 0, 0, 0, 7],
            Some("notebook7"),
            Some("MSFT 5.0"),
            [0; 4],
        );
        assert_eq!(
            crate::markup::plain(&summary(&parse_v4(&d).unwrap())),
            "REQUEST notebook7 (MSFT 5.0)"
        );
        let d = pktgen::dhcp_v4(5, [2, 0, 0, 0, 0, 7], None, None, [192, 168, 1, 50]);
        assert_eq!(
            crate::markup::plain(&summary(&parse_v4(&d).unwrap())),
            "ACK › 192.168.1.50"
        );
        assert!(parse_v4(&d[..200]).is_none());
    }

    #[test]
    fn v6_solicit() {
        let mut d = vec![1, 0xaa, 0xbb, 0xcc];
        let name = [6, b'l', b'a', b'p', b't', b'o', b'p', 0];
        d.extend_from_slice(&39u16.to_be_bytes());
        d.extend_from_slice(&((name.len() + 1) as u16).to_be_bytes());
        d.push(1);
        d.extend_from_slice(&name);
        assert_eq!(
            crate::markup::plain(&summary(&parse_v6(&d).unwrap())),
            "SOLICIT laptop"
        );
    }
}
