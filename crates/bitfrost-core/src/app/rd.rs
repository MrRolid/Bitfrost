//! Bounds-checked big/little endian reader used by all L7 parsers. Every
//! accessor returns `None` past the end, so parsers never panic.

#[derive(Clone, Copy, Debug)]
pub struct Rd<'a> {
    pub d: &'a [u8],
    pub pos: usize,
}

impl<'a> Rd<'a> {
    pub fn new(d: &'a [u8]) -> Rd<'a> {
        Rd { d, pos: 0 }
    }

    pub fn at(d: &'a [u8], pos: usize) -> Rd<'a> {
        Rd { d, pos }
    }

    #[inline]
    pub fn remaining(&self) -> usize {
        self.d.len().saturating_sub(self.pos)
    }

    #[inline]
    pub fn is_empty(&self) -> bool {
        self.remaining() == 0
    }

    #[inline]
    pub fn bytes(&mut self, n: usize) -> Option<&'a [u8]> {
        let end = self.pos.checked_add(n)?;
        let b = self.d.get(self.pos..end)?;
        self.pos = end;
        Some(b)
    }

    #[inline]
    pub fn skip(&mut self, n: usize) -> Option<()> {
        self.bytes(n).map(|_| ())
    }

    pub fn rest(&mut self) -> &'a [u8] {
        let r = self.d.get(self.pos..).unwrap_or(&[]);
        self.pos = self.d.len();
        r
    }

    #[inline]
    pub fn u8(&mut self) -> Option<u8> {
        self.bytes(1).map(|b| b[0])
    }

    #[inline]
    pub fn be16(&mut self) -> Option<u16> {
        self.bytes(2).map(|b| u16::from_be_bytes([b[0], b[1]]))
    }

    #[inline]
    pub fn be24(&mut self) -> Option<u32> {
        self.bytes(3)
            .map(|b| u32::from_be_bytes([0, b[0], b[1], b[2]]))
    }

    #[inline]
    pub fn be32(&mut self) -> Option<u32> {
        self.bytes(4)
            .map(|b| u32::from_be_bytes([b[0], b[1], b[2], b[3]]))
    }

    #[inline]
    pub fn be64(&mut self) -> Option<u64> {
        self.bytes(8)
            .map(|b| u64::from_be_bytes([b[0], b[1], b[2], b[3], b[4], b[5], b[6], b[7]]))
    }

    #[inline]
    pub fn le16(&mut self) -> Option<u16> {
        self.bytes(2).map(|b| u16::from_le_bytes([b[0], b[1]]))
    }

    #[inline]
    pub fn le32(&mut self) -> Option<u32> {
        self.bytes(4)
            .map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
    }

    #[inline]
    pub fn le64(&mut self) -> Option<u64> {
        self.bytes(8)
            .map(|b| u64::from_le_bytes([b[0], b[1], b[2], b[3], b[4], b[5], b[6], b[7]]))
    }

    /// u8-length-prefixed bytes.
    pub fn vec8(&mut self) -> Option<&'a [u8]> {
        let n = self.u8()? as usize;
        self.bytes(n)
    }

    /// u16-length-prefixed bytes.
    pub fn vec16(&mut self) -> Option<&'a [u8]> {
        let n = self.be16()? as usize;
        self.bytes(n)
    }

    /// QUIC variable-length integer (RFC 9000 16).
    pub fn varint(&mut self) -> Option<u64> {
        let first = self.u8()?;
        let len = 1usize << (first >> 6);
        let mut v = (first & 0x3f) as u64;
        for _ in 1..len {
            v = (v << 8) | self.u8()? as u64;
        }
        Some(v)
    }

    /// XDR opaque<> / string: u32 length, data, padding to 4.
    pub fn xdr_opaque(&mut self, max: usize) -> Option<&'a [u8]> {
        let n = self.be32()? as usize;
        if n > max {
            return None;
        }
        let b = self.bytes(n)?;
        self.skip((4 - n % 4) % 4)?;
        Some(b)
    }
}

/// Printable rendering of untrusted bytes: control and non-ASCII bytes
/// become '?' unless they form valid UTF-8; length limited to `max` chars.
pub fn text(b: &[u8], max: usize) -> String {
    let s = String::from_utf8_lossy(b);
    s.chars()
        .filter(|c| !matches!(c, '\u{0}' | '\r' | '\n'))
        .map(|c| {
            if c.is_control() || c == '\u{fffd}' {
                '?'
            } else {
                c
            }
        })
        .take(max)
        .collect::<String>()
        .trim()
        .to_string()
}

/// Decode UTF-16LE (SMB names).
pub fn utf16le(b: &[u8], max: usize) -> String {
    let units = b.as_chunks::<2>().0.iter().map(|c| u16::from_le_bytes(*c));
    char::decode_utf16(units)
        .map(|r| r.unwrap_or('?'))
        .map(|c| if c.is_control() { '?' } else { c })
        .take(max)
        .collect()
}

/// IPv4/IPv6 address from a 16-byte buffer.
pub fn ip_str(ip: &[u8; 16], v6: bool) -> String {
    if v6 {
        std::net::Ipv6Addr::from(*ip).to_string()
    } else {
        std::net::Ipv4Addr::new(ip[0], ip[1], ip[2], ip[3]).to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reader_bounds() {
        let mut r = Rd::new(&[1, 2, 3]);
        assert_eq!(r.be16(), Some(0x0102));
        assert_eq!(r.be16(), None);
        assert_eq!(r.u8(), Some(3));
        assert!(r.is_empty());
        assert_eq!(Rd::new(&[0x40, 0x25]).varint(), Some(37));
        assert_eq!(
            Rd::new(&[0x9d, 0x7f, 0x3e, 0x7d]).varint(),
            Some(494_878_333)
        );
        assert_eq!(Rd::new(&[0xc0]).varint(), None);
        assert_eq!(
            Rd::new(&[0, 0, 0, 3, b'a', b'b', b'c', 0]).xdr_opaque(10),
            Some(&b"abc"[..])
        );
    }

    #[test]
    fn text_sanitises() {
        assert_eq!(text(b"ab\x01c\xff", 10), "ab?c?");
        assert_eq!(utf16le(&[b'h', 0, 0xe1, 0], 10), "há");
    }
}
