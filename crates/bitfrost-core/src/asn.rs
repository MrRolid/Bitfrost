//! Offline IP-to-ASN lookup (Topology map: the Internet side grouped by
//! provider / organization).
//!
//! The table is a dated snapshot of DB-IP's "IP to ASN Lite" database
//! (<https://db-ip.com>, CC BY 4.0: "IP Geolocation by DB-IP"), converted
//! by `tools/asn/build.py` into `assets/asn/asn.bin` and compiled in. It is
//! decoded once, on the first lookup (blocking, so the same input always
//! gives the same answer). An address outside every range – private,
//! documentation, unannounced – has no AS: the caller shows it as
//! "unknown", never a guess.

use std::io::Read;
use std::sync::OnceLock;

static RAW: &[u8] = include_bytes!("../../../assets/asn/asn.bin");

/// Attribution required by the licence (legend, README, THIRD_PARTY_LICENSES).
pub const ATTRIBUTION: &str = "IP to ASN data: DB-IP.com (CC BY 4.0)";

/// An autonomous system.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct As {
    pub asn: u32,
    pub name: &'static str,
    /// From the fictional demo table (`demo_lookup`), not the snapshot.
    pub demo: bool,
}

struct Table {
    date: String,
    names: Vec<(u32, &'static str)>,
    v4: Vec<(u32, u32, u32)>,
    v6: Vec<(u128, u128, u32)>,
}

static TABLE: OnceLock<Table> = OnceLock::new();

struct Rd<'a>(&'a [u8]);

impl Rd<'_> {
    fn varint(&mut self) -> Option<u128> {
        let mut v: u128 = 0;
        let mut shift = 0;
        loop {
            let (&b, rest) = self.0.split_first()?;
            self.0 = rest;
            if shift >= 128 {
                return None;
            }
            v |= ((b & 0x7f) as u128) << shift;
            if b & 0x80 == 0 {
                return Some(v);
            }
            shift += 7;
        }
    }

    fn text(&mut self) -> Option<String> {
        let n = self.varint()? as usize;
        let b = self.0.get(..n)?;
        self.0 = &self.0[n..];
        Some(String::from_utf8_lossy(b).into_owned())
    }
}

fn decode(raw: &[u8]) -> Option<Table> {
    let mut buf = Vec::new();
    flate2::read::ZlibDecoder::new(raw)
        .read_to_end(&mut buf)
        .ok()?;
    let mut r = Rd(buf.strip_prefix(b"BFASN1\n")?);
    let date = r.text()?;
    let n = r.varint()? as usize;
    let mut names = Vec::with_capacity(n);
    for _ in 0..n {
        let asn = r.varint()? as u32;
        // Leaked once for the process: the names live as long as the table.
        let name: &'static str = Box::leak(r.text()?.into_boxed_str());
        names.push((asn, name));
    }
    let mut ranges = |max: u128| -> Option<Vec<(u128, u128, u32)>> {
        let n = r.varint()? as usize;
        let mut v = Vec::with_capacity(n);
        let mut prev: Option<u128> = None;
        for _ in 0..n {
            let gap = r.varint()?;
            let len = r.varint()?;
            let idx = r.varint()? as u32;
            let start = match prev {
                None => gap,
                Some(p) => p.checked_add(1)?.checked_add(gap)?,
            };
            let end = start.checked_add(len)?;
            if end > max || idx as usize >= names.len() {
                return None;
            }
            v.push((start, end, idx));
            prev = Some(end);
        }
        Some(v)
    };
    let v4 = ranges(u32::MAX as u128)?
        .into_iter()
        .map(|(a, b, i)| (a as u32, b as u32, i))
        .collect();
    let v6 = ranges(u128::MAX)?;
    Some(Table {
        date,
        names,
        v4,
        v6,
    })
}

fn table() -> &'static Table {
    TABLE.get_or_init(|| {
        decode(RAW).unwrap_or(Table {
            date: String::new(),
            names: Vec::new(),
            v4: Vec::new(),
            v6: Vec::new(),
        })
    })
}

fn find<T: Ord + Copy>(v: &[(T, T, u32)], x: T) -> Option<u32> {
    let i = v.partition_point(|r| r.0 <= x).checked_sub(1)?;
    let r = v[i];
    (x <= r.1).then_some(r.2)
}

/// The AS an address belongs to (v4 in the first four bytes).
pub fn lookup(ip: &[u8; 16], v6: bool) -> Option<As> {
    let t = table();
    let idx = if v6 {
        find(&t.v6, u128::from_be_bytes(*ip))?
    } else {
        find(&t.v4, u32::from_be_bytes([ip[0], ip[1], ip[2], ip[3]]))?
    };
    let (asn, name) = *t.names.get(idx as usize)?;
    Some(As {
        asn,
        name,
        demo: false,
    })
}

/// Fictional providers for the documentation ranges the demo profiles use
/// (192.0.2.0/24, 198.51.100.0/24, 203.0.113.0/24, 2001:db8::/32), so the
/// demo can show the provider grouping. The AS numbers are from the range
/// reserved for documentation (RFC 5398) and the names are invented. Used
/// only with the demo source and always marked as demo data; real captures
/// use only the snapshot (`lookup`).
pub const DEMO_PROVIDERS: [(u32, &str); 11] = [
    (64500, "Larkspur Cloud"),
    (64501, "Velvetwire CDN"),
    (64502, "Harborlight Hosting"),
    (64503, "Meadowlink Telecom"),
    (64504, "Tidepool Cloud"),
    (64505, "Quillfeather CDN"),
    (64506, "Saltmarsh Broadband"),
    (64507, "Cobaltpeak Video"),
    (64508, "Fernhollow Games Net"),
    (64509, "Granitebay Relay"),
    (64510, "Ashgrove Mail"),
];

/// IPv4 blocks of the demo table: (first three octets, first and last
/// fourth octet, index into [`DEMO_PROVIDERS`]).
const DEMO_V4: [([u8; 3], u8, u8, usize); 10] = [
    ([192, 0, 2], 0, 63, 0),
    ([192, 0, 2], 64, 127, 1),
    ([192, 0, 2], 128, 255, 2),
    ([198, 51, 100], 0, 63, 3),
    ([198, 51, 100], 64, 127, 4),
    ([198, 51, 100], 128, 191, 5),
    ([198, 51, 100], 192, 255, 6),
    ([203, 0, 113], 0, 63, 7),
    ([203, 0, 113], 64, 127, 8),
    ([203, 0, 113], 128, 255, 9),
];

/// The fictional demo provider of a documentation address (None outside
/// the documentation ranges).
pub fn demo_lookup(ip: &[u8; 16], v6: bool) -> Option<As> {
    let idx = if v6 {
        if ip[..4] != [0x20, 0x01, 0x0d, 0xb8] {
            return None;
        }
        // 2001:db8:XXXX:: – the third group picks one of four providers.
        [0, 3, 7, 10][(u16::from_be_bytes([ip[4], ip[5]]) % 4) as usize]
    } else {
        DEMO_V4
            .iter()
            .find(|(p, a, b, _)| ip[..3] == p[..] && (*a..=*b).contains(&ip[3]))?
            .3
    };
    let (asn, name) = DEMO_PROVIDERS[idx];
    Some(As {
        asn,
        name,
        demo: true,
    })
}

/// Month of the snapshot ("2026-12"), empty if the table failed to load.
pub fn snapshot_date() -> &'static str {
    &table().date
}

/// (AS count, v4 ranges, v6 ranges) of the snapshot (diag, tests).
pub fn size() -> (usize, usize, usize) {
    let t = table();
    (t.names.len(), t.v4.len(), t.v6.len())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn v4(a: [u8; 4]) -> [u8; 16] {
        let mut b = [0u8; 16];
        b[..4].copy_from_slice(&a);
        b
    }

    #[test]
    fn snapshot_loads_and_answers() {
        let (n, r4, r6) = size();
        assert!(n > 50_000 && r4 > 100_000 && r6 > 10_000, "{n} {r4} {r6}");
        assert!(snapshot_date().starts_with("20"));
        // Well-known anycast resolvers (public, stable allocations).
        assert_eq!(lookup(&v4([1, 1, 1, 1]), false).map(|a| a.asn), Some(13335));
        assert_eq!(lookup(&v4([8, 8, 8, 8]), false).map(|a| a.asn), Some(15169));
        let g6: std::net::Ipv6Addr = "2001:4860:4860::8888".parse().unwrap();
        assert_eq!(lookup(&g6.octets(), true).map(|a| a.asn), Some(15169));
        // Private and documentation ranges have no AS: unknown.
        for a in [
            [192, 168, 1, 1],
            [10, 0, 0, 1],
            [192, 0, 2, 7],
            [203, 0, 113, 5],
        ] {
            assert_eq!(lookup(&v4(a), false), None, "{a:?}");
        }
        let d6: std::net::Ipv6Addr = "2001:db8::1".parse().unwrap();
        assert_eq!(lookup(&d6.octets(), true), None);
    }

    #[test]
    fn demo_table_covers_only_documentation_ranges() {
        let a = demo_lookup(&v4([198, 51, 100, 150]), false).unwrap();
        assert!(a.demo && (64496..=64511).contains(&a.asn));
        assert_eq!(demo_lookup(&v4([192, 0, 2, 0]), false).unwrap().asn, 64500);
        assert_eq!(
            demo_lookup(&v4([203, 0, 113, 255]), false).unwrap().asn,
            64509
        );
        let d6: std::net::Ipv6Addr = "2001:db8:99::319".parse().unwrap();
        assert!(demo_lookup(&d6.octets(), true).is_some());
        // Real and private addresses: never a demo provider.
        for a in [[1, 1, 1, 1], [8, 8, 8, 8], [192, 168, 1, 1], [192, 0, 3, 1]] {
            assert_eq!(demo_lookup(&v4(a), false), None, "{a:?}");
        }
        let g6: std::net::Ipv6Addr = "2001:4860:4860::8888".parse().unwrap();
        assert_eq!(demo_lookup(&g6.octets(), true), None);
        // And the real snapshot never answers with demo data.
        assert!(!lookup(&v4([1, 1, 1, 1]), false).unwrap().demo);
        // Every documentation /24 has more than one provider.
        let n: std::collections::BTreeSet<u32> = (0..=255u8)
            .filter_map(|i| demo_lookup(&v4([198, 51, 100, i]), false))
            .map(|a| a.asn)
            .collect();
        assert!(n.len() >= 3);
    }

    #[test]
    fn decoder_rejects_garbage() {
        assert!(decode(b"not zlib").is_none());
    }

    #[test]
    fn range_search_edges() {
        let v = [(10u32, 20, 0), (30, 30, 1)];
        assert_eq!(find(&v, 9), None);
        assert_eq!(find(&v, 10), Some(0));
        assert_eq!(find(&v, 20), Some(0));
        assert_eq!(find(&v, 21), None);
        assert_eq!(find(&v, 30), Some(1));
        assert_eq!(find(&v, 31), None);
    }
}
