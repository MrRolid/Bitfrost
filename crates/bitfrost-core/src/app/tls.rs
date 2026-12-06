//! TLS handshake parsing (SPEC 2.2): ClientHello (SNI, ALPN, offered
//! versions, signature algorithms, key share groups, ECH) and ServerHello
//! (selected version), JA4 client fingerprint (FoxIO JA4 spec), and the
//! record-layer reassembly needed when a large ClientHello (post-quantum
//! key shares, ~1.5-2 kB) spans several TCP segments.

use sha2::{Digest, Sha256};

use super::rd::{Rd, text};

pub const EXT_SNI: u16 = 0x0000;
pub const EXT_SIG_ALGS: u16 = 0x000d;
pub const EXT_ALPN: u16 = 0x0010;
pub const EXT_SUPPORTED_VERSIONS: u16 = 0x002b;
pub const EXT_KEY_SHARE: u16 = 0x0033;
pub const EXT_ECH: u16 = 0xfe0d;
/// X25519MLKEM768 hybrid post-quantum key exchange.
pub const GROUP_X25519_MLKEM768: u16 = 0x11ec;

/// Largest handshake message we are willing to buffer.
pub const MAX_HELLO: usize = 16 * 1024;

pub fn is_grease(v: u16) -> bool {
    (v & 0x0f0f) == 0x0a0a && (v >> 8) == (v & 0xff)
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ClientHello {
    pub legacy_version: u16,
    pub ciphers: Vec<u16>,
    /// Extension types in wire order.
    pub extensions: Vec<u16>,
    pub sni: Option<String>,
    pub alpn: Vec<String>,
    /// Raw first ALPN value (JA4 uses its bytes).
    pub alpn_first: Vec<u8>,
    pub versions: Vec<u16>,
    pub sig_algs: Vec<u16>,
    pub key_share_groups: Vec<u16>,
    pub ech: bool,
}

impl ClientHello {
    /// Highest offered version (supported_versions, else legacy).
    pub fn max_version(&self) -> u16 {
        self.versions
            .iter()
            .copied()
            .filter(|v| !is_grease(*v))
            .max()
            .unwrap_or(self.legacy_version)
    }

    pub fn post_quantum(&self) -> bool {
        self.key_share_groups.contains(&GROUP_X25519_MLKEM768)
            || self.key_share_groups.contains(&0x6399)
    }
}

pub fn version_name(v: u16) -> &'static str {
    match v {
        0x0304 => "TLS1.3",
        0x0303 => "TLS1.2",
        0x0302 => "TLS1.1",
        0x0301 => "TLS1.0",
        0x0300 => "SSL3",
        _ => "TLS?",
    }
}

/// Parse a ClientHello handshake message (starting with type 0x01).
/// Truncated input yields what could be read (`None` only if not a
/// ClientHello at all).
pub fn parse_client_hello(msg: &[u8]) -> Option<ClientHello> {
    let mut r = Rd::new(msg);
    if r.u8()? != 1 {
        return None;
    }
    let _len = r.be24()?;
    let mut ch = ClientHello {
        legacy_version: r.be16()?,
        ..Default::default()
    };
    r.skip(32)?;
    r.vec8()?; // session id
    let suites = r.vec16()?;
    for c in suites.as_chunks::<2>().0 {
        ch.ciphers.push(u16::from_be_bytes(*c));
    }
    if r.vec8().is_none() {
        return Some(ch);
    }
    let Some(exts_len) = r.be16() else {
        return Some(ch);
    };
    // Read as far as the data goes (the tail may be cut by the snaplen).
    let end = (r.pos + exts_len as usize).min(msg.len());
    let mut e = Rd::new(&msg[..end]);
    e.pos = r.pos;
    while e.remaining() >= 4 {
        let ty = e.be16()?;
        let len = e.be16()? as usize;
        ch.extensions.push(ty);
        let Some(body) = e.bytes(len) else { break };
        parse_extension(&mut ch, ty, body);
    }
    Some(ch)
}

fn parse_extension(ch: &mut ClientHello, ty: u16, body: &[u8]) {
    let mut b = Rd::new(body);
    match ty {
        EXT_SNI => {
            if let Some(list) = b.vec16() {
                let mut l = Rd::new(list);
                while let (Some(kind), Some(name)) = (l.u8(), l.vec16()) {
                    if kind == 0 && !name.is_empty() {
                        ch.sni = Some(text(name, 253));
                        break;
                    }
                }
            }
        }
        EXT_ALPN => {
            if let Some(list) = b.vec16() {
                let mut l = Rd::new(list);
                while let Some(p) = l.vec8() {
                    if ch.alpn_first.is_empty() && !p.is_empty() {
                        ch.alpn_first = p.to_vec();
                    }
                    if ch.alpn.len() < 8 {
                        ch.alpn.push(text(p, 32));
                    }
                }
            }
        }
        EXT_SUPPORTED_VERSIONS => {
            if let Some(list) = b.vec8() {
                ch.versions = list
                    .as_chunks::<2>()
                    .0
                    .iter()
                    .map(|c| u16::from_be_bytes(*c))
                    .collect();
            }
        }
        EXT_SIG_ALGS => {
            if let Some(list) = b.vec16() {
                ch.sig_algs = list
                    .as_chunks::<2>()
                    .0
                    .iter()
                    .map(|c| u16::from_be_bytes(*c))
                    .collect();
            }
        }
        EXT_KEY_SHARE => {
            if let Some(list) = b.vec16() {
                let mut l = Rd::new(list);
                while let (Some(g), Some(_)) = (l.be16(), l.vec16()) {
                    ch.key_share_groups.push(g);
                }
            }
        }
        EXT_ECH => ch.ech = true,
        _ => {}
    }
}

/// ServerHello: the selected version (supported_versions or legacy).
pub fn parse_server_hello(msg: &[u8]) -> Option<u16> {
    let mut r = Rd::new(msg);
    if r.u8()? != 2 {
        return None;
    }
    r.be24()?;
    let legacy = r.be16()?;
    r.skip(32)?;
    r.vec8()?;
    r.be16()?; // cipher
    r.u8()?; // compression
    let Some(exts) = r.vec16() else {
        return Some(legacy);
    };
    let mut e = Rd::new(exts);
    while let (Some(ty), Some(body)) = (e.be16(), e.vec16()) {
        if ty == EXT_SUPPORTED_VERSIONS && body.len() == 2 {
            return Some(u16::from_be_bytes([body[0], body[1]]));
        }
    }
    Some(legacy)
}

fn ja4_version(v: u16) -> &'static str {
    match v {
        0x0304 => "13",
        0x0303 => "12",
        0x0302 => "11",
        0x0301 => "10",
        0x0300 => "s3",
        0x0002 => "s2",
        0xfeff => "d1",
        0xfefd => "d2",
        0xfefc => "d3",
        _ => "00",
    }
}

fn hash12(s: &str) -> String {
    use std::fmt::Write;
    if s.is_empty() {
        return "000000000000".into();
    }
    let d = Sha256::digest(s.as_bytes());
    let mut out = String::with_capacity(12);
    for b in &d[..6] {
        let _ = write!(out, "{b:02x}");
    }
    out
}

fn hexlist_into(out: &mut String, v: &[u16]) {
    use std::fmt::Write;
    for (i, x) in v.iter().enumerate() {
        if i > 0 {
            out.push(',');
        }
        let _ = write!(out, "{x:04x}");
    }
}

fn hexlist(v: &[u16]) -> String {
    let mut s = String::with_capacity(v.len() * 5);
    hexlist_into(&mut s, v);
    s
}

/// JA4 fingerprint; `quic` selects the 'q' transport marker.
pub fn ja4(ch: &ClientHello, quic: bool) -> String {
    let ciphers: Vec<u16> = ch
        .ciphers
        .iter()
        .copied()
        .filter(|c| !is_grease(*c))
        .collect();
    let exts: Vec<u16> = ch
        .extensions
        .iter()
        .copied()
        .filter(|e| !is_grease(*e))
        .collect();
    let alpn = match ch.alpn_first.as_slice() {
        [] => "00".to_string(),
        a => {
            let (f, l) = (a[0], a[a.len() - 1]);
            if f.is_ascii_alphanumeric() && l.is_ascii_alphanumeric() {
                format!("{}{}", f as char, l as char)
            } else {
                let fh = format!("{f:02x}");
                let lh = format!("{l:02x}");
                format!("{}{}", &fh[..1], &lh[1..])
            }
        }
    };
    let a = format!(
        "{}{}{}{:02}{:02}{}",
        if quic { 'q' } else { 't' },
        ja4_version(ch.max_version()),
        if ch.sni.is_some() { 'd' } else { 'i' },
        ciphers.len().min(99),
        exts.len().min(99),
        alpn
    );
    let mut sc = ciphers.clone();
    sc.sort_unstable();
    let mut se: Vec<u16> = exts
        .into_iter()
        .filter(|e| *e != EXT_SNI && *e != EXT_ALPN)
        .collect();
    se.sort_unstable();
    let sigs: Vec<u16> = ch
        .sig_algs
        .iter()
        .copied()
        .filter(|s| !is_grease(*s))
        .collect();
    let mut c_in = String::with_capacity((se.len() + sigs.len()) * 5 + 1);
    if !se.is_empty() {
        hexlist_into(&mut c_in, &se);
        if !sigs.is_empty() {
            c_in.push('_');
            hexlist_into(&mut c_in, &sigs);
        }
    }
    format!("{a}_{}_{}", hash12(&hexlist(&sc)), hash12(&c_in))
}

/// Ticker line: "github.com · h2 · TLS1.3 · PQ · ECH".
pub fn summary(ch: &ClientHello) -> String {
    let mut s = ch.sni.as_deref().map_or_else(
        || format!("({})", crate::markup::word("no-sni")),
        crate::markup::name,
    );
    if let Some(a) = ch.alpn.first() {
        s.push_str(" · ");
        s.push_str(a);
    }
    s.push_str(" · ");
    s.push_str(version_name(ch.max_version()));
    if ch.post_quantum() {
        s.push_str(" · PQ");
    }
    if ch.ech {
        s.push_str(" · ECH");
    }
    s
}

/// Collects TLS handshake bytes from consecutive records of one direction
/// until the first handshake message is complete.
#[derive(Clone, Debug, Default)]
pub struct HelloBuf {
    /// Handshake-layer bytes (record headers stripped).
    pub hs: Vec<u8>,
    /// Bytes of the current record still to come (spanning segments).
    rec_left: usize,
    /// Expected TCP sequence number of the next segment.
    next_seq: Option<u32>,
    pub done: bool,
    /// A gap (snaplen cut or lost segment) made completion impossible.
    pub broken: bool,
}

impl HelloBuf {
    /// Feed one TCP segment payload. `captured` may be shorter than the
    /// segment (`seg_len`) when the snaplen cut it. Returns true when the
    /// first handshake message is complete.
    pub fn push(&mut self, seq: u32, captured: &[u8], seg_len: usize) -> bool {
        if self.done || self.broken {
            return self.done;
        }
        if let Some(n) = self.next_seq
            && n != seq
        {
            // Retransmission of what we have: ignore; otherwise a gap.
            if seq.wrapping_sub(n) > u32::MAX / 2 {
                return false;
            }
            self.broken = true;
            return false;
        }
        self.next_seq = Some(seq.wrapping_add(seg_len as u32));
        let mut d = captured;
        while !d.is_empty() && !self.complete() {
            if self.rec_left == 0 {
                if d.len() < 5 || d[0] != 0x16 || d[1] != 0x03 {
                    self.broken = self.hs.is_empty() || self.broken;
                    break;
                }
                self.rec_left = u16::from_be_bytes([d[3], d[4]]) as usize;
                d = &d[5..];
                continue;
            }
            let n = self.rec_left.min(d.len());
            if self.hs.len() + n > MAX_HELLO {
                self.broken = true;
                return false;
            }
            self.hs.extend_from_slice(&d[..n]);
            self.rec_left -= n;
            d = &d[n..];
        }
        if captured.len() < seg_len {
            // Snaplen cut: later bytes of this segment are missing.
            if !self.complete() {
                self.broken = true;
            }
        }
        self.done = self.complete();
        self.done
    }

    pub fn complete(&self) -> bool {
        self.hs.len() >= 4 && {
            let need = u32::from_be_bytes([0, self.hs[1], self.hs[2], self.hs[3]]) as usize + 4;
            self.hs.len() >= need
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Rng;
    use crate::pktgen::{self, HelloSpec};

    #[test]
    fn grease() {
        assert!(is_grease(0x0a0a) && is_grease(0xfafa));
        assert!(!is_grease(0x0a1a) && !is_grease(0x1301));
    }

    /// The worked example from the JA4 specification (FoxIO README):
    /// t13d1516h2_8daaf6152771_e5627efa2ab1.
    #[test]
    fn ja4_reference_vector() {
        let spec = HelloSpec {
            sni: Some("example.com".into()),
            alpn: vec!["h2".into(), "http/1.1".into()],
            ciphers: vec![
                0x1a1a, 0x1301, 0x1302, 0x1303, 0xc02b, 0xc02f, 0xc02c, 0xc030, 0xcca9, 0xcca8,
                0xc013, 0xc014, 0x009c, 0x009d, 0x002f, 0x0035,
            ],
            extensions: vec![
                0x2a2a, 0x0000, 0x0017, 0xff01, 0x000a, 0x000b, 0x0023, 0x0010, 0x0005, 0x000d,
                0x0012, 0x0033, 0x002d, 0x002b, 0x001b, 0x4469, 0x0015,
            ],
            sig_algs: vec![
                0x0403, 0x0804, 0x0401, 0x0503, 0x0805, 0x0501, 0x0806, 0x0601,
            ],
            versions: vec![0x3a3a, 0x0304, 0x0303],
            key_share: vec![(0x001d, 32)],
            ..Default::default()
        };
        let msg = pktgen::client_hello_msg(&spec, &mut Rng::new(1));
        let ch = parse_client_hello(&msg).unwrap();
        assert_eq!(ch.sni.as_deref(), Some("example.com"));
        assert_eq!(ch.alpn, ["h2", "http/1.1"]);
        assert_eq!(ja4(&ch, false), "t13d1516h2_8daaf6152771_e5627efa2ab1");
        assert_eq!(ja4(&ch, true), "q13d1516h2_8daaf6152771_e5627efa2ab1");
    }

    #[test]
    fn ja4_edge_cases() {
        let spec = HelloSpec {
            sni: None,
            alpn: vec![],
            ciphers: vec![0x1301],
            extensions: vec![],
            versions: vec![],
            ..Default::default()
        };
        let ch = parse_client_hello(&pktgen::client_hello_msg(&spec, &mut Rng::new(2))).unwrap();
        assert_eq!(
            ja4(&ch, false),
            format!("t12i010000_{}_000000000000", hash12("1301"))
        );
        let mut ch2 = ch.clone();
        ch2.alpn_first = vec![0xab, b'x', 0x2c];
        assert_eq!(&ja4(&ch2, false)[8..10], "ac");
    }

    #[test]
    fn post_quantum_hello_split_over_two_segments() {
        let mut rng = Rng::new(3);
        let spec = HelloSpec::chrome_like("intranet.corp.test", true);
        let rec = pktgen::tls_record(&pktgen::client_hello_msg(&spec, &mut rng));
        assert!(rec.len() > 1500, "PQ hello is {} B", rec.len());
        let (a, b) = rec.split_at(1448);
        // SNI sits after the big key share: not in the first segment.
        let partial = parse_client_hello(&a[5..]).unwrap();
        assert!(partial.sni.is_none());
        let mut buf = HelloBuf::default();
        assert!(!buf.push(1000, a, a.len()));
        assert!(buf.push(1000 + a.len() as u32, b, b.len()));
        let ch = parse_client_hello(&buf.hs).unwrap();
        assert_eq!(ch.sni.as_deref(), Some("intranet.corp.test"));
        assert!(ch.post_quantum());
        assert!(ch.ech);
        assert_eq!(
            crate::markup::plain(&summary(&ch)),
            "intranet.corp.test · h2 · TLS1.3 · PQ · ECH"
        );
    }

    #[test]
    fn hello_buffer_detects_gaps() {
        let mut rng = Rng::new(4);
        let rec = pktgen::tls_record(&pktgen::client_hello_msg(
            &HelloSpec::chrome_like("a.example", true),
            &mut rng,
        ));
        let (a, b) = rec.split_at(1448);
        // Second segment arrives with a gap.
        let mut buf = HelloBuf::default();
        buf.push(5, a, a.len());
        assert!(!buf.push(5 + a.len() as u32 + 100, b, b.len()));
        assert!(buf.broken);
        // Snaplen cut the first segment: cannot complete.
        let mut buf = HelloBuf::default();
        assert!(!buf.push(5, &a[..512], a.len()));
        assert!(buf.broken);
        // Retransmission of the first segment is ignored.
        let mut buf = HelloBuf::default();
        buf.push(5, a, a.len());
        buf.push(5, a, a.len());
        assert!(buf.push(5 + a.len() as u32, b, b.len()));
    }

    #[test]
    fn server_hello_version() {
        let sh = pktgen::server_hello_msg(0x0304, &mut Rng::new(5));
        assert_eq!(parse_server_hello(&sh), Some(0x0304));
    }
}
