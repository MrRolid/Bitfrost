//! QUIC Initial packets (SPEC 2.2): the keys are derived from the client's
//! Destination Connection ID (RFC 9001 5.2, RFC 9369 3.3.1 for v2), so the
//! CRYPTO frames - and the TLS ClientHello inside them - can be read
//! passively. A large ClientHello is split over several Initial packets
//! (and over several CRYPTO frames, possibly out of order); `CryptoBuf`
//! reassembles it by offset.

use aes::Aes128;
use aes::cipher::{BlockEncrypt, KeyInit, generic_array::GenericArray};
use aes_gcm::aead::AeadInPlace;
use aes_gcm::{Aes128Gcm, Nonce, Tag};
use hkdf::Hkdf;
use sha2::Sha256;

use super::rd::Rd;
use super::tls::MAX_HELLO;

pub const V1: u32 = 0x0000_0001;
pub const V2: u32 = 0x6b33_43cf;
const SALT_V1: [u8; 20] = [
    0x38, 0x76, 0x2c, 0xf7, 0xf5, 0x59, 0x34, 0xb3, 0x4d, 0x17, 0x9a, 0xe6, 0xa4, 0xc8, 0x0c, 0xad,
    0xcc, 0xbb, 0x7f, 0x0a,
];
const SALT_V2: [u8; 20] = [
    0x0d, 0xed, 0xe3, 0xde, 0xf7, 0x00, 0xa6, 0xdb, 0x81, 0x93, 0x81, 0xbe, 0x6e, 0x26, 0x9d, 0xcb,
    0xf9, 0xbd, 0x2e, 0xd9,
];
/// Largest datagram we decrypt.
pub const MAX_PACKET: usize = 2048;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Keys {
    pub key: [u8; 16],
    pub iv: [u8; 12],
    pub hp: [u8; 16],
}

fn expand_label(secret: &[u8], label: &str, out: &mut [u8]) -> Option<()> {
    let hk = Hkdf::<Sha256>::from_prk(secret).ok()?;
    let full = format!("tls13 {label}");
    let mut info = Vec::with_capacity(4 + full.len());
    info.extend_from_slice(&(out.len() as u16).to_be_bytes());
    info.push(full.len() as u8);
    info.extend_from_slice(full.as_bytes());
    info.push(0);
    hk.expand(&info, out).ok()
}

pub fn supported(version: u32) -> bool {
    version == V1 || version == V2
}

/// Initial packet protection keys for one direction.
pub fn initial_keys(version: u32, dcid: &[u8], client: bool) -> Option<Keys> {
    let (salt, pre) = match version {
        V1 => (&SALT_V1, "quic"),
        V2 => (&SALT_V2, "quicv2"),
        _ => return None,
    };
    let (prk, _) = Hkdf::<Sha256>::extract(Some(salt), dcid);
    let mut secret = [0u8; 32];
    expand_label(
        &prk,
        if client { "client in" } else { "server in" },
        &mut secret,
    )?;
    let mut k = Keys {
        key: [0; 16],
        iv: [0; 12],
        hp: [0; 16],
    };
    expand_label(&secret, &format!("{pre} key"), &mut k.key)?;
    expand_label(&secret, &format!("{pre} iv"), &mut k.iv)?;
    expand_label(&secret, &format!("{pre} hp"), &mut k.hp)?;
    Some(k)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LongHeader<'a> {
    pub version: u32,
    pub dcid: &'a [u8],
    pub scid: &'a [u8],
    pub initial: bool,
    /// Offset of the (protected) packet number.
    pub pn_offset: usize,
    /// End of this packet inside the datagram.
    pub end: usize,
}

/// Parse a long header packet at the start of `d`.
pub fn parse_long(d: &[u8]) -> Option<LongHeader<'_>> {
    let mut r = Rd::new(d);
    let first = r.u8()?;
    if first & 0x80 == 0 {
        return None;
    }
    let version = r.be32()?;
    if version == 0 {
        return None; // version negotiation
    }
    let dcid = r.vec8()?;
    let scid = r.vec8()?;
    if dcid.len() > 20 || scid.len() > 20 {
        return None;
    }
    let ty = (first >> 4) & 3;
    let (initial, retry) = match version {
        V2 => (ty == 1, ty == 0),
        _ => (ty == 0, ty == 3),
    };
    if retry {
        return Some(LongHeader {
            version,
            dcid,
            scid,
            initial: false,
            pn_offset: d.len(),
            end: d.len(),
        });
    }
    if initial {
        let tl = r.varint()? as usize;
        r.skip(tl)?;
    }
    let len = r.varint()? as usize;
    let pn_offset = r.pos;
    Some(LongHeader {
        version,
        dcid,
        scid,
        initial,
        pn_offset,
        end: pn_offset.checked_add(len)?,
    })
}

fn hp_mask(hp: &[u8; 16], sample: &[u8]) -> [u8; 16] {
    let c = Aes128::new(GenericArray::from_slice(hp));
    let mut b = GenericArray::clone_from_slice(sample);
    c.encrypt_block(&mut b);
    b.into()
}

/// Remove header and payload protection of the Initial at the start of
/// `pkt`, using keys derived from `key_dcid`. The plaintext frames are left
/// in `scratch`; returns (frames, packet end within `pkt`).
pub fn decrypt_initial<'s>(
    pkt: &[u8],
    key_dcid: &[u8],
    client: bool,
    scratch: &'s mut [u8; MAX_PACKET],
) -> Option<(&'s [u8], usize)> {
    let h = parse_long(pkt)?;
    let keys = initial_keys(h.version, key_dcid, client)?;
    decrypt_initial_with(pkt, &keys, scratch)
}

/// [`decrypt_initial`] with keys derived beforehand (they depend only on
/// the version and the client's first DCID, so a flow derives them once).
pub fn decrypt_initial_with<'s>(
    pkt: &[u8],
    keys: &Keys,
    scratch: &'s mut [u8; MAX_PACKET],
) -> Option<(&'s [u8], usize)> {
    let h = parse_long(pkt)?;
    if !h.initial || h.end > pkt.len() || h.end > MAX_PACKET || h.pn_offset + 4 + 16 > h.end {
        return None;
    }
    let buf = &mut scratch[..h.end];
    buf.copy_from_slice(&pkt[..h.end]);
    let mask = hp_mask(&keys.hp, &buf[h.pn_offset + 4..h.pn_offset + 20]);
    buf[0] ^= mask[0] & 0x0f;
    let pn_len = (buf[0] & 3) as usize + 1;
    let mut pn = 0u64;
    for i in 0..pn_len {
        buf[h.pn_offset + i] ^= mask[1 + i];
        pn = (pn << 8) | buf[h.pn_offset + i] as u64;
    }
    let mut nonce = keys.iv;
    for (i, b) in pn.to_be_bytes().iter().enumerate() {
        nonce[4 + i] ^= b;
    }
    let hdr_end = h.pn_offset + pn_len;
    if h.end < hdr_end + 16 {
        return None;
    }
    let (aad, rest) = buf.split_at_mut(hdr_end);
    let (ct, tag) = rest.split_at_mut(rest.len() - 16);
    let aead = Aes128Gcm::new(GenericArray::from_slice(&keys.key));
    aead.decrypt_in_place_detached(Nonce::from_slice(&nonce), aad, ct, Tag::from_slice(tag))
        .ok()?;
    let len = ct.len();
    Some((&scratch[hdr_end..hdr_end + len], h.end))
}

/// Build a protected Initial packet (fixtures and tests).
pub fn seal_initial(
    version: u32,
    dcid: &[u8],
    scid: &[u8],
    client: bool,
    pn: u32,
    frames: &[u8],
    min_len: usize,
) -> Vec<u8> {
    let keys = initial_keys(version, dcid, client).expect("supported version");
    let ty = if version == V2 { 1u8 } else { 0 };
    let first = 0xc0 | (ty << 4) | 0x03; // 4-byte packet number
    let mut hdr = vec![first];
    hdr.extend_from_slice(&version.to_be_bytes());
    hdr.push(dcid.len() as u8);
    hdr.extend_from_slice(dcid);
    hdr.push(scid.len() as u8);
    hdr.extend_from_slice(scid);
    hdr.push(0); // token length
    // Pad the plaintext so the whole packet reaches min_len.
    let mut plain = frames.to_vec();
    let fixed = hdr.len() + 2 + 4 + 16;
    if fixed + plain.len() < min_len {
        plain.resize(min_len - fixed, 0);
    }
    let len = (4 + plain.len() + 16) as u16;
    hdr.extend_from_slice(&(0x4000 | len).to_be_bytes());
    let pn_offset = hdr.len();
    hdr.extend_from_slice(&pn.to_be_bytes());
    let mut nonce = keys.iv;
    for (i, b) in (pn as u64).to_be_bytes().iter().enumerate() {
        nonce[4 + i] ^= b;
    }
    let aead = Aes128Gcm::new(GenericArray::from_slice(&keys.key));
    let tag = aead
        .encrypt_in_place_detached(Nonce::from_slice(&nonce), &hdr, &mut plain)
        .expect("encrypt");
    let mut pkt = hdr;
    pkt.extend_from_slice(&plain);
    pkt.extend_from_slice(&tag);
    let mask = hp_mask(&keys.hp, &pkt[pn_offset + 4..pn_offset + 20]);
    pkt[0] ^= mask[0] & 0x0f;
    for i in 0..4 {
        pkt[pn_offset + i] ^= mask[1 + i];
    }
    pkt
}

/// CRYPTO frame encoding (fixtures).
pub fn crypto_frame(offset: u64, data: &[u8]) -> Vec<u8> {
    let mut v = vec![0x06];
    push_varint(&mut v, offset);
    push_varint(&mut v, data.len() as u64);
    v.extend_from_slice(data);
    v
}

pub fn push_varint(v: &mut Vec<u8>, x: u64) {
    if x < 64 {
        v.push(x as u8);
    } else if x < 16384 {
        v.extend_from_slice(&(0x4000 | x as u16).to_be_bytes());
    } else if x < (1 << 30) {
        v.extend_from_slice(&(0x8000_0000 | x as u32).to_be_bytes());
    } else {
        v.extend_from_slice(&(0xc000_0000_0000_0000 | x).to_be_bytes());
    }
}

/// Walk the frames of a decrypted Initial and hand CRYPTO data to `f`.
/// Returns false on a malformed or unexpected frame.
pub fn crypto_frames(plain: &[u8], mut f: impl FnMut(u64, &[u8])) -> bool {
    let mut r = Rd::new(plain);
    while !r.is_empty() {
        let Some(ty) = r.varint() else { return false };
        let ok = match ty {
            0x00 | 0x01 => Some(()),
            0x02 | 0x03 => (|| {
                r.varint()?;
                r.varint()?;
                let n = r.varint()?;
                r.varint()?;
                for _ in 0..n.min(256) {
                    r.varint()?;
                    r.varint()?;
                }
                if ty == 0x03 {
                    r.varint()?;
                    r.varint()?;
                    r.varint()?;
                }
                Some(())
            })(),
            0x06 => (|| {
                let off = r.varint()?;
                let len = r.varint()? as usize;
                let d = r.bytes(len)?;
                f(off, d);
                Some(())
            })(),
            0x1c | 0x1d => (|| {
                r.varint()?;
                if ty == 0x1c {
                    r.varint()?;
                }
                let n = r.varint()? as usize;
                r.skip(n)
            })(),
            _ => None,
        };
        if ok.is_none() {
            return false;
        }
    }
    true
}

/// Reassembles the CRYPTO stream (from offset 0) up to `MAX_HELLO` bytes.
#[derive(Clone, Debug, Default)]
pub struct CryptoBuf {
    pub data: Vec<u8>,
    ranges: Vec<(usize, usize)>,
}

impl CryptoBuf {
    pub fn push(&mut self, off: u64, d: &[u8]) {
        let off = off as usize;
        if off >= MAX_HELLO || d.is_empty() || self.ranges.len() > 64 {
            return;
        }
        let end = (off + d.len()).min(MAX_HELLO);
        if self.data.len() < end {
            self.data.resize(end, 0);
        }
        self.data[off..end].copy_from_slice(&d[..end - off]);
        self.ranges.push((off, end));
        self.ranges.sort_unstable();
        let mut merged: Vec<(usize, usize)> = Vec::with_capacity(self.ranges.len());
        for &(s, e) in &self.ranges {
            match merged.last_mut() {
                Some(last) if s <= last.1 => last.1 = last.1.max(e),
                _ => merged.push((s, e)),
            }
        }
        self.ranges = merged;
    }

    /// Contiguous bytes from offset 0.
    pub fn prefix(&self) -> &[u8] {
        match self.ranges.first() {
            Some(&(0, e)) => &self.data[..e],
            _ => &[],
        }
    }

    /// First handshake message complete?
    pub fn complete(&self) -> bool {
        let p = self.prefix();
        p.len() >= 4 && p.len() >= u32::from_be_bytes([0, p[1], p[2], p[3]]) as usize + 4
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::tls;

    fn unhex(s: &str) -> Vec<u8> {
        let s: String = s.chars().filter(|c| c.is_ascii_hexdigit()).collect();
        (0..s.len() / 2)
            .map(|i| u8::from_str_radix(&s[2 * i..2 * i + 2], 16).unwrap())
            .collect()
    }

    const DCID: [u8; 8] = [0x83, 0x94, 0xc8, 0xf0, 0x3e, 0x51, 0x57, 0x08];

    #[test]
    fn rfc9001_a1_keys() {
        let c = initial_keys(V1, &DCID, true).unwrap();
        assert_eq!(c.key.to_vec(), unhex("1f369613dd76d5467730efcbe3b1a22d"));
        assert_eq!(c.iv.to_vec(), unhex("fa044b2f42a3fd3b46fb255c"));
        assert_eq!(c.hp.to_vec(), unhex("9f50449e04a0e810283a1e9933adedd2"));
        let s = initial_keys(V1, &DCID, false).unwrap();
        assert_eq!(s.key.to_vec(), unhex("cf3a5331653c364c88f0f379b6067e37"));
        assert_eq!(s.iv.to_vec(), unhex("0ac1493ca1905853b0bba03e"));
        assert_eq!(s.hp.to_vec(), unhex("c206b8d9b9f0f37644430b490eeaa314"));
    }

    #[test]
    fn rfc9001_a2_client_initial() {
        let pkt = unhex(include_str!("../../testdata/v1_client_initial.hex"));
        assert_eq!(pkt.len(), 1200);
        let mut scratch = [0u8; MAX_PACKET];
        let (plain, end) = decrypt_initial(&pkt, &DCID, true, &mut scratch).unwrap();
        assert_eq!(end, 1200);
        let expected = unhex(include_str!("../../testdata/v1_client_crypto.hex"));
        assert_eq!(&plain[..expected.len()], &expected[..]);
        assert!(
            plain[expected.len()..].iter().all(|&b| b == 0),
            "rest is PADDING"
        );
        let mut cb = CryptoBuf::default();
        assert!(crypto_frames(plain, |o, d| cb.push(o, d)));
        assert!(cb.complete());
        let ch = tls::parse_client_hello(cb.prefix()).unwrap();
        assert_eq!(ch.sni.as_deref(), Some("example.com"));
        assert_eq!(ch.alpn, ["alpn"]);
        // The server's keys must not open the client's packet.
        assert!(decrypt_initial(&pkt, &DCID, false, &mut scratch).is_none());
    }

    #[test]
    fn rfc9001_a3_server_initial() {
        let pkt = unhex(include_str!("../../testdata/v1_server_initial.hex"));
        let mut scratch = [0u8; MAX_PACKET];
        let (plain, _) = decrypt_initial(&pkt, &DCID, false, &mut scratch).unwrap();
        let mut cb = CryptoBuf::default();
        assert!(crypto_frames(plain, |o, d| cb.push(o, d)));
        assert_eq!(tls::parse_server_hello(cb.prefix()), Some(0x0304));
    }

    #[test]
    fn rfc9369_v2_client_and_server_initial() {
        let pkt = unhex(include_str!("../../testdata/v2_client_initial.hex"));
        let mut scratch = [0u8; MAX_PACKET];
        let (plain, _) = decrypt_initial(&pkt, &DCID, true, &mut scratch).unwrap();
        let mut cb = CryptoBuf::default();
        assert!(crypto_frames(plain, |o, d| cb.push(o, d)));
        let ch = tls::parse_client_hello(cb.prefix()).unwrap();
        assert_eq!(ch.sni.as_deref(), Some("example.com"));
        let pkt = unhex(include_str!("../../testdata/v2_server_initial.hex"));
        let (plain, _) = decrypt_initial(&pkt, &DCID, false, &mut scratch).unwrap();
        let mut cb = CryptoBuf::default();
        assert!(crypto_frames(plain, |o, d| cb.push(o, d)));
        assert_eq!(tls::parse_server_hello(cb.prefix()), Some(0x0304));
    }

    #[test]
    fn seal_roundtrip_and_tamper() {
        let frames = crypto_frame(0, b"\x01\x00\x00\x02hi");
        let pkt = seal_initial(
            V1,
            &[1, 2, 3, 4, 5, 6, 7, 8],
            &[9, 9],
            true,
            0,
            &frames,
            1200,
        );
        assert_eq!(pkt.len(), 1200);
        let mut scratch = [0u8; MAX_PACKET];
        let (plain, _) =
            decrypt_initial(&pkt, &[1, 2, 3, 4, 5, 6, 7, 8], true, &mut scratch).unwrap();
        assert_eq!(&plain[..frames.len()], &frames[..]);
        let mut bad = pkt.clone();
        bad[600] ^= 1;
        assert!(decrypt_initial(&bad, &[1, 2, 3, 4, 5, 6, 7, 8], true, &mut scratch).is_none());
        // Truncated by a snaplen: not decryptable, no panic.
        assert!(
            decrypt_initial(&pkt[..512], &[1, 2, 3, 4, 5, 6, 7, 8], true, &mut scratch).is_none()
        );
    }

    #[test]
    fn crypto_reassembly_out_of_order() {
        let mut cb = CryptoBuf::default();
        let msg: Vec<u8> = [1u8, 0, 0, 6].iter().copied().chain(*b"abcdef").collect();
        cb.push(6, &msg[6..]);
        assert!(!cb.complete());
        cb.push(0, &msg[..3]);
        assert!(!cb.complete());
        cb.push(2, &msg[2..7]);
        assert!(cb.complete());
        assert_eq!(cb.prefix(), &msg[..]);
    }
}
