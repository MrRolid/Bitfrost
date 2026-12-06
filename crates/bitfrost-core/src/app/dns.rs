//! DNS wire format (RFC 1035) shared by DNS, mDNS (RFC 6762), LLMNR
//! (RFC 4795) and NetBIOS name service (RFC 1002). Questions and the first
//! answers are decoded with compression pointers followed safely.

use super::rd::{Rd, text};
use crate::markup as mk;

pub const T_A: u16 = 1;
pub const T_NS: u16 = 2;
pub const T_CNAME: u16 = 5;
pub const T_PTR: u16 = 12;
pub const T_TXT: u16 = 16;
pub const T_AAAA: u16 = 28;
pub const T_SRV: u16 = 33;
pub const T_NB: u16 = 32;
pub const T_HTTPS: u16 = 65;
pub const T_OPT: u16 = 41;

pub const MAX_NAME: usize = 255;
const MAX_ANSWERS: usize = 8;

pub fn type_name(t: u16) -> String {
    match t {
        T_A => "A".into(),
        T_NS => "NS".into(),
        T_CNAME => "CNAME".into(),
        6 => "SOA".into(),
        T_PTR => "PTR".into(),
        15 => "MX".into(),
        T_TXT => "TXT".into(),
        T_AAAA => "AAAA".into(),
        T_SRV => "SRV".into(),
        T_NB => "NB".into(),
        64 => "SVCB".into(),
        T_HTTPS => "HTTPS".into(),
        255 => "ANY".into(),
        other => format!("TYPE{other}"),
    }
}

/// Decoded resource data (summary only).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RData {
    Addr(std::net::IpAddr),
    Name(String),
    Text(String),
    Other,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Record {
    pub name: String,
    pub rtype: u16,
    /// Time to live in seconds (0 where the format has none).
    pub ttl: u32,
    pub data: RData,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Message {
    pub id: u16,
    pub response: bool,
    pub opcode: u8,
    pub rcode: u8,
    pub qname: Option<String>,
    pub qtype: u16,
    /// Records in the answer section (the parsed `answers` also hold
    /// additional records, which mDNS uses).
    pub an_count: u16,
    pub answers: Vec<Record>,
}

/// Read a (possibly compressed) name starting at `pos` in `msg`. Returns
/// the name and the position after it in the original stream.
pub fn read_name(msg: &[u8], pos: usize) -> Option<(String, usize)> {
    let mut out = String::new();
    let mut p = pos;
    let mut end = None;
    let mut jumps = 0;
    loop {
        let len = *msg.get(p)? as usize;
        match len & 0xc0 {
            0x00 => {
                if len == 0 {
                    p += 1;
                    break;
                }
                let label = msg.get(p + 1..p + 1 + len)?;
                if !out.is_empty() {
                    out.push('.');
                }
                if out.len() + len > MAX_NAME {
                    return None;
                }
                out.push_str(&text(label, 63).replace('.', "\\."));
                p += 1 + len;
            }
            0xc0 => {
                let off = ((len & 0x3f) << 8) | *msg.get(p + 1)? as usize;
                if end.is_none() {
                    end = Some(p + 2);
                }
                jumps += 1;
                // Pointers must go backwards; bounded to defeat loops.
                if jumps > 16 || off >= p {
                    return None;
                }
                p = off;
            }
            _ => return None,
        }
    }
    Some((out, end.unwrap_or(p)))
}

/// Parse a DNS message (without the TCP length prefix).
pub fn parse(msg: &[u8]) -> Option<Message> {
    let mut r = Rd::new(msg);
    let id = r.be16()?;
    let flags = r.be16()?;
    let qd = r.be16()?;
    let an = r.be16()?;
    let ns = r.be16()?;
    let ar = r.be16()?;
    let mut m = Message {
        id,
        response: flags & 0x8000 != 0,
        opcode: ((flags >> 11) & 0xf) as u8,
        rcode: (flags & 0xf) as u8,
        an_count: an,
        ..Default::default()
    };
    if qd > 64 || an > 512 || ns > 512 || ar > 512 {
        return None;
    }
    let mut p = 12;
    for i in 0..qd {
        let (name, np) = read_name(msg, p)?;
        let mut q = Rd::at(msg, np);
        let qtype = q.be16()?;
        q.be16()?;
        p = q.pos;
        if i == 0 {
            m.qname = Some(name);
            m.qtype = qtype;
        }
    }
    // Answers, then additional records (mDNS puts SRV/A there).
    let total = an as usize + ns as usize + ar as usize;
    for i in 0..total {
        let Some((name, np)) = read_name(msg, p) else {
            break;
        };
        let mut q = Rd::at(msg, np);
        let (Some(rtype), Some(_class), Some(ttl), Some(rdata)) =
            (q.be16(), q.be16(), q.be32(), q.vec16())
        else {
            break;
        };
        let rstart = q.pos - rdata.len();
        p = q.pos;
        let in_authority = i >= an as usize && i < an as usize + ns as usize;
        // OPT pseudo records (EDNS) carry no name data.
        if in_authority || rtype == T_OPT || m.answers.len() >= MAX_ANSWERS {
            continue;
        }
        let data = match rtype {
            T_A if rdata.len() == 4 => {
                RData::Addr(std::net::Ipv4Addr::new(rdata[0], rdata[1], rdata[2], rdata[3]).into())
            }
            T_AAAA if rdata.len() == 16 => {
                let mut a = [0u8; 16];
                a.copy_from_slice(rdata);
                RData::Addr(std::net::Ipv6Addr::from(a).into())
            }
            T_CNAME | T_PTR | T_NS => read_name(msg, rstart)
                .map(|(n, _)| RData::Name(n))
                .unwrap_or(RData::Other),
            T_SRV if rdata.len() > 6 => read_name(msg, rstart + 6)
                .map(|(n, _)| RData::Name(n))
                .unwrap_or(RData::Other),
            T_TXT => Rd::new(rdata)
                .vec8()
                .map(|t| RData::Text(text(t, 60)))
                .unwrap_or(RData::Other),
            _ => RData::Other,
        };
        m.answers.push(Record {
            name,
            rtype,
            ttl,
            data,
        });
    }
    Some(m)
}

fn rcode_name(rc: u8) -> &'static str {
    match rc {
        1 => "FORMERR",
        2 => "SERVFAIL",
        3 => "NXDOMAIN",
        4 => "NOTIMP",
        5 => "REFUSED",
        _ => "ERROR",
    }
}

/// One-line summary for the ticker (plain DNS / LLMNR).
pub fn summary(m: &Message) -> Option<String> {
    let q = m.qname.as_deref().filter(|s| !s.is_empty()).unwrap_or(".");
    let q = &mk::name(q);
    if !m.response {
        return Some(format!("{q} {}", type_name(m.qtype)));
    }
    if m.rcode != 0 {
        return Some(format!("{q} {}", rcode_name(m.rcode)));
    }
    let addr = m.answers.iter().find_map(|a| match &a.data {
        RData::Addr(ip) => Some(mk::ip(&ip.to_string())),
        _ => None,
    });
    let alias = m.answers.iter().find_map(|a| match &a.data {
        RData::Name(n) if a.rtype == T_CNAME => Some(mk::name(n)),
        _ => None,
    });
    match (addr, alias) {
        (Some(a), Some(c)) => Some(format!("{q} › {c} › {a}")),
        (Some(a), None) => Some(format!("{q} › {a}")),
        (None, Some(c)) => Some(format!("{q} › {c}")),
        (None, None) => match m.answers.first() {
            Some(Record {
                data: RData::Name(n),
                ..
            }) => Some(format!("{q} › {}", mk::name(n))),
            _ => Some(format!(
                "{q} {} ({})",
                type_name(m.qtype),
                mk::word("empty")
            )),
        },
    }
}

/// mDNS: device and service names (SPEC 2.2: printers, TVs, phones).
pub fn mdns_names(m: &Message) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let mut push = |s: String| {
        if !s.is_empty() && !out.contains(&s) && out.len() < 3 {
            out.push(s);
        }
    };
    if !m.response {
        if let Some(q) = &m.qname {
            push(format!(
                "{} {}",
                mk::word("looking-for"),
                local_or_service(q)
            ));
        }
        return out;
    }
    for a in &m.answers {
        match (&a.data, a.rtype) {
            (RData::Name(inst), T_PTR) => {
                // "Living Room TV._googlecast._tcp.local" -> "Living Room TV (googlecast)"
                let svc = strip_local(&a.name);
                let svc = svc.trim_start_matches('_').split("._").next().unwrap_or("");
                let name = instance_name(inst);
                if a.name.starts_with("_services._dns-sd") {
                    push(format!("{} {}", mk::word("service"), strip_local(inst)));
                } else if a.name.contains(".in-addr.arpa") || a.name.contains(".ip6.arpa") {
                    push(mk::host(&strip_local(inst)));
                } else {
                    push(format!("{} ({svc})", mk::host(&name)));
                }
            }
            (RData::Addr(ip), _) => push(format!(
                "{} › {}",
                mk::host(&strip_local(&a.name)),
                mk::ip(&ip.to_string())
            )),
            (RData::Name(target), T_SRV) => push(format!(
                "{} @ {}",
                mk::host(&instance_name(&a.name)),
                mk::host(&strip_local(target))
            )),
            _ => {}
        }
    }
    out
}

/// mDNS question: a service type (`_ipp._tcp`) stays protocol text, a
/// host or instance name is a local name.
fn local_or_service(q: &str) -> String {
    let s = strip_local(q);
    if s.starts_with('_') { s } else { mk::host(&s) }
}

/// Host name an mDNS response announces for an address ("shelly-plug-3"
/// from the A record "shelly-plug-3.local").
pub fn mdns_host(m: &Message) -> Option<String> {
    if !m.response {
        return None;
    }
    m.answers.iter().find_map(|a| match a.data {
        RData::Addr(_) if !a.name.contains(".arpa") => Some(strip_local(&a.name)),
        _ => None,
    })
}

fn strip_local(n: &str) -> String {
    n.strip_suffix(".local").unwrap_or(n).to_string()
}

/// "My Printer._ipp._tcp.local" -> "My Printer"
fn instance_name(n: &str) -> String {
    match n.find("._") {
        Some(i) => n[..i].replace("\\.", "."),
        None => strip_local(n),
    }
}

/// NetBIOS first-level decoding: 32 chars 'A'+nibble -> 16 bytes, the last
/// one is the suffix (service type).
pub fn netbios_name(encoded: &str) -> Option<(String, u8)> {
    let label = encoded.split('.').next()?.as_bytes();
    if label.len() != 32 {
        return None;
    }
    let mut raw = [0u8; 16];
    for (i, pair) in label.as_chunks::<2>().0.iter().enumerate() {
        let hi = pair[0].wrapping_sub(b'A');
        let lo = pair[1].wrapping_sub(b'A');
        if hi > 15 || lo > 15 {
            return None;
        }
        raw[i] = (hi << 4) | lo;
    }
    let name = text(&raw[..15], 15);
    Some((name.trim_end().to_string(), raw[15]))
}

/// NetBIOS name service summary (queries, registrations, responses).
pub fn nbns_summary(m: &Message) -> Option<String> {
    let q = m.qname.as_deref()?;
    let (name, suffix) = match netbios_name(q) {
        Some(x) => x,
        None => (q.to_string(), 0),
    };
    if name.is_empty() || name == "*" {
        return None;
    }
    let what = match (m.opcode, m.response) {
        (0, false) => "looking-for",
        (5, false) | (8, false) => "registers",
        (6, false) => "releases",
        (_, true) => "",
        _ => "nbns",
    };
    let addr = m.answers.iter().find_map(|a| match &a.data {
        RData::Addr(ip) => Some(mk::ip(&ip.to_string())),
        _ => None,
    });
    let name = mk::host(&name);
    let what = match what {
        "" | "nbns" => what.to_string(),
        w => mk::word(w),
    };
    Some(match (what.as_str(), addr) {
        ("", Some(a)) => format!("{name}<{suffix:02x}> › {a}"),
        ("", None) => format!("{name}<{suffix:02x}>"),
        (w, _) => format!("{w} {name}<{suffix:02x}>"),
    })
}

/// NBNS answers carry NB records (flags + IPv4) instead of A records.
pub fn parse_nbns(msg: &[u8]) -> Option<Message> {
    let mut m = parse(msg)?;
    // Re-decode NB answers: rdata = 2 bytes flags + 4 bytes address.
    let mut p = 12;
    let mut r = Rd::new(msg);
    r.skip(4)?;
    let qd = r.be16()?;
    let an = r.be16()?;
    for _ in 0..qd {
        let (_, np) = read_name(msg, p)?;
        p = np + 4;
    }
    m.answers.clear();
    for _ in 0..an.min(4) {
        let Some((name, np)) = read_name(msg, p) else {
            break;
        };
        let mut q = Rd::at(msg, np);
        let (Some(rtype), Some(_), Some(_), Some(rdata)) =
            (q.be16(), q.be16(), q.be32(), q.vec16())
        else {
            break;
        };
        p = q.pos;
        if rtype == T_NB && rdata.len() >= 6 {
            m.answers.push(Record {
                name,
                rtype,
                ttl: 0,
                data: RData::Addr(
                    std::net::Ipv4Addr::new(rdata[2], rdata[3], rdata[4], rdata[5]).into(),
                ),
            });
        }
    }
    // Registrations carry the address in the additional section.
    if m.answers.is_empty() && !m.response {
        let ar_start = p;
        if let Some((name, np)) = read_name(msg, ar_start) {
            let mut q = Rd::at(msg, np);
            if let (Some(T_NB), Some(_), Some(_), Some(rdata)) =
                (q.be16(), q.be16(), q.be32(), q.vec16())
                && rdata.len() >= 6
            {
                m.answers.push(Record {
                    name,
                    rtype: T_NB,
                    ttl: 0,
                    data: RData::Addr(
                        std::net::Ipv4Addr::new(rdata[2], rdata[3], rdata[4], rdata[5]).into(),
                    ),
                });
            }
        }
    }
    Some(m)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pktgen;

    #[test]
    fn query_and_response() {
        let q = pktgen::dns_query(7, "www.example.com", 1);
        let m = parse(&q).unwrap();
        assert!(!m.response);
        assert_eq!(
            crate::markup::plain(&summary(&m).unwrap()),
            "www.example.com A"
        );
        let r = pktgen::dns_response(7, "www.example.com", [192, 0, 2, 7]);
        let m = parse(&r).unwrap();
        assert_eq!(
            crate::markup::plain(&summary(&m).unwrap()),
            "www.example.com › 192.0.2.7"
        );
        let cn =
            pktgen::dns_response_cname(8, "cdn.example.net", "edge.example.org", [198, 51, 100, 9]);
        assert_eq!(
            crate::markup::plain(&summary(&parse(&cn).unwrap()).unwrap()),
            "cdn.example.net › edge.example.org › 198.51.100.9"
        );
        let nx = pktgen::dns_nxdomain(9, "nic.corp.test");
        assert_eq!(
            crate::markup::plain(&summary(&parse(&nx).unwrap()).unwrap()),
            "nic.corp.test NXDOMAIN"
        );
    }

    #[test]
    fn compression_loops_are_rejected() {
        // Header + a name that points to itself.
        let mut m = vec![0, 1, 0x81, 0x80, 0, 1, 0, 0, 0, 0, 0, 0];
        m.extend_from_slice(&[0xc0, 12, 0, 1, 0, 1]);
        assert!(parse(&m).is_none());
        // Forward pointer.
        let mut m = vec![0, 1, 0x01, 0, 0, 1, 0, 0, 0, 0, 0, 0];
        m.extend_from_slice(&[0xc0, 40, 0, 1, 0, 1]);
        assert!(parse(&m).is_none());
    }

    #[test]
    fn mdns_devices() {
        let r = pktgen::mdns_announce(
            "Living Room TV",
            "_googlecast._tcp.local",
            "tv-livingroom.local",
            [192, 168, 1, 31],
        );
        let m = parse(&r).unwrap();
        let names: Vec<String> = mdns_names(&m)
            .iter()
            .map(|n| crate::markup::plain(n))
            .collect();
        assert_eq!(names[0], "Living Room TV (googlecast)");
        assert!(
            names.iter().any(|n| n == "tv-livingroom › 192.168.1.31"),
            "{names:?}"
        );
        let q = pktgen::dns_query(0, "_ipp._tcp.local", T_PTR);
        assert_eq!(
            mdns_names(&parse(&q).unwrap())
                .iter()
                .map(|n| crate::markup::plain(n))
                .collect::<Vec<_>>(),
            ["looking-for _ipp._tcp"]
        );
    }

    #[test]
    fn netbios() {
        let q = pktgen::nbns_query("PRINTER-2F", 0x20);
        let m = parse_nbns(&q).unwrap();
        assert_eq!(
            crate::markup::plain(&nbns_summary(&m).unwrap()),
            "looking-for PRINTER-2F<20>"
        );
        let reg = pktgen::nbns_register("NOTEBOOK7", 0x00, [192, 168, 1, 23]);
        let m = parse_nbns(&reg).unwrap();
        assert_eq!(
            crate::markup::plain(&nbns_summary(&m).unwrap()),
            "registers NOTEBOOK7<00>"
        );
        assert_eq!(
            netbios_name("FHEPFCELEHFCEPFFFACACACACACACAAA").unwrap(),
            ("WORKGROUP".to_string(), 0x00)
        );
    }
}
