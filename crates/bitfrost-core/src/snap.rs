//! Conditional snaplen (M2). A fixed 512 B snaplen cuts the packets that
//! carry names: a ClientHello with a post-quantum key share (X25519MLKEM768,
//! 1.5-2 kB) has its SNI after the 1.2 kB key share, QUIC Initials are
//! at least 1200 B and encrypted as a whole (a cut packet cannot be decrypted at
//! all), SMB CREATE carries the file name after its header.
//!
//! The kernel runs a classic BPF program on every packet before it is
//! copied into the ring; its return value is the number of bytes to keep.
//! [`bpf_program`] returns a longer snaplen only for the few packets that
//! need it:
//!
//! * TCP payload starting with a TLS handshake record (`16 03`),
//! * client -> server TCP segments to 443/853/8443 that do not start a TLS
//!   record and are shorter than 1200 B (the tail of a split ClientHello;
//!   full-size segments of large application-data records stay short),
//! * SMB2 TREE_CONNECT / CREATE, HTTP request (also WebDAV and REST
//!   methods) and response heads,
//! * NFS calls (medium snaplen),
//! * UDP name protocols (DNS, mDNS, LLMNR, NBNS, SSDP, DHCP, IKE) and QUIC
//!   v1/v2 Initial packets.
//!
//! Everything else (bulk data) keeps the configured base snaplen, so the
//! ring bandwidth stays where it was in M1. [`snap_policy`] is an
//! independent Rust implementation of the same decision used by the
//! fixture generator; the tests run the BPF program in a small interpreter
//! and check that both agree.

use crate::parse::linktype;

/// Snaplen for handshake / name-carrying packets.
pub const LONG: u32 = 4096;
/// Snaplen for NFS calls.
pub const MEDIUM: u32 = 1024;
/// Shortest tail of a split ClientHello that is *not* captured long.
pub const TLS_TAIL_MAX: u32 = 1200;

const TLS_PORTS: [u16; 3] = [443, 853, 8443];
const SMB_PORTS: [u16; 2] = [445, 139];
const NFS_PORT: u16 = 2049;
const UDP_PORTS: [u16; 11] = [53, 5353, 5355, 137, 1900, 67, 68, 546, 547, 500, 4500];
/// Starts of HTTP heads. The methods after HEAD carry credentials too
/// (WebDAV, REST): their `Authorization` may come after 512 bytes.
const HTTP_HEADS: [&[u8; 4]; 10] = [
    b"GET ", b"POST", b"HTTP", b"PUT ", b"HEAD", b"PROP", b"DELE", b"OPTI", b"PATC", b"REPO",
];
const QUIC_V2: u32 = 0x6b33_43cf;

/// `struct sock_filter`.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SockFilter {
    pub code: u16,
    pub jt: u8,
    pub jf: u8,
    pub k: u32,
}

/// Classic BPF opcodes.
pub mod op {
    pub const LD: u16 = 0x00;
    pub const LDX: u16 = 0x01;
    pub const ST: u16 = 0x02;
    pub const ALU: u16 = 0x04;
    pub const JMP: u16 = 0x05;
    pub const RET: u16 = 0x06;
    pub const MISC: u16 = 0x07;
    pub const W: u16 = 0x00;
    pub const H: u16 = 0x08;
    pub const B: u16 = 0x10;
    pub const IMM: u16 = 0x00;
    pub const ABS: u16 = 0x20;
    pub const IND: u16 = 0x40;
    pub const MEM: u16 = 0x60;
    pub const LEN: u16 = 0x80;
    pub const MSH: u16 = 0xa0;
    pub const ADD: u16 = 0x00;
    pub const SUB: u16 = 0x10;
    pub const AND: u16 = 0x50;
    pub const LSH: u16 = 0x60;
    pub const RSH: u16 = 0x70;
    pub const JA: u16 = 0x00;
    pub const JEQ: u16 = 0x10;
    pub const JGT: u16 = 0x20;
    pub const JGE: u16 = 0x30;
    pub const JSET: u16 = 0x40;
    pub const K: u16 = 0x00;
    pub const X: u16 = 0x08;
    pub const A: u16 = 0x10;
    pub const TAX: u16 = 0x00;
    pub const TXA: u16 = 0x80;
}

#[derive(Clone, Copy, PartialEq, Eq)]
struct Label(usize);

enum Ins {
    Plain(SockFilter),
    /// Conditional jump with symbolic targets (`None` = next instruction).
    Jump(u16, u32, Option<Label>, Option<Label>),
    Goto(Label),
    Mark(Label),
}

#[derive(Default)]
struct Asm {
    ins: Vec<Ins>,
    labels: usize,
}

impl Asm {
    fn label(&mut self) -> Label {
        self.labels += 1;
        Label(self.labels - 1)
    }
    fn mark(&mut self, l: Label) {
        self.ins.push(Ins::Mark(l));
    }
    fn s(&mut self, code: u16, k: u32) {
        self.ins.push(Ins::Plain(SockFilter {
            code,
            jt: 0,
            jf: 0,
            k,
        }));
    }
    fn ld_abs(&mut self, size: u16, k: u32) {
        self.s(op::LD | size | op::ABS, k);
    }
    fn ld_ind(&mut self, size: u16, k: u32) {
        self.s(op::LD | size | op::IND, k);
    }
    fn ld_mem(&mut self, m: u32) {
        self.s(op::LD | op::MEM, m);
    }
    fn st(&mut self, m: u32) {
        self.s(op::ST, m);
    }
    fn alu(&mut self, o: u16, k: u32) {
        self.s(op::ALU | o | op::K, k);
    }
    fn ret(&mut self, k: u32) {
        self.s(op::RET | op::K, k);
    }
    /// if (A <cmp> k) goto t else goto f
    fn j(&mut self, cmp: u16, k: u32, t: Option<Label>, f: Option<Label>) {
        self.ins.push(Ins::Jump(op::JMP | cmp | op::K, k, t, f));
    }
    fn goto(&mut self, l: Label) {
        self.ins.push(Ins::Goto(l));
    }

    fn assemble(self) -> Vec<SockFilter> {
        let mut pos = vec![usize::MAX; self.labels];
        let mut n = 0;
        for i in &self.ins {
            match i {
                Ins::Mark(l) => pos[l.0] = n,
                _ => n += 1,
            }
        }
        let mut out = Vec::with_capacity(n);
        for i in self.ins {
            let here = out.len();
            let rel = |l: Option<Label>| -> u8 {
                match l {
                    None => 0,
                    Some(l) => {
                        let d = pos[l.0] - here - 1;
                        u8::try_from(d).expect("BPF jump too far")
                    }
                }
            };
            match i {
                Ins::Mark(_) => {}
                Ins::Plain(f) => out.push(f),
                Ins::Jump(code, k, t, f) => out.push(SockFilter {
                    code,
                    jt: rel(t),
                    jf: rel(f),
                    k,
                }),
                Ins::Goto(l) => out.push(SockFilter {
                    code: op::JMP | op::JA,
                    jt: 0,
                    jf: 0,
                    k: (pos[l.0] - here - 1) as u32,
                }),
            }
        }
        out
    }
}

fn long(base: u32) -> u32 {
    base.max(LONG)
}

fn medium(base: u32) -> u32 {
    base.max(MEDIUM)
}

/// BPF program for a socket whose packets start at the link header of
/// `linktype` (Ethernet: L3 at 14) or directly at the IP header (RAW).
/// Every load is preceded by a length check: an out-of-bounds load would
/// make the kernel drop the packet.
pub fn bpf_program(linktype: u32, base: u32) -> Vec<SockFilter> {
    let base = base.max(64);
    let mut a = Asm::default();
    let ret_base = a.label();
    let ret_long = a.label();
    let ret_med = a.label();
    let v4 = a.label();
    let v6 = a.label();
    let l4 = a.label();
    let tcp = a.label();
    let udp = a.label();
    let l = match linktype {
        linktype::ETHERNET => 14u32,
        linktype::RAW | linktype::IPV4 | linktype::IPV6 => 0,
        _ => {
            a.ret(base);
            return a.assemble();
        }
    };
    // M[0] ip proto, M[1] sport, M[2] dport, M[3] lengths, M[4] scratch.
    a.s(op::LD | op::W | op::LEN, 0);
    a.j(op::JGE, l + 20, None, Some(ret_base));
    if l == 14 {
        a.ld_abs(op::H, 12);
        a.j(op::JEQ, 0x0800, Some(v4), None);
        a.j(op::JEQ, 0x86dd, Some(v6), Some(ret_base));
    } else {
        a.ld_abs(op::B, 0);
        a.alu(op::AND, 0xf0);
        a.j(op::JEQ, 0x40, Some(v4), None);
        a.j(op::JEQ, 0x60, Some(v6), Some(ret_base));
    }
    a.mark(v4);
    a.ld_abs(op::H, l + 6);
    a.j(op::JSET, 0x1fff, Some(ret_base), None);
    a.ld_abs(op::B, l + 9);
    a.st(0);
    a.s(op::LDX | op::B | op::MSH, l);
    a.goto(l4);
    a.mark(v6);
    a.s(op::LD | op::W | op::LEN, 0);
    a.j(op::JGE, l + 40, None, Some(ret_base));
    a.ld_abs(op::B, l + 6);
    a.st(0);
    a.s(op::LDX | op::IMM, 40);
    a.mark(l4);
    // M[3] = len - X (= L3 offset + L4 bytes); guard against wrap.
    a.s(op::LD | op::W | op::LEN, 0);
    a.s(op::ALU | op::SUB | op::X, 0);
    a.j(op::JGT, 0xffff, Some(ret_base), None);
    a.st(3);
    a.ld_mem(0);
    a.j(op::JEQ, 6, Some(tcp), None);
    a.j(op::JEQ, 17, Some(udp), Some(ret_base));

    // ---- TCP
    a.mark(tcp);
    a.ld_mem(3);
    a.j(op::JGE, l + 20, None, Some(ret_base));
    a.ld_ind(op::H, l);
    a.st(1);
    a.ld_ind(op::H, l + 2);
    a.st(2);
    a.ld_ind(op::B, l + 12);
    a.alu(op::RSH, 4);
    a.alu(op::LSH, 2);
    a.s(op::ALU | op::ADD | op::X, 0);
    a.s(op::MISC | op::TAX, 0);
    // payload length = len - X - L
    a.s(op::LD | op::W | op::LEN, 0);
    a.s(op::ALU | op::SUB | op::X, 0);
    a.j(op::JGT, 0xffff, Some(ret_base), None);
    a.j(op::JGT, l, None, Some(ret_base));
    a.alu(op::SUB, l);
    a.st(3);
    // TLS handshake record.
    let not_tls = a.label();
    a.j(op::JGE, 2, None, Some(not_tls));
    a.ld_ind(op::B, l);
    a.st(4);
    a.j(op::JEQ, 0x16, None, Some(not_tls));
    a.ld_ind(op::B, l + 1);
    a.j(op::JEQ, 0x03, Some(ret_long), Some(not_tls));
    a.mark(not_tls);
    // Tail of a split ClientHello.
    let tail = a.label();
    let not_tail = a.label();
    a.ld_mem(2);
    for p in TLS_PORTS {
        a.j(op::JEQ, p as u32, Some(tail), None);
    }
    a.goto(not_tail);
    a.mark(tail);
    a.ld_mem(3);
    a.j(op::JGE, TLS_TAIL_MAX, Some(not_tail), None);
    a.ld_ind(op::B, l);
    for b in [0x17, 0x15, 0x14] {
        a.j(op::JEQ, b, Some(not_tail), None);
    }
    a.goto(ret_long);
    a.mark(not_tail);
    // SMB2 TREE_CONNECT / CREATE.
    let smb = a.label();
    let not_smb = a.label();
    for m in [2u32, 1] {
        a.ld_mem(m);
        for p in SMB_PORTS {
            a.j(op::JEQ, p as u32, Some(smb), None);
        }
    }
    a.goto(not_smb);
    a.mark(smb);
    a.ld_mem(3);
    a.j(op::JGE, 18, None, Some(not_smb));
    a.ld_ind(op::W, l + 4);
    a.j(op::JEQ, 0xfe53_4d42, None, Some(not_smb));
    a.ld_ind(op::B, l + 17);
    a.j(op::JEQ, 0, None, Some(not_smb));
    a.ld_ind(op::B, l + 16);
    a.j(op::JEQ, 3, Some(ret_long), None);
    a.j(op::JEQ, 5, Some(ret_long), Some(not_smb));
    a.mark(not_smb);
    // HTTP heads.
    let not_http = a.label();
    a.ld_mem(3);
    a.j(op::JGE, 4, None, Some(not_http));
    a.ld_ind(op::W, l);
    for h in HTTP_HEADS {
        a.j(op::JEQ, u32::from_be_bytes(*h), Some(ret_long), None);
    }
    a.mark(not_http);
    // NFS calls.
    a.ld_mem(2);
    a.j(op::JEQ, NFS_PORT as u32, Some(ret_med), Some(ret_base));

    // ---- UDP
    a.mark(udp);
    a.ld_mem(3);
    a.j(op::JGE, l + 8, None, Some(ret_base));
    a.alu(op::SUB, l + 8);
    a.st(3);
    for k in [l, l + 2] {
        a.ld_ind(op::H, k);
        for p in UDP_PORTS {
            a.j(op::JEQ, p as u32, Some(ret_long), None);
        }
    }
    // QUIC Initial: long header, Initial type, version 1 or 2.
    let q1 = a.label();
    let q2 = a.label();
    a.ld_mem(3);
    a.j(op::JGE, 5, None, Some(ret_base));
    a.ld_ind(op::B, l + 8);
    a.alu(op::AND, 0xf0);
    a.st(4);
    a.ld_ind(op::W, l + 9);
    a.j(op::JEQ, 1, Some(q1), None);
    a.j(op::JEQ, QUIC_V2, Some(q2), Some(ret_base));
    a.mark(q1);
    a.ld_mem(4);
    a.j(op::JEQ, 0xc0, Some(ret_long), Some(ret_base));
    a.mark(q2);
    a.ld_mem(4);
    a.j(op::JEQ, 0xd0, Some(ret_long), Some(ret_base));

    a.mark(ret_base);
    a.ret(base);
    a.mark(ret_long);
    a.ret(long(base));
    a.mark(ret_med);
    a.ret(medium(base));
    a.assemble()
}

/// Run a classic BPF program on `pkt` (as the kernel does for a packet
/// socket: `len` = packet length, out-of-bounds loads return 0 = drop).
pub fn run_bpf(prog: &[SockFilter], pkt: &[u8]) -> u32 {
    let (mut a, mut x) = (0u32, 0u32);
    let mut mem = [0u32; 16];
    let mut pc = 0usize;
    let load = |off: u32, size: usize| -> Option<u32> {
        let o = off as usize;
        let b = pkt.get(o..o.checked_add(size)?)?;
        Some(b.iter().fold(0u32, |acc, &v| (acc << 8) | v as u32))
    };
    for _ in 0..4096 {
        let Some(i) = prog.get(pc) else { return 0 };
        pc += 1;
        let class = i.code & 0x07;
        let size = match i.code & 0x18 {
            op::W => 4,
            op::H => 2,
            _ => 1,
        };
        match class {
            op::LD => {
                a = match i.code & 0xe0 {
                    op::IMM => i.k,
                    op::ABS => match load(i.k, size) {
                        Some(v) => v,
                        None => return 0,
                    },
                    op::IND => match load(x.wrapping_add(i.k), size) {
                        Some(v) => v,
                        None => return 0,
                    },
                    op::MEM => mem[(i.k & 15) as usize],
                    op::LEN => pkt.len() as u32,
                    _ => return 0,
                }
            }
            op::LDX => {
                x = match i.code & 0xe0 {
                    op::IMM => i.k,
                    op::MEM => mem[(i.k & 15) as usize],
                    op::LEN => pkt.len() as u32,
                    op::MSH => match load(i.k, 1) {
                        Some(v) => (v & 0xf) * 4,
                        None => return 0,
                    },
                    _ => return 0,
                }
            }
            op::ST => mem[(i.k & 15) as usize] = a,
            0x03 => mem[(i.k & 15) as usize] = x,
            op::ALU => {
                let v = if i.code & op::X != 0 { x } else { i.k };
                a = match i.code & 0xf0 {
                    op::ADD => a.wrapping_add(v),
                    op::SUB => a.wrapping_sub(v),
                    op::AND => a & v,
                    op::LSH => a.checked_shl(v).unwrap_or(0),
                    op::RSH => a.checked_shr(v).unwrap_or(0),
                    0x40 => a | v,
                    0x20 => a.wrapping_mul(v),
                    _ => return 0,
                }
            }
            op::JMP => {
                let v = if i.code & op::X != 0 { x } else { i.k };
                let take = match i.code & 0xf0 {
                    op::JA => {
                        pc += i.k as usize;
                        continue;
                    }
                    op::JEQ => a == v,
                    op::JGT => a > v,
                    op::JGE => a >= v,
                    op::JSET => a & v != 0,
                    _ => return 0,
                };
                pc += if take { i.jt } else { i.jf } as usize;
            }
            op::RET => return if i.code & 0x18 == op::A { a } else { i.k },
            op::MISC => {
                if i.code & 0xf8 == op::TXA {
                    a = x;
                } else {
                    x = a;
                }
            }
            _ => return 0,
        }
    }
    0
}

fn be16(d: &[u8], o: usize) -> Option<u16> {
    Some(u16::from_be_bytes([*d.get(o)?, *d.get(o + 1)?]))
}

/// Rust mirror of [`bpf_program`]: bytes to keep of the full frame `data`.
pub fn snap_policy(lt: u32, data: &[u8], base: u32) -> u32 {
    let base = base.max(64);
    policy(lt, data, base).unwrap_or(base)
}

fn policy(lt: u32, d: &[u8], base: u32) -> Option<u32> {
    let l3 = match lt {
        linktype::ETHERNET => 14usize,
        linktype::RAW | linktype::IPV4 | linktype::IPV6 => 0,
        _ => return None,
    };
    if d.len() < l3 + 20 {
        return None;
    }
    let v4 = if l3 == 14 {
        match be16(d, 12)? {
            0x0800 => true,
            0x86dd => false,
            _ => return None,
        }
    } else {
        match d[0] >> 4 {
            4 => true,
            6 => false,
            _ => return None,
        }
    };
    let (proto, ihl) = if v4 {
        if be16(d, l3 + 6)? & 0x1fff != 0 {
            return None;
        }
        (d[l3 + 9], (d[l3] & 0xf) as usize * 4)
    } else {
        if d.len() < l3 + 40 {
            return None;
        }
        (d[l3 + 6], 40)
    };
    let l4 = l3 + ihl;
    match proto {
        6 => {
            if d.len() < l4 + 20 {
                return None;
            }
            let sport = be16(d, l4)?;
            let dport = be16(d, l4 + 2)?;
            let pay = l3 + ihl + (d[l4 + 12] >> 4) as usize * 4;
            if d.len() <= pay {
                return None;
            }
            let p = &d[pay..];
            if p.len() >= 2 && p[0] == 0x16 && p[1] == 0x03 {
                return Some(long(base));
            }
            if TLS_PORTS.contains(&dport)
                && (p.len() as u32) < TLS_TAIL_MAX
                && ![0x17, 0x15, 0x14].contains(&p[0])
            {
                return Some(long(base));
            }
            if (SMB_PORTS.contains(&dport) || SMB_PORTS.contains(&sport))
                && p.len() >= 18
                && p[4..8] == [0xfe, b'S', b'M', b'B']
                && p[17] == 0
                && (p[16] == 3 || p[16] == 5)
            {
                return Some(long(base));
            }
            if p.len() >= 4 && HTTP_HEADS.iter().any(|h| p[..4] == h[..]) {
                return Some(long(base));
            }
            (dport == NFS_PORT).then(|| medium(base))
        }
        17 => {
            if d.len() < l4 + 8 {
                return None;
            }
            let sport = be16(d, l4)?;
            let dport = be16(d, l4 + 2)?;
            if UDP_PORTS.contains(&sport) || UDP_PORTS.contains(&dport) {
                return Some(long(base));
            }
            let p = &d[l4 + 8..];
            if p.len() < 5 {
                return None;
            }
            let ver = u32::from_be_bytes([p[1], p[2], p[3], p[4]]);
            let initial =
                (ver == 1 && p[0] & 0xf0 == 0xc0) || (ver == QUIC_V2 && p[0] & 0xf0 == 0xd0);
            initial.then(|| long(base))
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Rng;
    use crate::pktgen::{self, Eth, Ip, Proto};

    fn tcp(sport: u16, dport: u16, payload: &[u8]) -> Vec<u8> {
        pktgen::frame(
            &Eth::default(),
            Ip::v4([10, 0, 0, 1], [10, 0, 0, 2]),
            Proto::Tcp {
                sport,
                dport,
                flags: 0x18,
                seq: 1,
                ack: 1,
            },
            payload,
        )
    }

    fn udp(sport: u16, dport: u16, payload: &[u8]) -> Vec<u8> {
        pktgen::frame(
            &Eth::default(),
            Ip::v6([0x20; 16], [0x30; 16]),
            Proto::Udp { sport, dport },
            payload,
        )
    }

    fn check(f: &[u8], want: u32) {
        let prog = bpf_program(linktype::ETHERNET, 512);
        assert_eq!(snap_policy(linktype::ETHERNET, f, 512), want, "policy");
        assert_eq!(run_bpf(&prog, f), want, "bpf");
        let raw = &f[14..];
        let prog = bpf_program(linktype::RAW, 512);
        assert_eq!(snap_policy(linktype::RAW, raw, 512), want, "policy raw");
        assert_eq!(run_bpf(&prog, raw), want, "bpf raw");
    }

    #[test]
    fn decisions() {
        let mut rng = Rng::new(1);
        check(
            &tcp(50000, 443, &pktgen::tls_client_hello("a.example", &mut rng)),
            LONG,
        );
        check(&tcp(50000, 443, &[0x41; 600]), LONG); // ClientHello tail
        check(&tcp(50000, 443, &[0x41; 1448]), 512); // app data continuation
        check(&tcp(50000, 443, &pktgen::tls_app_data(300, &mut rng)), 512);
        check(&tcp(443, 50000, &[0x41; 600]), 512);
        check(&tcp(50000, 443, b""), 512); // pure ACK must not be dropped
        check(&tcp(50000, 80, b"GET / HTTP/1.1\r\nHost: x\r\n\r\n"), LONG);
        check(&tcp(80, 50000, b"HTTP/1.1 200 OK\r\n\r\n"), LONG);
        for m in [
            "PROPFIND",
            "PROPPATCH",
            "DELETE",
            "OPTIONS",
            "PATCH",
            "REPORT",
        ] {
            check(
                &tcp(50000, 80, format!("{m} / HTTP/1.1\r\n").as_bytes()),
                LONG,
            );
        }
        // Login commands of the text protocols are short: no longer snaplen.
        check(&tcp(50000, 21, b"PASS not-a-real-password\r\n"), 512);
        check(&tcp(50000, 2049, &[0; 300]), MEDIUM);
        check(
            &tcp(50000, 445, &pktgen::smb::create_req(1, 1, "a.txt")[..]),
            LONG,
        );
        check(&tcp(50000, 445, &pktgen::smb::read_req(1, 1, 5)[..]), 512);
        check(&udp(40000, 53, &pktgen::dns_query(1, "x.example", 1)), LONG);
        check(
            &udp(40000, 443, &pktgen::quic_initial(1200, &mut rng)),
            LONG,
        );
        check(&udp(40000, 443, &pktgen::quic_short(1200, &mut rng)), 512);
        check(&udp(40000, 9999, &[0xc0, 0, 0, 0, 2, 0]), 512);
        let arp = pktgen::arp_request([2; 6], [10, 0, 0, 1], [10, 0, 0, 2]);
        assert_eq!(run_bpf(&bpf_program(linktype::ETHERNET, 512), &arp), 512);
    }

    #[test]
    fn short_and_malformed_packets_are_never_dropped() {
        let prog = bpf_program(linktype::ETHERNET, 512);
        let mut rng = Rng::new(7);
        let good = tcp(50000, 443, &pktgen::tls_client_hello("x", &mut rng));
        for n in 0..good.len().min(120) {
            let f = &good[..n];
            assert_eq!(
                run_bpf(&prog, f),
                snap_policy(linktype::ETHERNET, f, 512),
                "len {n}"
            );
            assert_ne!(run_bpf(&prog, f), 0, "len {n} dropped");
        }
        for _ in 0..20_000 {
            let n = rng.below(200) as usize;
            let mut f = vec![0u8; n];
            rng.fill(&mut f);
            if n > 14 && rng.below(2) == 0 {
                f[12] = 0x08;
                f[13] = 0x00;
                f[14] = 0x45;
            }
            let r = run_bpf(&prog, &f);
            assert_eq!(r, snap_policy(linktype::ETHERNET, &f, 512), "{f:02x?}");
            assert_ne!(r, 0);
        }
    }

    #[test]
    fn program_fits_kernel_limits() {
        let p = bpf_program(linktype::ETHERNET, 512);
        assert!(p.len() < 4096);
        assert_eq!(
            bpf_program(linktype::ETHERNET, 65535).last().unwrap().k,
            65535
        );
    }
}
