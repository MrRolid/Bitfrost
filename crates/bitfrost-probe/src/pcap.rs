//! pcap and pcapng reading and writing in pure Rust (no libpcap).
//!
//! Reader: classic pcap (both byte orders, micro- and nanosecond magic) and
//! pcapng (SHB sections of either byte order, IDB with `if_tsresol` and
//! `if_tsoffset`, EPB, SPB and the obsolete PB; other blocks are skipped).
//! Streams from any `Read`; one record buffer is reused, so reading does not
//! allocate per packet. Malformed input is an error, never a panic.
//!
//! Writer: classic pcap with nanosecond timestamps and a minimal pcapng
//! writer, used for the generated test fixtures and explicit recordings.

use std::fs::File;
use std::io::{self, BufReader, BufWriter, Read, Write};
use std::path::Path;

use anyhow::{Context, Result, bail};

const MAX_RECORD: usize = 256 * 1024;
const MAX_BLOCK: usize = 16 * 1024 * 1024;

const PCAP_US: u32 = 0xa1b2_c3d4;
const PCAP_NS: u32 = 0xa1b2_3c4d;
const NG_SHB: u32 = 0x0a0d_0d0a;
const NG_BOM: u32 = 0x1a2b_3c4d;
const NG_IDB: u32 = 1;
const NG_PB: u32 = 2;
const NG_SPB: u32 = 3;
const NG_EPB: u32 = 6;

/// One captured packet. `data` borrows the reader's buffer.
#[derive(Debug)]
pub struct Record<'a> {
    pub ts_ns: u64,
    pub linktype: u32,
    /// pcapng interface index (0 for classic pcap).
    pub iface: u32,
    pub data: &'a [u8],
    pub wire_len: u32,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Interface {
    pub linktype: u32,
    pub snaplen: u32,
    pub name: Option<String>,
    /// Timestamp units per second.
    units: u64,
    offset_s: i64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Format {
    Pcap,
    PcapNg,
}

pub struct PcapReader<R: Read> {
    r: R,
    buf: Vec<u8>,
    format: Format,
    big: bool,
    // classic pcap
    linktype: u32,
    nanos: bool,
    // pcapng
    ifaces: Vec<Interface>,
    pub packets: u64,
}

fn u16_at(b: &[u8], o: usize, big: bool) -> u16 {
    let x = [b[o], b[o + 1]];
    if big {
        u16::from_be_bytes(x)
    } else {
        u16::from_le_bytes(x)
    }
}

fn u32_at(b: &[u8], o: usize, big: bool) -> u32 {
    let x = [b[o], b[o + 1], b[o + 2], b[o + 3]];
    if big {
        u32::from_be_bytes(x)
    } else {
        u32::from_le_bytes(x)
    }
}

/// Read exactly `buf.len()` bytes; `Ok(false)` on a clean EOF before the
/// first byte.
fn read_full<R: Read>(r: &mut R, buf: &mut [u8]) -> io::Result<bool> {
    let mut got = 0;
    while got < buf.len() {
        match r.read(&mut buf[got..]) {
            Ok(0) if got == 0 => return Ok(false),
            Ok(0) => {
                return Err(io::Error::new(
                    io::ErrorKind::UnexpectedEof,
                    "truncated pcap record",
                ));
            }
            Ok(n) => got += n,
            Err(e) if e.kind() == io::ErrorKind::Interrupted => {}
            Err(e) => return Err(e),
        }
    }
    Ok(true)
}

impl PcapReader<BufReader<File>> {
    pub fn open(path: &Path) -> Result<Self> {
        let f = File::open(path).with_context(|| format!("cannot open {}", path.display()))?;
        PcapReader::new(BufReader::with_capacity(1 << 20, f))
            .with_context(|| format!("{}", path.display()))
    }
}

impl<R: Read> PcapReader<R> {
    pub fn new(mut r: R) -> Result<Self> {
        let mut m = [0u8; 4];
        if !read_full(&mut r, &mut m)? {
            bail!("empty file");
        }
        let le = u32::from_le_bytes(m);
        let be = u32::from_be_bytes(m);
        let mut rd = PcapReader {
            r,
            buf: Vec::with_capacity(4096),
            format: Format::Pcap,
            big: false,
            linktype: 0,
            nanos: false,
            ifaces: Vec::new(),
            packets: 0,
        };
        if le == NG_SHB {
            rd.format = Format::PcapNg;
            rd.read_shb_rest()?;
            return Ok(rd);
        }
        rd.big = match (le, be) {
            (PCAP_US | PCAP_NS, _) => false,
            (_, PCAP_US | PCAP_NS) => true,
            _ => bail!("neither pcap nor pcapng (magic {le:08x})"),
        };
        rd.nanos = u32_at(&m, 0, rd.big) == PCAP_NS;
        let mut h = [0u8; 20];
        if !read_full(&mut rd.r, &mut h)? {
            bail!("truncated pcap header");
        }
        let major = u16_at(&h, 0, rd.big);
        if major != 2 {
            bail!("unsupported pcap version {major}");
        }
        // Upper bits may carry FCS information.
        rd.linktype = u32_at(&h, 16, rd.big) & 0x0fff_ffff;
        Ok(rd)
    }

    pub fn format(&self) -> Format {
        self.format
    }

    /// Interfaces seen so far (pcapng) or the single link type (pcap).
    pub fn interfaces(&self) -> Vec<Interface> {
        match self.format {
            Format::Pcap => vec![Interface {
                linktype: self.linktype,
                snaplen: 0,
                name: None,
                units: if self.nanos { 1_000_000_000 } else { 1_000_000 },
                offset_s: 0,
            }],
            Format::PcapNg => self.ifaces.clone(),
        }
    }

    /// SHB after its block type: length, byte-order magic, rest of block.
    fn read_shb_rest(&mut self) -> Result<()> {
        let mut h = [0u8; 8];
        if !read_full(&mut self.r, &mut h)? {
            bail!("truncated pcapng SHB");
        }
        self.big = match u32::from_le_bytes([h[4], h[5], h[6], h[7]]) {
            NG_BOM => false,
            x if x.swap_bytes() == NG_BOM => true,
            _ => bail!("invalid byte-order magic in pcapng"),
        };
        let len = u32_at(&h, 0, self.big) as usize;
        if !(28..=MAX_BLOCK).contains(&len) || !len.is_multiple_of(4) {
            bail!("invalid pcapng SHB length {len}");
        }
        self.buf.resize(len - 12, 0);
        read_full(&mut self.r, &mut self.buf)?;
        // A new section resets the interface list.
        self.ifaces.clear();
        Ok(())
    }

    /// Next packet, `None` at end of file.
    pub fn next_record(&mut self) -> Result<Option<Record<'_>>> {
        match self.format {
            Format::Pcap => self.next_pcap(),
            Format::PcapNg => self.next_ng(),
        }
    }

    fn next_pcap(&mut self) -> Result<Option<Record<'_>>> {
        let mut h = [0u8; 16];
        if !read_full(&mut self.r, &mut h)? {
            return Ok(None);
        }
        let sec = u32_at(&h, 0, self.big) as u64;
        let frac = u32_at(&h, 4, self.big) as u64;
        let incl = u32_at(&h, 8, self.big) as usize;
        let orig = u32_at(&h, 12, self.big);
        if incl > MAX_RECORD {
            bail!("pcap record too large ({incl} B)");
        }
        self.buf.resize(incl, 0);
        read_full(&mut self.r, &mut self.buf)?;
        let ts_ns = sec * 1_000_000_000 + if self.nanos { frac } else { frac * 1000 };
        self.packets += 1;
        Ok(Some(Record {
            ts_ns,
            linktype: self.linktype,
            iface: 0,
            data: &self.buf,
            wire_len: orig.max(incl as u32),
        }))
    }

    fn next_ng(&mut self) -> Result<Option<Record<'_>>> {
        loop {
            let mut h = [0u8; 8];
            if !read_full(&mut self.r, &mut h)? {
                return Ok(None);
            }
            let ty = u32::from_le_bytes([h[0], h[1], h[2], h[3]]);
            if ty == NG_SHB {
                // Byte order may change between sections: re-read the length.
                let mut bom = [0u8; 4];
                read_full(&mut self.r, &mut bom)?;
                let big = match u32::from_le_bytes(bom) {
                    NG_BOM => false,
                    x if x.swap_bytes() == NG_BOM => true,
                    _ => bail!("invalid byte-order magic in pcapng"),
                };
                self.big = big;
                let len = u32_at(&h, 4, big) as usize;
                if !(28..=MAX_BLOCK).contains(&len) || !len.is_multiple_of(4) {
                    bail!("invalid pcapng SHB length {len}");
                }
                self.buf.resize(len - 12, 0);
                read_full(&mut self.r, &mut self.buf)?;
                self.ifaces.clear();
                continue;
            }
            let ty = u32_at(&h, 0, self.big);
            let len = u32_at(&h, 4, self.big) as usize;
            if !(12..=MAX_BLOCK).contains(&len) || !len.is_multiple_of(4) {
                bail!("invalid pcapng block length {len}");
            }
            self.buf.resize(len - 8, 0);
            if !read_full(&mut self.r, &mut self.buf)? {
                bail!("truncated pcapng block");
            }
            let big = self.big;
            let body_len = len - 12;
            match ty {
                NG_IDB => {
                    let b = &self.buf[..body_len];
                    if b.len() < 8 {
                        bail!("truncated pcapng IDB");
                    }
                    let mut iface = Interface {
                        linktype: u16_at(b, 0, big) as u32,
                        snaplen: u32_at(b, 4, big),
                        name: None,
                        units: 1_000_000,
                        offset_s: 0,
                    };
                    let mut o = 8;
                    while o + 4 <= b.len() {
                        let code = u16_at(b, o, big);
                        let olen = u16_at(b, o + 2, big) as usize;
                        let v = &b[(o + 4).min(b.len())..(o + 4 + olen).min(b.len())];
                        match code {
                            0 => break,
                            2 => {
                                iface.name = Some(
                                    String::from_utf8_lossy(v)
                                        .trim_end_matches('\0')
                                        .to_string(),
                                )
                            }
                            9 if !v.is_empty() => {
                                let r = v[0];
                                let e = (r & 0x7f) as u32;
                                iface.units = if r & 0x80 == 0 {
                                    10u64.checked_pow(e).unwrap_or(1_000_000)
                                } else {
                                    1u64.checked_shl(e).unwrap_or(1_000_000)
                                };
                                if iface.units == 0 {
                                    iface.units = 1_000_000;
                                }
                            }
                            14 if v.len() == 8 => {
                                let x = [v[0], v[1], v[2], v[3], v[4], v[5], v[6], v[7]];
                                iface.offset_s = if big {
                                    i64::from_be_bytes(x)
                                } else {
                                    i64::from_le_bytes(x)
                                };
                            }
                            _ => {}
                        }
                        o += 4 + olen.div_ceil(4) * 4;
                    }
                    if self.ifaces.len() < 4096 {
                        self.ifaces.push(iface);
                    }
                }
                NG_EPB | NG_PB => {
                    let b = &self.buf[..body_len];
                    if b.len() < 20 {
                        bail!("truncated pcapng EPB");
                    }
                    let (if_id, hi, lo, cap, orig) = if ty == NG_EPB {
                        (
                            u32_at(b, 0, big),
                            u32_at(b, 4, big),
                            u32_at(b, 8, big),
                            u32_at(b, 12, big),
                            u32_at(b, 16, big),
                        )
                    } else {
                        (
                            u16_at(b, 0, big) as u32,
                            u32_at(b, 4, big),
                            u32_at(b, 8, big),
                            u32_at(b, 12, big),
                            u32_at(b, 16, big),
                        )
                    };
                    let cap = cap as usize;
                    if 20 + cap > b.len() {
                        bail!("pcapng EPB: data exceeds block");
                    }
                    let Some(iface) = self.ifaces.get(if_id as usize) else {
                        bail!("pcapng EPB references unknown interface {if_id}");
                    };
                    let ticks = ((hi as u64) << 32) | lo as u64;
                    let ts_ns = ticks_to_ns(ticks, iface.units, iface.offset_s);
                    self.packets += 1;
                    return Ok(Some(Record {
                        ts_ns,
                        linktype: iface.linktype,
                        iface: if_id,
                        data: &self.buf[20..20 + cap],
                        wire_len: orig.max(cap as u32),
                    }));
                }
                NG_SPB => {
                    let b = &self.buf[..body_len];
                    if b.len() < 4 {
                        bail!("truncated pcapng SPB");
                    }
                    let Some(iface) = self.ifaces.first() else {
                        bail!("pcapng SPB without interface");
                    };
                    let orig = u32_at(b, 0, big);
                    let mut cap = (orig as usize).min(b.len() - 4);
                    if iface.snaplen > 0 {
                        cap = cap.min(iface.snaplen as usize);
                    }
                    self.packets += 1;
                    return Ok(Some(Record {
                        ts_ns: 0,
                        linktype: iface.linktype,
                        iface: 0,
                        data: &self.buf[4..4 + cap],
                        wire_len: orig.max(cap as u32),
                    }));
                }
                _ => {} // statistics, name resolution, custom: skipped
            }
        }
    }
}

fn ticks_to_ns(ticks: u64, units: u64, offset_s: i64) -> u64 {
    let ns = if units == 1_000_000_000 {
        ticks
    } else {
        let secs = ticks / units;
        let rem = ticks % units;
        secs.saturating_mul(1_000_000_000)
            .saturating_add((rem as u128 * 1_000_000_000 / units as u128) as u64)
    };
    ns.saturating_add_signed(offset_s.saturating_mul(1_000_000_000))
}

/// Classic pcap writer, nanosecond timestamps, little endian.
pub struct PcapWriter<W: Write> {
    w: W,
    snaplen: u32,
}

impl PcapWriter<BufWriter<File>> {
    pub fn create(path: &Path, linktype: u32, snaplen: u32) -> Result<Self> {
        let f = File::create(path).with_context(|| format!("cannot create {}", path.display()))?;
        Ok(PcapWriter::new(BufWriter::new(f), linktype, snaplen)?)
    }
}

impl<W: Write> PcapWriter<W> {
    pub fn new(mut w: W, linktype: u32, snaplen: u32) -> io::Result<Self> {
        let snaplen = if snaplen == 0 { 65535 } else { snaplen };
        let mut h = Vec::with_capacity(24);
        h.extend_from_slice(&PCAP_NS.to_le_bytes());
        h.extend_from_slice(&2u16.to_le_bytes());
        h.extend_from_slice(&4u16.to_le_bytes());
        h.extend_from_slice(&0i32.to_le_bytes());
        h.extend_from_slice(&0u32.to_le_bytes());
        h.extend_from_slice(&snaplen.to_le_bytes());
        h.extend_from_slice(&linktype.to_le_bytes());
        w.write_all(&h)?;
        Ok(PcapWriter { w, snaplen })
    }

    pub fn write(&mut self, ts_ns: u64, data: &[u8], wire_len: u32) -> io::Result<()> {
        let incl = data.len().min(self.snaplen as usize);
        let mut h = [0u8; 16];
        h[0..4].copy_from_slice(&((ts_ns / 1_000_000_000) as u32).to_le_bytes());
        h[4..8].copy_from_slice(&((ts_ns % 1_000_000_000) as u32).to_le_bytes());
        h[8..12].copy_from_slice(&(incl as u32).to_le_bytes());
        h[12..16].copy_from_slice(&wire_len.max(data.len() as u32).to_le_bytes());
        self.w.write_all(&h)?;
        self.w.write_all(&data[..incl])
    }

    pub fn finish(mut self) -> io::Result<W> {
        self.w.flush()?;
        Ok(self.w)
    }
}

/// Minimal pcapng writer (one section, any number of interfaces, EPB).
pub struct PcapNgWriter<W: Write> {
    w: W,
    big: bool,
    /// Timestamp resolution exponent (10^-n) per interface.
    res: Vec<u8>,
}

impl<W: Write> PcapNgWriter<W> {
    pub fn new(mut w: W, big: bool) -> io::Result<Self> {
        let mut b = Vec::new();
        let p32 = |b: &mut Vec<u8>, v: u32| {
            b.extend_from_slice(&if big {
                v.to_be_bytes()
            } else {
                v.to_le_bytes()
            })
        };
        let p16 = |b: &mut Vec<u8>, v: u16| {
            b.extend_from_slice(&if big {
                v.to_be_bytes()
            } else {
                v.to_le_bytes()
            })
        };
        p32(&mut b, NG_SHB);
        p32(&mut b, 28);
        p32(&mut b, NG_BOM);
        p16(&mut b, 1);
        p16(&mut b, 0);
        b.extend_from_slice(&[0xff; 8]); // section length unknown
        p32(&mut b, 28);
        w.write_all(&b)?;
        Ok(PcapNgWriter {
            w,
            big,
            res: Vec::new(),
        })
    }

    fn put32(&self, b: &mut Vec<u8>, v: u32) {
        b.extend_from_slice(&if self.big {
            v.to_be_bytes()
        } else {
            v.to_le_bytes()
        });
    }

    fn put16(&self, b: &mut Vec<u8>, v: u16) {
        b.extend_from_slice(&if self.big {
            v.to_be_bytes()
        } else {
            v.to_le_bytes()
        });
    }

    /// Adds an interface; `tsresol` is the decimal exponent (6 = µs, 9 = ns).
    pub fn add_interface(
        &mut self,
        linktype: u16,
        snaplen: u32,
        name: &str,
        tsresol: u8,
    ) -> io::Result<u32> {
        let mut body = Vec::new();
        self.put16(&mut body, linktype);
        self.put16(&mut body, 0);
        self.put32(&mut body, snaplen);
        // if_name
        self.put16(&mut body, 2);
        self.put16(&mut body, name.len() as u16);
        body.extend_from_slice(name.as_bytes());
        body.resize(body.len().div_ceil(4) * 4, 0);
        // if_tsresol
        self.put16(&mut body, 9);
        self.put16(&mut body, 1);
        body.extend_from_slice(&[tsresol, 0, 0, 0]);
        // opt_endofopt
        self.put32(&mut body, 0);
        self.block(NG_IDB, &body)?;
        self.res.push(tsresol);
        Ok(self.res.len() as u32 - 1)
    }

    pub fn write(&mut self, iface: u32, ts_ns: u64, data: &[u8], wire_len: u32) -> io::Result<()> {
        let e = self.res.get(iface as usize).copied().unwrap_or(6) as u32;
        let ticks = if e >= 9 {
            ts_ns * 10u64.pow(e - 9)
        } else {
            ts_ns / 10u64.pow(9 - e)
        };
        let mut body = Vec::with_capacity(20 + data.len() + 3);
        self.put32(&mut body, iface);
        self.put32(&mut body, (ticks >> 32) as u32);
        self.put32(&mut body, ticks as u32);
        self.put32(&mut body, data.len() as u32);
        self.put32(&mut body, wire_len.max(data.len() as u32));
        body.extend_from_slice(data);
        body.resize(body.len().div_ceil(4) * 4, 0);
        self.block(NG_EPB, &body)
    }

    /// An unknown block type, to check that readers skip it.
    pub fn write_custom(&mut self, ty: u32, body: &[u8]) -> io::Result<()> {
        let mut b = body.to_vec();
        b.resize(b.len().div_ceil(4) * 4, 0);
        self.block(ty, &b)
    }

    fn block(&mut self, ty: u32, body: &[u8]) -> io::Result<()> {
        let len = (body.len() + 12) as u32;
        let mut b = Vec::with_capacity(len as usize);
        self.put32(&mut b, ty);
        self.put32(&mut b, len);
        b.extend_from_slice(body);
        self.put32(&mut b, len);
        self.w.write_all(&b)
    }

    pub fn finish(mut self) -> io::Result<W> {
        self.w.flush()?;
        Ok(self.w)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bitfrost_core::parse::linktype;

    fn collect<R: Read>(mut r: PcapReader<R>) -> Vec<(u64, u32, u32, Vec<u8>, u32)> {
        let mut v = Vec::new();
        while let Some(rec) = r.next_record().unwrap() {
            v.push((
                rec.ts_ns,
                rec.linktype,
                rec.iface,
                rec.data.to_vec(),
                rec.wire_len,
            ));
        }
        v
    }

    #[test]
    fn pcap_roundtrip() {
        let mut w = PcapWriter::new(Vec::new(), linktype::ETHERNET, 64).unwrap();
        w.write(1_500_000_123, &[1, 2, 3], 3).unwrap();
        w.write(2_000_000_000, &[7; 100], 1500).unwrap();
        let bytes = w.finish().unwrap();
        let v = collect(PcapReader::new(&bytes[..]).unwrap());
        assert_eq!(v.len(), 2);
        assert_eq!(v[0], (1_500_000_123, 1, 0, vec![1, 2, 3], 3));
        assert_eq!(v[1].3.len(), 64, "snaplen applied");
        assert_eq!(v[1].4, 1500);
    }

    #[test]
    fn big_endian_microsecond_pcap() {
        let mut b = Vec::new();
        b.extend_from_slice(&PCAP_US.to_be_bytes());
        b.extend_from_slice(&2u16.to_be_bytes());
        b.extend_from_slice(&4u16.to_be_bytes());
        b.extend_from_slice(&[0; 8]);
        b.extend_from_slice(&65535u32.to_be_bytes());
        b.extend_from_slice(&linktype::RAW.to_be_bytes());
        b.extend_from_slice(&10u32.to_be_bytes());
        b.extend_from_slice(&250u32.to_be_bytes());
        b.extend_from_slice(&2u32.to_be_bytes());
        b.extend_from_slice(&40u32.to_be_bytes());
        b.extend_from_slice(&[0x45, 0]);
        let v = collect(PcapReader::new(&b[..]).unwrap());
        assert_eq!(
            v,
            vec![(10_000_250_000, linktype::RAW, 0, vec![0x45, 0], 40)]
        );
    }

    #[test]
    fn pcapng_roundtrip_both_byte_orders() {
        for big in [false, true] {
            let mut w = PcapNgWriter::new(Vec::new(), big).unwrap();
            let a = w.add_interface(1, 512, "eth0", 6).unwrap();
            w.write_custom(0x0000_0bad, b"skip me").unwrap();
            let b = w.add_interface(101, 512, "wg0", 9).unwrap();
            w.write(a, 3_000_001_000, &[1; 60], 60).unwrap();
            w.write(b, 3_000_000_007, &[0x45; 30], 90).unwrap();
            let bytes = w.finish().unwrap();
            let r = PcapReader::new(&bytes[..]).unwrap();
            assert_eq!(r.format(), Format::PcapNg);
            let mut r = r;
            let first = r.next_record().unwrap().unwrap();
            assert_eq!(
                (first.ts_ns, first.linktype, first.iface),
                (3_000_001_000, 1, 0)
            );
            let second = r.next_record().unwrap().unwrap();
            assert_eq!(
                (second.ts_ns, second.linktype, second.wire_len),
                (3_000_000_007, 101, 90)
            );
            assert_eq!(second.data.len(), 30);
            assert!(r.next_record().unwrap().is_none());
            let names: Vec<_> = r
                .interfaces()
                .into_iter()
                .map(|i| i.name.unwrap())
                .collect();
            assert_eq!(names, ["eth0", "wg0"]);
        }
    }

    #[test]
    fn rejects_garbage() {
        assert!(PcapReader::new(&b""[..]).is_err());
        assert!(PcapReader::new(&b"not a pcap file at all"[..]).is_err());
        // Truncated record.
        let mut w = PcapWriter::new(Vec::new(), 1, 0).unwrap();
        w.write(0, &[9; 50], 50).unwrap();
        let bytes = w.finish().unwrap();
        let mut r = PcapReader::new(&bytes[..bytes.len() - 10]).unwrap();
        assert!(r.next_record().is_err());
    }

    #[test]
    fn tsresol_power_of_two() {
        assert_eq!(ticks_to_ns(3 << 20, 1 << 20, 0), 3_000_000_000);
        assert_eq!(ticks_to_ns(5, 1, 2), 7_000_000_000);
    }
}
