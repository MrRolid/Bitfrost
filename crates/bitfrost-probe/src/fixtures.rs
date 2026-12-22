//! Deterministic synthetic captures (SPEC 10: generate our own fixtures, no
//! foreign or real recordings). All addresses are private (RFC 1918), from
//! the documentation ranges (RFC 5737 / RFC 3849) or link-local; all names
//! use reserved domains (RFC 2606/6761).
//!
//! Used by the tests (`tests/pcap/*`), `bitfrost gen-pcap`, `bench` and the
//! replay snapshot. Frames are cut as the live capture would cut them: by
//! `bitfrost_core::snap::snap_policy` (base 512 B, longer for handshakes).

use std::path::Path;

use anyhow::Result;
use bitfrost_core::app::quic;
use bitfrost_core::parse::{linktype, tcpflag};
use bitfrost_core::pktgen::{self, Eth, Ip, Proto};
use bitfrost_core::snap;
use bitfrost_core::{DemoRegion, Rng};

use crate::pcap::{PcapNgWriter, PcapWriter};

/// Base snaplen used for generated files (same as the live default).
pub const SNAPLEN: u32 = 512;
/// Largest record in a generated file (`snap::LONG`).
pub const MAX_CAPTURED: u32 = snap::LONG;

/// The bytes the live capture would keep of `data` (see `snap`).
pub fn captured(linktype: u32, data: &[u8]) -> &[u8] {
    let n = snap::snap_policy(linktype, data, SNAPLEN) as usize;
    &data[..data.len().min(n)]
}
/// Start of generated captures: 2026-01-01T00:00:00Z.
pub const T0_NS: u64 = 1_767_225_600_000_000_000;

#[derive(Clone, Debug)]
pub struct Frame {
    pub ts_ns: u64,
    pub linktype: u32,
    /// pcapng interface index.
    pub iface: u32,
    pub data: Vec<u8>,
}

const ME_MAC: [u8; 6] = [0x02, 0x00, 0x5e, 0x10, 0x00, 0x0a];
const GW_MAC: [u8; 6] = [0x02, 0x00, 0x5e, 0x10, 0x00, 0x01];
const ME: [u8; 4] = [192, 168, 1, 10];
const GW: [u8; 4] = [192, 168, 1, 1];
const ME6: [u8; 16] = [
    0x20, 0x01, 0x0d, 0xb8, 0, 1, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0x10,
];
const ME6_LL: [u8; 16] = [
    0xfe, 0x80, 0, 0, 0, 0, 0, 0, 0, 0, 0x5e, 0xff, 0xfe, 0x10, 0, 0x0a,
];

const SITES: [&str; 12] = [
    "www.example.com",
    "cdn.example.net",
    "mail.example.org",
    "intranet.corp.test",
    "wiki.corp.test",
    "api.example.com",
    "static.example.net",
    "video.example.org",
    "updates.example.com",
    "git.corp.test",
    "chat.example.net",
    "docs.example.org",
];

fn server(rng: &mut Rng) -> [u8; 4] {
    match rng.below(3) {
        0 => [192, 0, 2, 1 + rng.below(250) as u8],
        1 => [198, 51, 100, 1 + rng.below(250) as u8],
        _ => [203, 0, 113, 1 + rng.below(250) as u8],
    }
}

fn server6(rng: &mut Rng) -> [u8; 16] {
    let mut a = [
        0x20, 0x01, 0x0d, 0xb8, 0, 0x99, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
    ];
    a[15] = 1 + rng.below(250) as u8;
    a
}

fn lan_host(rng: &mut Rng) -> ([u8; 6], [u8; 4]) {
    let n = 20 + rng.below(20) as u8;
    ([0x02, 0x00, 0x5e, 0x10, 0x01, n], [192, 168, 1, n])
}

fn mcast_mac_v4(ip: [u8; 4]) -> [u8; 6] {
    [0x01, 0x00, 0x5e, ip[1] & 0x7f, ip[2], ip[3]]
}

fn mcast_mac_v6(ip: &[u8; 16]) -> [u8; 6] {
    [0x33, 0x33, ip[12], ip[13], ip[14], ip[15]]
}

/// One TCP connection seen from our side: (addresses, our port, their port).
#[derive(Clone, Copy)]
struct Conn(Ip, u16, u16);

struct Gen {
    rng: Rng,
    frames: Vec<Frame>,
    eth: Eth,
    next_port: u16,
}

impl Gen {
    fn push(&mut self, t_ns: u64, data: Vec<u8>) {
        self.frames.push(Frame {
            ts_ns: T0_NS + t_ns,
            linktype: linktype::ETHERNET,
            iface: 0,
            data,
        });
    }

    fn port(&mut self) -> u16 {
        self.next_port = if self.next_port >= 60999 {
            32768
        } else {
            self.next_port + 1
        };
        self.next_port
    }

    fn tcp(&mut self, t: u64, out: bool, c: Conn, flags: u8, payload: &[u8]) {
        let seq = self.rng.next_u32();
        self.tcp_seq(t, out, c, flags, payload, seq);
    }

    fn tcp_seq(&mut self, t: u64, out: bool, c: Conn, flags: u8, payload: &[u8], seq: u32) {
        let Conn(ip, sp, dp) = c;
        let (eth, ip, sp, dp) = if out {
            (self.eth.clone(), ip, sp, dp)
        } else {
            (self.eth.reversed(), ip.reversed(), dp, sp)
        };
        let f = pktgen::frame(
            &eth,
            ip,
            Proto::Tcp {
                sport: sp,
                dport: dp,
                flags,
                seq,
                ack: seq ^ 0x5555,
            },
            payload,
        );
        self.push(t, f);
    }

    fn udp(&mut self, t: u64, out: bool, ip: Ip, sp: u16, dp: u16, payload: &[u8]) {
        let (eth, ip, sp, dp) = if out {
            (self.eth.clone(), ip, sp, dp)
        } else {
            (self.eth.reversed(), ip.reversed(), dp, sp)
        };
        let f = pktgen::frame(
            &eth,
            ip,
            Proto::Udp {
                sport: sp,
                dport: dp,
            },
            payload,
        );
        self.push(t, f);
    }

    /// TCP handshake; returns time after it.
    fn handshake(&mut self, t: u64, ip: Ip, sp: u16, dp: u16, rtt: u64) -> u64 {
        self.tcp(t, true, Conn(ip, sp, dp), tcpflag::SYN, b"");
        self.tcp(
            t + rtt,
            false,
            Conn(ip, sp, dp),
            tcpflag::SYN | tcpflag::ACK,
            b"",
        );
        self.tcp(t + rtt + 30_000, true, Conn(ip, sp, dp), tcpflag::ACK, b"");
        t + rtt + 60_000
    }

    fn close(&mut self, t: u64, ip: Ip, sp: u16, dp: u16, rtt: u64) {
        self.tcp(t, true, Conn(ip, sp, dp), tcpflag::FIN | tcpflag::ACK, b"");
        self.tcp(
            t + rtt,
            false,
            Conn(ip, sp, dp),
            tcpflag::FIN | tcpflag::ACK,
            b"",
        );
        self.tcp(t + rtt + 20_000, true, Conn(ip, sp, dp), tcpflag::ACK, b"");
    }

    /// Round trip to the peer: fixed per region of its address
    /// (`DemoRegion`), so tests know the timing exactly.
    fn rtt_to(&self, ip: Ip) -> u64 {
        let (dst, v6) = match ip {
            Ip::V4 { dst, .. } => {
                let mut a = [0u8; 16];
                a[..4].copy_from_slice(&dst);
                (a, false)
            }
            Ip::V6 { dst, .. } => (dst, true),
        };
        DemoRegion::of(&dst, v6).rtt_us() as u64 * 1000
    }

    fn tls(&mut self, t: u64, bulk: u32) {
        let v6 = self.rng.chance(0.25);
        let ip = if v6 {
            Ip::v6(ME6, server6(&mut self.rng))
        } else {
            Ip::v4(ME, server(&mut self.rng))
        };
        let sp = self.port();
        let rtt = self.rtt_to(ip);
        let mut t = self.handshake(t, ip, sp, 443, rtt);
        let sni = *self.rng.pick(&SITES);
        // Most current clients send a post-quantum key share: the
        // ClientHello no longer fits one segment.
        let pq = self.rng.chance(0.6);
        let spec = pktgen::HelloSpec::chrome_like(sni, pq);
        let ch = pktgen::tls_record(&pktgen::client_hello_msg(&spec, &mut self.rng));
        let c = Conn(ip, sp, 443);
        let seq = self.rng.next_u32();
        let mut off = 0usize;
        for seg in ch.chunks(1448) {
            self.tcp_seq(
                t,
                true,
                c,
                tcpflag::ACK | tcpflag::PSH,
                seg,
                seq.wrapping_add(off as u32),
            );
            off += seg.len();
            t += 20_000;
        }
        t += rtt;
        // ServerHello, ChangeCipherSpec, encrypted extensions/certificate.
        let mut sh = pktgen::tls_record(&pktgen::server_hello_msg(0x0304, &mut self.rng));
        sh.extend_from_slice(&[0x14, 0x03, 0x03, 0x00, 0x01, 0x01]);
        sh.extend_from_slice(&pktgen::tls_app_data(1300 - sh.len(), &mut self.rng));
        let sseq = self.rng.next_u32();
        self.tcp_seq(t, false, c, tcpflag::ACK, &sh, sseq);
        t += 200_000;
        let mut gap = 0;
        for i in 0..bulk {
            let down = !self.rng.chance(0.15);
            let len = if down {
                1448
            } else {
                80 + self.rng.below(500) as usize
            };
            let pl = pktgen::tls_app_data(len, &mut self.rng);
            self.tcp(
                t,
                !down,
                Conn(ip, sp, 443),
                tcpflag::ACK | if i % 7 == 0 { tcpflag::PSH } else { 0 },
                &pl,
            );
            if i % 10 == 9 {
                self.tcp(t + 50_000, down, Conn(ip, sp, 443), tcpflag::ACK, b"");
            }
            gap += 1;
            t += if gap % 64 == 0 {
                rtt
            } else {
                40_000 + self.rng.below(120_000) as u64
            };
        }
        self.close(t + 5_000_000, ip, sp, 443, rtt);
    }

    fn quic(&mut self, t: u64, bulk: u32) {
        let ip = Ip::v4(ME, server(&mut self.rng));
        let sp = self.port();
        let rtt = self.rtt_to(ip);
        // Client Initials with a real (decryptable) ClientHello split over
        // two packets; the server's Initial stays opaque.
        let version = if self.rng.chance(0.2) {
            quic::V2
        } else {
            quic::V1
        };
        let dcid: Vec<u8> = (0..8).map(|_| self.rng.below(256) as u8).collect();
        let sni = *self.rng.pick(&SITES);
        let spec = pktgen::HelloSpec::chrome_quic(sni);
        let dgrams = pktgen::quic_client_initials(version, &dcid, &spec, 2, &mut self.rng);
        for (i, d) in dgrams.iter().enumerate() {
            self.udp(t + i as u64 * 300_000, true, ip, sp, 443, d);
        }
        let p = pktgen::quic_initial(1200, &mut self.rng);
        self.udp(t + rtt, false, ip, sp, 443, &p);
        let mut t = t + rtt + 100_000;
        for _ in 0..bulk {
            let down = !self.rng.chance(0.2);
            let len = if down {
                1250
            } else {
                40 + self.rng.below(200) as usize
            };
            let p = pktgen::quic_short(len, &mut self.rng);
            self.udp(t, !down, ip, sp, 443, &p);
            t += 30_000 + self.rng.below(200_000) as u64;
        }
    }

    fn dns(&mut self, t: u64) {
        let name = *self.rng.pick(&SITES);
        let id = self.rng.next_u32() as u16;
        let sp = self.port();
        let v6 = self.rng.chance(0.2);
        let ip = if v6 {
            let mut gw6 = ME6;
            gw6[15] = 1;
            Ip::v6(ME6, gw6)
        } else {
            Ip::v4(ME, GW)
        };
        let q = pktgen::dns_query(id, name, if v6 { 28 } else { 1 });
        self.udp(t, true, ip, sp, 53, &q);
        let a = server(&mut self.rng);
        let r = match self.rng.below(10) {
            0 => pktgen::dns_nxdomain(id, name),
            1 | 2 => pktgen::dns_response_cname(id, name, "edge.example.net", a),
            _ if v6 => pktgen::dns_response_v6(id, name, server6(&mut self.rng)),
            _ => pktgen::dns_response(id, name, a),
        };
        // The resolver is the gateway on the LAN.
        let d = self.rtt_to(ip);
        self.udp(t + d, false, ip, sp, 53, &r);
    }

    fn mdns(&mut self, t: u64) {
        let (mac, ip) = lan_host(&mut self.rng);
        let names = [
            "_ipp._tcp.local",
            "_googlecast._tcp.local",
            "printer-2f.local",
            "_airplay._tcp.local",
            "_spotify-connect._tcp.local",
        ];
        let name = *self.rng.pick(&names);
        let devices = [
            ("Printer 2F", "_ipp._tcp.local", "printer-2f.local"),
            (
                "Living Room TV",
                "_googlecast._tcp.local",
                "tv-livingroom.local",
            ),
            ("Meeting Room", "_airplay._tcp.local", "meeting-room.local"),
        ];
        let q = if self.rng.chance(0.4) {
            let (inst, svc, host) = *self.rng.pick(&devices);
            pktgen::mdns_announce(inst, svc, host, ip)
        } else {
            pktgen::dns_query(0, name, 12)
        };
        if self.rng.chance(0.7) {
            let dst = [224, 0, 0, 251];
            let f = pktgen::frame(
                &Eth::new(mac, mcast_mac_v4(dst)),
                Ip::v4(ip, dst),
                Proto::Udp {
                    sport: 5353,
                    dport: 5353,
                },
                &q,
            );
            self.push(t, f);
        } else {
            let dst = [0xff, 2, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0xfb];
            let mut src = ME6_LL;
            src[15] = ip[3];
            let f = pktgen::frame(
                &Eth::new(mac, mcast_mac_v6(&dst)),
                Ip::v6(src, dst),
                Proto::Udp {
                    sport: 5353,
                    dport: 5353,
                },
                &q,
            );
            self.push(t, f);
        }
    }

    fn ssdp(&mut self, t: u64) {
        let (mac, ip) = lan_host(&mut self.rng);
        let dst = [239, 255, 255, 250];
        let msg = b"M-SEARCH * HTTP/1.1\r\nHOST: 239.255.255.250:1900\r\nMAN: \"ssdp:discover\"\r\nMX: 2\r\nST: ssdp:all\r\n\r\n";
        let f = pktgen::frame(
            &Eth::new(mac, mcast_mac_v4(dst)),
            Ip::v4(ip, dst),
            Proto::Udp {
                sport: 50000 + ip[3] as u16,
                dport: 1900,
            },
            msg,
        );
        self.push(t, f);
    }

    fn dhcp(&mut self, t: u64) {
        let (mac, ip) = lan_host(&mut self.rng);
        let hosts = ["notebook7", "printer-2f", "phone-anna", "nas-office"];
        let host = *self.rng.pick(&hosts);
        let ty = if self.rng.chance(0.5) { 1 } else { 3 };
        let b = pktgen::dhcp_v4(ty, mac, Some(host), Some("MSFT 5.0"), [0; 4]);
        let f = pktgen::frame(
            &Eth::new(mac, [0xff; 6]),
            Ip::v4([0, 0, 0, 0], [255, 255, 255, 255]),
            Proto::Udp {
                sport: 68,
                dport: 67,
            },
            &b,
        );
        self.push(t, f);
        let ack = pktgen::dhcp_v4(if ty == 1 { 2 } else { 5 }, mac, None, None, ip);
        let f = pktgen::frame(
            &Eth::new(GW_MAC, [0xff; 6]),
            Ip::v4(GW, [255, 255, 255, 255]),
            Proto::Udp {
                sport: 67,
                dport: 68,
            },
            &ack,
        );
        self.push(t + 3_000_000, f);
    }

    fn llmnr(&mut self, t: u64) {
        let (mac, ip) = lan_host(&mut self.rng);
        let dst = [224, 0, 0, 252];
        let q = pktgen::llmnr_query(self.rng.next_u32() as u16, "nas-office");
        let f = pktgen::frame(
            &Eth::new(mac, mcast_mac_v4(dst)),
            Ip::v4(ip, dst),
            Proto::Udp {
                sport: 50000 + ip[3] as u16,
                dport: 5355,
            },
            &q,
        );
        self.push(t, f);
    }

    fn nbns(&mut self, t: u64) {
        let (mac, ip) = lan_host(&mut self.rng);
        let dst = [192, 168, 1, 255];
        let msg = if self.rng.chance(0.5) {
            pktgen::nbns_query("PRINTER-2F", 0x20)
        } else {
            pktgen::nbns_register(&format!("NOTEBOOK{}", ip[3]), 0, ip)
        };
        let f = pktgen::frame(
            &Eth::new(mac, [0xff; 6]),
            Ip::v4(ip, dst),
            Proto::Udp {
                sport: 137,
                dport: 137,
            },
            &msg,
        );
        self.push(t, f);
    }

    /// SMB2 session: share, file open, read (data to us), write.
    /// `encrypted` sends SMB3 transform messages only.
    fn smb(&mut self, t: u64, encrypted: bool) {
        use pktgen::smb;
        let ip = Ip::v4(ME, [192, 168, 1, 5]);
        let sp = self.port();
        let rtt = 300_000;
        let c = Conn(ip, sp, 445);
        let mut t = self.handshake(t, ip, sp, 445, rtt);
        let psh = tcpflag::ACK | tcpflag::PSH;
        if encrypted {
            for i in 0..12 {
                let ct = pktgen::random(200 + self.rng.below(1200) as usize, &mut self.rng);
                self.tcp(t, i % 3 == 0, c, psh, &smb::transform(&ct));
                t += 2_000_000;
            }
            return;
        }
        let files = [
            r"projects\budget-2026.xlsx",
            r"photos\vacation\IMG_0042.jpg",
            r"contracts\lease.pdf",
        ];
        let file = *self.rng.pick(&files);
        self.tcp(t, true, c, psh, &smb::tree_connect_req(4, r"\\nas\data"));
        self.tcp(t + rtt, false, c, psh, &smb::tree_connect_resp(4, 7));
        t += 2 * rtt;
        let fid = 0x0000_0042_0000_0001_u128 | (self.rng.next_u32() as u128) << 64;
        self.tcp(t, true, c, psh, &smb::create_req(5, 7, file));
        self.tcp(t + rtt, false, c, psh, &smb::create_resp(5, 7, fid));
        t += 2 * rtt;
        for i in 0..20u64 {
            self.tcp(t, true, c, psh, &smb::read_req(6 + i, 7, fid));
            t += rtt;
            for _ in 0..8 {
                let d = pktgen::jpeg_chunk(1448, &mut self.rng);
                self.tcp(t, false, c, tcpflag::ACK, &d);
                t += 30_000;
            }
        }
        let body = pktgen::random(1300, &mut self.rng);
        self.tcp(t, true, c, psh, &smb::write_req(40, 7, fid, &body));
        self.close(t + 5_000_000, ip, sp, 445, rtt);
    }

    /// NFSv3 lookup + read, then an NFSv4 OPEN for writing.
    fn nfs(&mut self, t: u64) {
        use pktgen::nfs;
        let ip = Ip::v4(ME, [192, 168, 1, 6]);
        let sp = 700 + self.rng.below(300) as u16;
        let rtt = 300_000;
        let c = Conn(ip, sp, 2049);
        let psh = tcpflag::ACK | tcpflag::PSH;
        let mut t = self.handshake(t, ip, sp, 2049, rtt);
        let root = [0x11u8; 32];
        let dir = [0x22u8; 32];
        let file = [0x33u8; 32];
        self.tcp(t, true, c, psh, &nfs::v3_lookup_call(1, &root, "video"));
        self.tcp(t + rtt, false, c, psh, &nfs::v3_lookup_reply(1, &dir));
        t += 2 * rtt;
        self.tcp(
            t,
            true,
            c,
            psh,
            &nfs::v3_lookup_call(2, &dir, "lecture-2026.mkv"),
        );
        self.tcp(t + rtt, false, c, psh, &nfs::v3_lookup_reply(2, &file));
        t += 2 * rtt;
        for x in 0..10u32 {
            self.tcp(t, true, c, psh, &nfs::v3_read_call(10 + x, &file));
            t += rtt;
            for _ in 0..6 {
                let d = pktgen::random(1448, &mut self.rng);
                self.tcp(t, false, c, tcpflag::ACK, &d);
                t += 25_000;
            }
        }
        let open = nfs::record(&nfs::v4_open_call(99, &["home", "anna"], "memo.odt", 2));
        self.tcp(t, true, c, psh, &open);
    }

    fn ftp(&mut self, t: u64) {
        let ip = Ip::v4(ME, [192, 168, 1, 7]);
        let sp = self.port();
        let rtt = 300_000;
        let c = Conn(ip, sp, 21);
        let psh = tcpflag::ACK | tcpflag::PSH;
        let mut t = self.handshake(t, ip, sp, 21, rtt);
        let lines: [(bool, &[u8]); 8] = [
            (false, b"220 FTP server corp.test ready\r\n"),
            (true, b"USER backup\r\n"),
            (false, b"331 Password required\r\n"),
            (true, b"PASS ********\r\n"),
            (true, b"CWD /backups/2026\r\n"),
            (true, b"RETR database-jan.sql.gz\r\n"),
            (false, b"150 Opening BINARY mode data connection\r\n"),
            (true, b"STOR report-feb.pdf\r\n"),
        ];
        for (out, l) in lines {
            self.tcp(t, out, c, psh, l);
            t += rtt;
        }
    }

    fn rsync(&mut self, t: u64) {
        let ip = Ip::v4(ME, [192, 168, 1, 5]);
        let sp = self.port();
        let rtt = 300_000;
        let c = Conn(ip, sp, 873);
        let psh = tcpflag::ACK | tcpflag::PSH;
        let mut t = self.handshake(t, ip, sp, 873, rtt);
        self.tcp(t, false, c, psh, b"@RSYNCD: 31.0 sha512 sha256 sha1 md5\n");
        self.tcp(
            t + 100_000,
            true,
            c,
            psh,
            b"@RSYNCD: 31.0 sha512 sha256 sha1 md5\n",
        );
        t += rtt;
        self.tcp(t, true, c, psh, b"backups\n");
        self.tcp(t + rtt, false, c, psh, b"@RSYNCD: OK\n");
        t += 2 * rtt;
        self.tcp(
            t,
            true,
            c,
            psh,
            b"--server\0--sender\0-vlogDtpre.iLsfxCIvu\0.\0backups/photos/\0\0",
        );
        t += rtt;
        for _ in 0..30 {
            let d = pktgen::jpeg_chunk(1448, &mut self.rng);
            self.tcp(t, false, c, tcpflag::ACK, &d);
            t += 40_000;
        }
    }

    fn ike(&mut self, t: u64) {
        let ip = Ip::v4(ME, [203, 0, 113, 90]);
        self.udp(t, true, ip, 500, 500, &pktgen::ike_v2(34, true));
        self.udp(
            t + 30_000_000,
            false,
            ip,
            500,
            500,
            &pktgen::ike_v2(34, false),
        );
        let mut auth = vec![0, 0, 0, 0];
        auth.extend_from_slice(&pktgen::ike_v2(35, true));
        self.udp(t + 60_000_000, true, ip, 4500, 4500, &auth);
    }

    fn openvpn(&mut self, t: u64, bulk: u32) {
        let ip = Ip::v4(ME, [198, 51, 100, 44]);
        let sp = self.port();
        self.udp(t, true, ip, sp, 1194, &pktgen::openvpn_reset(true));
        self.udp(
            t + 20_000_000,
            false,
            ip,
            sp,
            1194,
            &pktgen::openvpn_reset(false),
        );
        let mut t = t + 40_000_000;
        for _ in 0..bulk {
            let out = self.rng.chance(0.4);
            let mut p = pktgen::random(100 + self.rng.below(1200) as usize, &mut self.rng);
            p[0] = 9 << 3; // P_DATA_V2
            self.udp(t, out, ip, sp, 1194, &p);
            t += 500_000 + self.rng.below(5_000_000) as u64;
        }
    }

    fn arp(&mut self, t: u64) {
        let (mac, ip) = lan_host(&mut self.rng);
        if self.rng.chance(0.5) {
            self.push(t, pktgen::arp_request(mac, ip, GW));
            self.push(t + 300_000, pktgen::arp_reply(GW_MAC, GW, mac, ip));
        } else {
            let mut target = ip;
            target[3] = 2 + self.rng.below(250) as u8;
            self.push(t, pktgen::arp_request(ME_MAC, ME, target));
        }
    }

    fn ping(&mut self, t: u64) {
        let dst = server(&mut self.rng);
        self.ping_to(t, dst);
    }

    /// Four echo requests one second apart, each answered after the round
    /// trip of the destination's region.
    fn ping_to(&mut self, t: u64, dst: [u8; 4]) {
        let rtt = self.rtt_to(Ip::v4(ME, dst));
        for i in 0..4u64 {
            let mut pl = vec![0u8; 56];
            for (j, b) in pl.iter_mut().enumerate() {
                *b = 0x10 + j as u8;
            }
            let tt = t + i * 1_000_000_000;
            let f = pktgen::frame(
                &self.eth,
                Ip::v4(ME, dst),
                Proto::Icmp { ty: 8, code: 0 },
                &pl,
            );
            self.push(tt, f);
            let f = pktgen::frame(
                &self.eth.reversed(),
                Ip::v4(dst, ME),
                Proto::Icmp { ty: 0, code: 0 },
                &pl,
            );
            self.push(tt + rtt, f);
        }
    }

    fn icmp6_nd(&mut self, t: u64) {
        let mut target = ME6;
        target[15] = 1;
        let dst = [0xff, 2, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1, 0xff, 0, 0, 1];
        let mut pl = vec![0u8; 4];
        pl.extend_from_slice(&target);
        pl.extend_from_slice(&[1, 1]);
        pl.extend_from_slice(&ME_MAC);
        let f = pktgen::frame(
            &Eth::new(ME_MAC, mcast_mac_v6(&dst)),
            Ip::v6(ME6_LL, dst),
            Proto::Icmpv6 { ty: 135, code: 0 },
            &pl,
        );
        self.push(t, f);
    }

    fn ssh(&mut self, t: u64, bulk: u32) {
        let ip = Ip::v4(ME, [192, 168, 1, 5]);
        let sp = self.port();
        let rtt = 300_000;
        let mut t = self.handshake(t, ip, sp, 22, rtt);
        self.tcp(
            t,
            false,
            Conn(ip, sp, 22),
            tcpflag::ACK | tcpflag::PSH,
            b"SSH-2.0-OpenSSH_9.9\r\n",
        );
        self.tcp(
            t + 200_000,
            true,
            Conn(ip, sp, 22),
            tcpflag::ACK | tcpflag::PSH,
            b"SSH-2.0-OpenSSH_9.6p1\r\n",
        );
        t += 1_000_000;
        for _ in 0..bulk {
            let out = self.rng.chance(0.5);
            let len = if out {
                36 + 16 * self.rng.below(3) as usize
            } else {
                52 + 16 * self.rng.below(40) as usize
            };
            let pl = pktgen::random(len, &mut self.rng);
            self.tcp(t, out, Conn(ip, sp, 22), tcpflag::ACK | tcpflag::PSH, &pl);
            t += 50_000_000 + self.rng.below(150_000_000) as u64;
        }
    }

    fn wireguard(&mut self, t: u64, bulk: u32) {
        let ip = Ip::v4(ME, [203, 0, 113, 77]);
        let p = pktgen::wireguard(1, 0, &mut self.rng);
        self.udp(t, true, ip, 51820, 51820, &p);
        let p = pktgen::wireguard(2, 0, &mut self.rng);
        self.udp(t + 25_000_000, false, ip, 51820, 51820, &p);
        let mut t = t + 30_000_000;
        for _ in 0..bulk {
            let out = self.rng.chance(0.4);
            let n = if out {
                64 + self.rng.below(300) as usize
            } else {
                1200 + self.rng.below(200) as usize
            };
            let p = pktgen::wireguard(4, n, &mut self.rng);
            self.udp(t, out, ip, 51820, 51820, &p);
            t += 200_000 + self.rng.below(3_000_000) as u64;
        }
    }

    fn http(&mut self, t: u64, post: bool) {
        let ip = Ip::v4(ME, [192, 168, 1, 8]);
        let sp = self.port();
        let rtt = 300_000;
        let mut t = self.handshake(t, ip, sp, 80, rtt);
        let kind = self.rng.below(3);
        let path = ["/index.html", "/photos/office.jpg", "/api/report.json.gz"][kind as usize];
        let req = if post {
            "POST /api/attendance HTTP/1.1\r\nHost: intranet.corp.test\r\nContent-Type: application/json\r\nContent-Length: 58\r\n\r\n{\"staff\":\"anna\",\"arrival\":\"08:02\",\"depart\":\"16:40\"}".to_string()
        } else {
            format!(
                "GET {path} HTTP/1.1\r\nHost: intranet.corp.test\r\nUser-Agent: bitfrost-fixture/1.0\r\nAccept: */*\r\n\r\n"
            )
        };
        self.tcp(
            t,
            true,
            Conn(ip, sp, 80),
            tcpflag::ACK | tcpflag::PSH,
            req.as_bytes(),
        );
        t += rtt;
        let (ctype, body): (&str, Vec<u8>) = match kind {
            0 => {
                let mut s =
                    String::from("<!doctype html><html><head><title>Intranet</title></head><body>");
                while s.len() < 9000 {
                    s.push_str("<p>Team meeting on Monday at 9:00 in the Bitfrost room. Do not forget the report.</p>\n");
                }
                ("text/html; charset=utf-8", s.into_bytes())
            }
            1 => ("image/jpeg", pktgen::jpeg_chunk(12000, &mut self.rng)),
            _ => {
                let mut v = vec![0x1f, 0x8b, 8, 0, 0, 0, 0, 0, 2, 3];
                // Deflate-like: biased bytes (not uniform).
                for _ in 0..12000 {
                    let r = self.rng.next_u32();
                    v.push(if r & 3 == 0 {
                        (r >> 8) as u8 & 0x3f
                    } else {
                        (r >> 16) as u8
                    });
                }
                ("application/gzip", v)
            }
        };
        let hdr = format!(
            "HTTP/1.1 200 OK\r\nContent-Type: {ctype}\r\nContent-Length: {}\r\n\r\n",
            body.len()
        );
        let mut resp = hdr.into_bytes();
        resp.extend_from_slice(&body);
        for chunk in resp.chunks(1448) {
            self.tcp(t, false, Conn(ip, sp, 80), tcpflag::ACK, chunk);
            t += 60_000;
        }
        self.close(t + 1_000_000, ip, sp, 80, rtt);
    }

    fn high_entropy(&mut self, t: u64, bulk: u32) {
        let ip = Ip::v4(ME, server(&mut self.rng));
        let sp = self.port();
        let dp = 40000 + self.rng.below(2000) as u16;
        let mut t = t;
        for _ in 0..bulk {
            let len = 200 + self.rng.below(1000) as usize;
            let p = pktgen::random(len, &mut self.rng);
            let out = self.rng.chance(0.5);
            self.udp(t, out, ip, sp, dp, &p);
            t += 1_000_000 + self.rng.below(20_000_000) as u64;
        }
    }

    fn scan(&mut self, t: u64) {
        let (mac, ip) = lan_host(&mut self.rng);
        let eth = Eth::new(mac, ME_MAC);
        let back = Eth::new(ME_MAC, mac);
        for (i, port) in (1..=120u16).enumerate() {
            let tt = t + i as u64 * 800_000;
            let sp = 61000 + i as u16;
            let syn = pktgen::frame(
                &eth,
                Ip::v4(ip, ME),
                Proto::Tcp {
                    sport: sp,
                    dport: port,
                    flags: tcpflag::SYN,
                    seq: 1,
                    ack: 0,
                },
                b"",
            );
            self.push(tt, syn);
            let rst = pktgen::frame(
                &back,
                Ip::v4(ME, ip),
                Proto::Tcp {
                    sport: port,
                    dport: sp,
                    flags: tcpflag::RST | tcpflag::ACK,
                    seq: 0,
                    ack: 2,
                },
                b"",
            );
            self.push(tt + 100_000, rst);
        }
    }

    fn vlan(&mut self, t: u64) {
        let eth = Eth {
            vlan: vec![20],
            ..self.eth.clone()
        };
        let q = pktgen::dns_query(0x77, "printer.corp.test", 1);
        let f = pktgen::frame(
            &eth,
            Ip::v4([10, 20, 0, 5], [10, 20, 0, 1]),
            Proto::Udp {
                sport: 41000,
                dport: 53,
            },
            &q,
        );
        self.push(t, f);
    }

    fn lldp(&mut self, t: u64) {
        let mut f = vec![0x01, 0x80, 0xc2, 0, 0, 0x0e];
        f.extend_from_slice(&GW_MAC);
        f.extend_from_slice(&[0x88, 0xcc]);
        f.extend_from_slice(&[0x02, 0x07, 0x04]);
        f.extend_from_slice(&GW_MAC);
        f.extend_from_slice(&[0x04, 0x03, 0x05, b'g', b'1', 0x06, 0x02, 0x00, 0x78, 0, 0]);
        f.resize(60, 0);
        self.push(t, f);
    }
}

/// A busy office machine: every traffic class of SPEC 3.1 that is visible
/// on a normal interface. `rate` scales the number of sessions.
pub fn office(seed: u64, seconds: f64, rate: f64) -> Vec<Frame> {
    let mut g = Gen {
        rng: Rng::new(seed),
        frames: Vec::new(),
        eth: Eth::new(ME_MAC, GW_MAC),
        next_port: 40000,
    };
    let end = (seconds * 1e9) as u64;
    // (sessions per second, generator)
    type F = fn(&mut Gen, u64);
    let kinds: [(f64, F); 22] = [
        (1.2, |g, t| {
            let b = 8 + g.rng.below(60);
            g.tls(t, b)
        }),
        (0.25, |g, t| {
            let b = 200 + g.rng.below(400);
            g.tls(t, b)
        }),
        (0.4, |g, t| {
            let b = 20 + g.rng.below(200);
            g.quic(t, b)
        }),
        (3.0, |g, t| g.dns(t)),
        (0.8, |g, t| g.mdns(t)),
        (0.25, |g, t| g.ssdp(t)),
        (0.08, |g, t| g.dhcp(t)),
        (1.0, |g, t| g.arp(t)),
        (0.15, |g, t| g.ping(t)),
        (0.3, |g, t| g.icmp6_nd(t)),
        (0.3, |g, t| {
            let post = g.rng.chance(0.25);
            g.http(t, post)
        }),
        (0.25, |g, t| {
            let b = 10 + g.rng.below(30);
            g.high_entropy(t, b)
        }),
        (0.3, |g, t| g.vlan(t)),
        (0.03, |g, t| g.lldp(t)),
        (0.04, |g, t| g.scan(t)),
        (0.15, |g, t| g.llmnr(t)),
        (0.15, |g, t| g.nbns(t)),
        (0.05, |g, t| g.smb(t, false)),
        (0.03, |g, t| g.smb(t, true)),
        (0.04, |g, t| g.ftp(t)),
        (0.04, |g, t| g.ike(t)),
        (0.0, |_, _| {}),
    ];
    // Long-lived sessions from the start.
    g.ssh(50_000_000, (seconds * 4.0) as u32 + 4);
    g.wireguard(120_000_000, (seconds * 60.0) as u32 + 20);
    g.tls(10_000_000, 30);
    g.quic(20_000_000, 40);
    g.http(200_000_000, false);
    g.http(1_300_000_000, true);
    g.high_entropy(300_000_000, 20);
    g.arp(5_000_000);
    g.ping(30_000_000);
    // One peer per RTT region (CZ, EU, US, Asia), so the RTT tests and the
    // Planetarium always see every distance band.
    for (i, dst) in [
        [192, 0, 2, 10],
        [198, 51, 100, 10],
        [203, 0, 113, 10],
        [203, 0, 113, 200],
    ]
    .into_iter()
    .enumerate()
    {
        g.ping_to(40_000_000 + i as u64 * 7_000_000, dst);
    }
    g.dns(1_000_000);
    g.mdns(2_000_000);
    g.smb(400_000_000, false);
    g.nfs(600_000_000);
    g.ftp(700_000_000);
    g.rsync(800_000_000);
    g.llmnr(900_000_000);
    g.nbns(950_000_000);
    g.dhcp(1_000_000_000);
    g.ike(1_100_000_000);
    g.openvpn(1_200_000_000, (seconds * 10.0) as u32 + 10);
    if seconds >= 3.0 {
        g.scan(1_500_000_000);
        g.smb(2_500_000_000, true);
    }
    for &(per_s, f) in &kinds {
        if per_s <= 0.0 {
            continue;
        }
        let mean = 1e9 / (per_s * rate.max(1e-3));
        let mut t = g.rng.exp(mean) as u64;
        while t < end {
            f(&mut g, t);
            t += g.rng.exp(mean).max(1.0) as u64;
        }
    }
    let mut frames = g.frames;
    frames.retain(|f| f.ts_ns < T0_NS + end);
    frames.sort_by_key(|f| f.ts_ns);
    frames
}

/// Write frames as classic pcap (Ethernet, ns timestamps), cut by the
/// snaplen policy.
pub fn write_pcap(path: &Path, frames: &[Frame]) -> Result<()> {
    let mut w = PcapWriter::create(path, linktype::ETHERNET, MAX_CAPTURED)?;
    for f in frames {
        w.write(f.ts_ns, captured(f.linktype, &f.data), f.data.len() as u32)?;
    }
    w.finish()?;
    Ok(())
}

/// Encode frames as classic pcap in memory.
pub fn pcap_bytes(frames: &[Frame]) -> Vec<u8> {
    let mut w = PcapWriter::new(Vec::new(), linktype::ETHERNET, MAX_CAPTURED).expect("vec write");
    for f in frames {
        w.write(f.ts_ns, captured(f.linktype, &f.data), f.data.len() as u32)
            .expect("vec write");
    }
    w.finish().expect("vec write")
}

/// User name and password of the login fixtures.
pub const LOGIN_USER: &str = "demo-user";
pub const LOGIN_PASS: &str = "not-a-real-password";

/// Conversations one after another, a pause between them.
fn chain(cases: impl IntoIterator<Item = Vec<bitfrost_core::watchgen::Timed>>) -> Vec<Frame> {
    let mut t0 = T0_NS;
    let mut out = Vec::new();
    for frames in cases {
        let end = frames.iter().map(|f| f.0).max().unwrap_or(0);
        out.extend(frames.into_iter().map(|(t, data)| Frame {
            ts_ns: t0 + t,
            linktype: linktype::ETHERNET,
            iface: 0,
            data,
        }));
        t0 += end + 2_000_000_000;
    }
    out
}

/// Unencrypted logins of every protocol, then encrypted and anonymous
/// look-alikes (`bitfrost_core::watchgen::logins`).
pub fn cleartext_logins(user: &str, pass: &str) -> Vec<Frame> {
    chain(
        bitfrost_core::watchgen::logins(user, pass)
            .into_iter()
            .map(|c| c.frames),
    )
}

/// DNS tunnels (`tunnels`), or the look-alikes that must stay quiet with
/// the default settings.
pub fn dns_cases(tunnels: bool) -> Vec<Frame> {
    chain(
        bitfrost_core::watchgen::dns()
            .into_iter()
            .filter(|c| c.want.is_some() == tunnels && c.ignore.is_none())
            .map(|c| c.frames),
    )
}

/// A pcapng with two interfaces: Ethernet (µs) and a raw-IP tunnel (ns),
/// big endian, with an unknown block in between.
pub fn pcapng_two_ifaces(seed: u64) -> Vec<u8> {
    let frames = office(seed, 2.0, 0.5);
    let mut w = PcapNgWriter::new(Vec::new(), true).expect("vec write");
    let eth = w
        .add_interface(linktype::ETHERNET as u16, MAX_CAPTURED, "eth0", 6)
        .expect("vec write");
    let tun = w
        .add_interface(linktype::RAW as u16, MAX_CAPTURED, "wg0", 9)
        .expect("vec write");
    w.write_custom(0x0000_0bad, b"custom block")
        .expect("vec write");
    for (i, f) in frames.iter().enumerate() {
        w.write(
            eth,
            f.ts_ns,
            captured(f.linktype, &f.data),
            f.data.len() as u32,
        )
        .expect("vec write");
        // Every 5th IPv4/IPv6 frame also appears on the tunnel without L2.
        if i % 5 == 0 && f.data.len() > 14 && matches!(f.data[12..14], [0x08, 0x00] | [0x86, 0xdd])
        {
            let ip = &f.data[14..];
            w.write(
                tun,
                f.ts_ns + 1,
                captured(linktype::RAW, ip),
                ip.len() as u32,
            )
            .expect("vec write");
        }
    }
    w.finish().expect("vec write")
}

/// Linux cooked v2 capture (as `tcpdump -i any` writes), one of each kind.
pub fn sll2_pcap(seed: u64) -> Vec<u8> {
    let frames = office(seed, 1.0, 0.5);
    let mut w = PcapWriter::new(Vec::new(), linktype::LINUX_SLL2, SNAPLEN).expect("vec write");
    for f in &frames {
        if f.data.len() <= 14 {
            continue;
        }
        let et = u16::from_be_bytes([f.data[12], f.data[13]]);
        if et == 0x8100 {
            continue;
        }
        let out = f.data[6..12] == ME_MAC;
        let pkttype = if out {
            4
        } else if f.data[0] & 1 == 1 {
            if f.data[..6] == [0xff; 6] { 1 } else { 2 }
        } else {
            0
        };
        let cooked = pktgen::sll2(pkttype, et, &f.data[14..]);
        w.write(f.ts_ns, &cooked, cooked.len() as u32)
            .expect("vec write");
    }
    w.finish().expect("vec write")
}
