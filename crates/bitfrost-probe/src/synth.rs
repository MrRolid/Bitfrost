//! Synthetic traffic generator for `bitfrost demo` and `bitfrost snapshot`.
//!
//! Produces believable events of every class from SPEC 3.1 (plaintext, TLS,
//! QUIC, VPN, SSH, media, unknown high entropy, broadcast/discovery, ICMP,
//! disk read/write, anomalies) together with the decoded strings a real
//! classifier would extract (DNS names, SNI, device names, banners...).
//!
//! The generator is a pure function of its seed and the simulated time, so a
//! snapshot rendered with the same seed and frame count is reproducible.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use bitfrost_core::markup as mk;
use bitfrost_core::{
    DemoRegion, DnsAnswer, DnsSample, Event, FlowRecord, NameKind, PAYLOAD_SAMPLE_MAX,
    PayloadSample, Rng, RttStats, SourceInfo, SourceKind, StrKind, StringEvent, VisualClass, class,
    flags, kind, l7,
};

use bitfrost_core::classifier::{Classifier, Config, RawPacket};
use bitfrost_core::parse::{self, linktype};
use bitfrost_core::pktgen::{self, Ip, Proto};
use bitfrost_core::watch::WatchConfig;
use bitfrost_core::watchgen::{Conn, tunnel_pair};

use crate::feed::{self, Feed, FeedSink};

pub const SOURCE_NET: u8 = 0;
pub const SOURCE_DISK: u8 = 1;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Profile {
    Http,
    Dns,
    Mdns,
    Ssdp,
    Dhcp,
    Tls,
    Quic,
    WireGuard,
    Ipsec,
    OpenVpn,
    Ssh,
    Media,
    HighEntropy,
    Ntp,
    Arp,
    Icmp,
    DiskRead,
    DiskWrite,
    Scan,
    /// Regular beacon: one small TLS packet every [`BEACON_PERIOD_NS`]
    /// (malware call-home, but also monitoring agents).
    Beacon,
}

/// A flow with traffic reports a new RTT sample this often.
pub const RTT_EVERY_NS: u64 = 5_000_000_000;

/// Beacon period: exactly 5 s, so it draws a row of dots in the Waterfall.
pub const BEACON_PERIOD_NS: u64 = 5_000_000_000;
/// An unusual port (not one of the Waterfall's service lanes), so its dots
/// stand alone on the logarithmic part of the port axis.
pub const BEACON_PORT: u16 = 1337;

/// `--traffic` levels: multiplier of the spawn and packet rates.
pub const TRAFFIC_LOAD: [f32; 4] = [0.0, 0.3, 1.0, 2.5];
pub const DEFAULT_TRAFFIC: u8 = 2;

/// Spawn rates (new flows per second at intensity 1.0).
const SPAWN: &[(Profile, f32)] = &[
    (Profile::Tls, 2.2),
    (Profile::Quic, 1.0),
    (Profile::Dns, 3.5),
    (Profile::Http, 0.35),
    (Profile::Mdns, 0.35),
    (Profile::Ssdp, 0.08),
    (Profile::Dhcp, 0.04),
    (Profile::Media, 0.12),
    (Profile::HighEntropy, 0.18),
    (Profile::Ntp, 0.05),
    (Profile::Arp, 0.45),
    (Profile::Icmp, 0.12),
    (Profile::OpenVpn, 0.02),
    (Profile::DiskRead, 0.6),
    (Profile::DiskWrite, 0.5),
];

struct SFlow {
    id: u32,
    profile: Profile,
    source_id: u8,
    base_pps: f32,
    acc: f64,
    age: f64,
    life: f64,
    packets: u64,
    src_port: u16,
    dst_port: u16,
    /// Bytes streamed into payload samples (readable flows spell text).
    text: Vec<u8>,
    cursor: usize,
    /// Fraction of packets that are outbound.
    out_ratio: f32,
    /// Burst: multiplier and remaining seconds.
    burst: f32,
    burst_left: f64,
    handshake_done: bool,
    persistent: bool,
    /// Payload packets so far (PayloadSample cadence).
    payload_seq: u32,
    /// RTT samples reported so far and the clock of the last one.
    rtt: RttStats,
    rtt_ns: u64,
}

pub struct Synth {
    rng: Rng,
    now_ns: u64,
    flows: Vec<SFlow>,
    next_id: u32,
    intensity: f32,
    /// Traffic level 0..=3 (0 = no new flows, the existing ones end).
    traffic: u8,
    next_scan_ns: u64,
    /// `--scan`: frequent scans across the whole port range.
    wide_scan: bool,
    next_beacon_ns: u64,
    next_unknown_mac_ns: u64,
    /// The gateway's own ARP (keeps it active for the ARP detector).
    next_gw_arp_ns: u64,
    /// Staged Watcher episodes: ARP spoofing, rogue DHCP, LLMNR poisoning.
    next_arp_spoof_ns: u64,
    next_rogue_dhcp_ns: u64,
    next_llmnr_ns: u64,
    /// The colleague's laptop: back from lunch at this time, then a few
    /// frames while it is in the office.
    next_lunch_ns: u64,
    laptop_frames: Vec<u64>,
    /// An unencrypted FTP login, a DNS tunnel: frames to send (latest
    /// first), each through the whole classifier.
    next_ftp_login_ns: u64,
    next_tunnel_ns: u64,
    real_frames: Vec<(u64, Vec<u8>)>,
    next_flush_ns: u64,
    /// Flows created in `new()` (no sink yet) still need their records.
    unannounced: Vec<u32>,
    /// The real anomaly detectors (SCENES 0.1): the staged scan and the
    /// unknown MAC are built as real frames and only marked when these
    /// find them. The classifier around them decodes the attacks that
    /// need it (flow records, DNS messages) from the same frames.
    cls: Box<Classifier>,
}

/// Flow ids of the frames that go through the classifier: apart from the
/// synthetic flows' ids.
const REAL_FLOWS: u32 = 0x2000_0000;

/// Passes the classifier's output on with its own flow ids.
struct RealOut<'a>(&'a mut FeedSink);

impl bitfrost_core::Output for RealOut<'_> {
    fn string(&mut self, mut s: StringEvent) {
        s.flow_id |= REAL_FLOWS;
        self.0.push_string(s);
    }
    fn flow(&mut self, mut r: FlowRecord) {
        r.flow_id |= REAL_FLOWS;
        self.0.push_flow(r);
    }
    fn payload_seen(&mut self) {
        self.0.payload_seen();
    }
    fn payload(&mut self, mut p: PayloadSample) {
        p.flow_id |= REAL_FLOWS;
        self.0.push_payload(p);
    }
    fn dns(&mut self, mut d: DnsSample) {
        d.flow_id |= REAL_FLOWS;
        self.0.push_dns(d);
    }
}

/// The office demo's gateway (its frame starts the detector's learning).
const GW_MAC: [u8; 6] = [0x00, 0x1b, 0x21, 0x3a, 0x4f, 0x01];
const GW_IP: [u8; 4] = [192, 168, 1, 1];
/// This workstation (the capturing host, 192.168.1.10).
const ME_MAC: [u8; 6] = [0x00, 0x1b, 0x21, 0x3a, 0x4f, 0x0a];
/// A compromised workstation: poisons the gateway's ARP entry and answers
/// LLMNR questions for names it does not own.
const EVIL_MAC: [u8; 6] = [0x00, 0x14, 0x22, 0x6d, 0x31, 0x07];
const EVIL_IP: [u8; 4] = [192, 168, 1, 77];
/// A workstation that asks (the victim).
const WS_MAC: [u8; 6] = [0x00, 0x14, 0x22, 0x41, 0x0a, 0x12];
const WS_IP: [u8; 4] = [192, 168, 1, 42];
/// A travel router someone plugged in: its own DHCP server.
const ROGUE_MAC: [u8; 6] = [0x94, 0x83, 0xc4, 0x2e, 0x51, 0x09];
const ROGUE_IP: [u8; 4] = [192, 168, 8, 1];
/// A colleague's laptop: in the office while the detector learns, out for
/// lunch, back after [`OFFICE_RETURN_NS`] (the demo's compressed lunch
/// break: two hours become two minutes).
const LAPTOP_MAC: [u8; 6] = [0x00, 0x14, 0x22, 0x5b, 0x3c, 0x19];
const LAPTOP_IP: [u8; 4] = [192, 168, 1, 58];
const LAPTOP_HOST: &str = "dana-laptop";
/// `[watch.return] absent_after` of the office demo.
pub const OFFICE_RETURN_NS: u64 = 120_000_000_000;
/// First return of the laptop, then one per lunch cycle.
pub const OFFICE_LUNCH_BACK_NS: u64 = 140_000_000_000;
const OFFICE_LUNCH_CYCLE_NS: u64 = 300_000_000_000;
/// An old file server that only speaks plain FTP.
const FILES_MAC: [u8; 6] = [0x00, 0x14, 0x22, 0x0c, 0x77, 0x1e];
const FILES_IP: [u8; 4] = [192, 168, 1, 30];
/// The domain of the staged DNS tunnel.
const TUNNEL_DOMAIN: &str = "example.net";
/// Questions per tunnel episode and their distance.
const TUNNEL_QUESTIONS: u16 = 300;
const TUNNEL_STEP_NS: u64 = 250_000_000;
/// Scanner and target of the staged port scan.
const SCAN_SRC: [u8; 4] = [10, 13, 37, 66];
const SCAN_DST: [u8; 4] = [192, 168, 1, 20];
/// The laptop's DHCP renewal from its address, with its host name.
fn laptop_dhcp() -> Vec<u8> {
    let req = pktgen::dhcp_v4(3, LAPTOP_MAC, Some(LAPTOP_HOST), Some("MSFT 5.0"), [0; 4]);
    pktgen::frame(
        &pktgen::Eth::new(LAPTOP_MAC, GW_MAC),
        Ip::v4(LAPTOP_IP, GW_IP),
        Proto::Udp {
            sport: 68,
            dport: 67,
        },
        &req,
    )
}

/// The office demo learns its devices for 15 s (the default is 120 s), so
/// the first unknown MAC (21 s) is reported in a short demo.
pub const OFFICE_LEARN_NS: u64 = 15_000_000_000;

const DOMAINS: &[&str] = &[
    "github.com",
    "api.github.com",
    "crates.io",
    "static.crates.io",
    "docs.rs",
    "www.search.example",
    "login.microsoftonline.com",
    "outlook.office365.com",
    "teams.microsoft.com",
    "www.google.com",
    "fonts.gstatic.com",
    "youtube.com",
    "i.ytimg.com",
    "rr3---sn-2gb7sn7k.googlevideo.com",
    "slack.com",
    "wss-primary.slack.com",
    "update.code.visualstudio.com",
    "deb.debian.org",
    "security.debian.org",
    "registry.npmjs.org",
    "pypi.org",
    "files.pythonhosted.org",
    "cdn.jsdelivr.net",
    "en.wikipedia.org",
    "upload.wikimedia.org",
    "connectivity-check.ubuntu.com",
    "time.cloudflare.com",
    "ocsp.digicert.com",
    "news.ycombinator.com",
    "intranet.corp.local",
    "jira.corp.local",
    "gitlab.corp.local",
    "grafana.corp.local",
    "api.anthropic.com",
    "claude.ai",
    "www.dailynews.example",
    "maps.example",
];

/// Names the office also asks for that do not resolve the usual way:
/// NXDOMAIN (WPAD / ISATAP probes, a typo) or a CNAME chain.
const DNS_ODD: &[&str] = &[
    "wpad.corp.local",
    "isatap.corp.local",
    "githbu.com",
    "cdn.jsdelivr.net",
    "outlook.office365.com",
];

/// The office resolver's answer for a name: (qtype, rcode, answers).
/// A pure function of the name (same question, same answer).
pub fn office_dns_answer(name: &str) -> (u16, u8, Vec<DnsAnswer>) {
    let h = name.bytes().fold(0x811c_9dc5u32, |h, b| {
        (h ^ b as u32).wrapping_mul(0x0100_0193)
    });
    let local = name.ends_with(".local");
    // Internal hosts are asked for IPv6 too, and have none (NODATA).
    let qtype = if local && h % 3 == 0 { 28 } else { 1 };
    if matches!(name, "wpad.corp.local" | "isatap.corp.local" | "githbu.com") {
        return (qtype, 3, Vec::new());
    }
    if qtype == 28 {
        return (qtype, 0, Vec::new());
    }
    const TTLS: [u32; 6] = [20, 45, 60, 120, 300, 3600];
    let ttl = if local {
        600
    } else {
        TTLS[(h >> 4) as usize % TTLS.len()]
    };
    let addr = if local {
        std::net::Ipv4Addr::new(192, 168, 1, 10 + (h % 40) as u8)
    } else {
        std::net::Ipv4Addr::new(198, 51, 100, 1 + (h % 250) as u8)
    };
    let cname = |from: &str, to: &str, ttl: u32| DnsAnswer {
        name: from.into(),
        rtype: 5,
        ttl,
        target: Some(to.into()),
        addr: None,
    };
    let a = |n: &str, ttl: u32| DnsAnswer {
        name: n.into(),
        rtype: 1,
        ttl,
        target: None,
        addr: Some(addr.into()),
    };
    let chain: &[&str] = match name {
        "cdn.jsdelivr.net" => &["cdn.jsdelivr.net.cdn.cloudflare.net"],
        "outlook.office365.com" => &["outlook.ha.office365.com", "outlook.ms-acdc.office.com"],
        "fonts.gstatic.com" => &["gstaticadssl.l.google.com"],
        "upload.wikimedia.org" => &["upload.eqiad.wikimedia.org"],
        "www.dailynews.example" => &["dailynews.example.edgekey.net"],
        _ => &[],
    };
    let mut answers = Vec::new();
    let mut prev = name;
    for c in chain {
        answers.push(cname(prev, c, 300));
        prev = c;
    }
    answers.push(a(prev, ttl));
    (qtype, 0, answers)
}

const QUIC_DOMAINS: &[&str] = &[
    "www.google.com",
    "youtube.com",
    "rr5---sn-2gb7sn7d.googlevideo.com",
    "www.youtube.com",
    "play.google.com",
    "cloudflare-quic.com",
    "www.facebook.com",
    "fonts.googleapis.com",
];

const DEVICES: &[&str] = &[
    "Brother HL-L2350DW._ipp._tcp.local",
    "Living-Room-TV._googlecast._tcp.local",
    "iPhone-Anna._companion-link._tcp.local",
    "NAS-Synology._smb._tcp.local",
    "HP-LaserJet-M404._printer._tcp.local",
    "meeting-room-3._airplay._tcp.local",
    "Sonos-Kitchen._sonos._tcp.local",
    "esp32-thermo._http._tcp.local",
    "Pixel-8._adb-tls-connect._tcp.local",
];

const SSDP: &[&str] = &[
    "urn:schemas-upnp-org:device:MediaRenderer:1",
    "urn:dial-multiscreen-org:service:dial:1",
    "upnp:rootdevice  SERVER: Linux/5.10 UPnP/1.0 MiniDLNA/1.3",
    "urn:schemas-upnp-org:device:InternetGatewayDevice:1",
];

const DHCP: &[&str] = &[
    "DESKTOP-7Q2K1MV  vendor MSFT 5.0",
    "macbook-peter  vendor dhcpcd-10.0.6",
    "android-5f2c91a7e3  vendor android-dhcp-14",
    "raspberrypi  vendor udhcp 1.36.1",
    "printer-2f  vendor Brother",
];

const HTTP_TEXT: &[&str] = &[
    "GET /api/v1/status HTTP/1.1\r\nHost: grafana.corp.local\r\nUser-Agent: curl/8.11.1\r\nAccept: */*\r\n\r\n",
    "GET /index.html HTTP/1.1\r\nHost: printer-2f.local\r\nConnection: keep-alive\r\n\r\nHTTP/1.1 200 OK\r\nServer: Brother/1.00\r\nContent-Type: text/html\r\n\r\n<html><head><title>Status</title></head>",
    "POST /ingest HTTP/1.1\r\nHost: telemetry.corp.local\r\nContent-Type: application/json\r\n\r\n{\"host\":\"build-07\",\"load\":0.42,\"temp\":51}",
    "GET /debian/dists/trixie/InRelease HTTP/1.1\r\nHost: deb.debian.org\r\nUser-Agent: Debian APT-HTTP/1.3 (3.0.3)\r\n\r\n",
    "HTTP/1.1 301 Moved Permanently\r\nLocation: https://intranet.corp.local/\r\nContent-Length: 0\r\n\r\n",
];

const HTTP_URLS: &[&str] = &[
    "GET http://grafana.corp.local/api/v1/status",
    "GET http://printer-2f.local/index.html",
    "POST http://telemetry.corp.local/ingest",
    "GET http://deb.debian.org/debian/dists/trixie/InRelease",
    "GET http://camera-gate.local/mjpeg",
    "GET http://intranet.corp.local/ -> 301",
];

const SSH_BANNERS: &[&str] = &[
    "SSH-2.0-OpenSSH_9.9p1 Debian-3",
    "SSH-2.0-OpenSSH_10.0",
    "SSH-2.0-dropbear_2024.86",
];

const PROCS_R: &[&str] = &[
    "firefox",
    "cargo",
    "rustc",
    "postgres",
    "code",
    "rg",
    "updatedb",
    "tracker-miner",
];
const PROCS_W: &[&str] = &[
    "postgres",
    "cargo",
    "systemd-journal",
    "firefox",
    "rsync",
    "dockerd",
    "pg_wal",
];

const LOG_TEXT: &str = "Nov 24 09:14:02 build-07 systemd[1]: Started session-42.scope - Session 42 of User alex. kernel: nvme0n1: p1 p2 p3 ";

impl Synth {
    pub fn new(seed: u64, intensity: f32) -> Synth {
        Synth::with_traffic(seed, intensity, DEFAULT_TRAFFIC)
    }

    /// `traffic`: 0 = silence (no new flows; the warm-start flows end within
    /// half a second), 1 = quiet office, 2 = normal (default), 3 = busy.
    pub fn with_traffic(seed: u64, intensity: f32, traffic: u8) -> Synth {
        let mut s = Synth {
            rng: Rng::new(seed),
            now_ns: 0,
            flows: Vec::new(),
            next_id: 1,
            intensity: intensity.max(0.01),
            traffic: traffic.min(3),
            next_scan_ns: 9_000_000_000,
            wide_scan: false,
            next_beacon_ns: 1_000_000_000,
            next_unknown_mac_ns: 21_000_000_000,
            next_gw_arp_ns: 5_000_000_000,
            next_arp_spoof_ns: 33_000_000_000,
            next_rogue_dhcp_ns: 47_000_000_000,
            next_llmnr_ns: 61_000_000_000,
            next_lunch_ns: OFFICE_LUNCH_BACK_NS,
            laptop_frames: Vec::new(),
            next_ftp_login_ns: 75_000_000_000,
            next_tunnel_ns: 62_000_000_000,
            real_frames: Vec::new(),
            next_flush_ns: 2_000_000_000,
            unannounced: Vec::new(),
            cls: Box::new(office_classifier(WatchConfig {
                learn_ns: OFFICE_LEARN_NS,
                // An office network documents its gateway and DHCP server.
                gateway: Some(GW_IP),
                dhcp_servers: vec![GW_IP],
                ret: bitfrost_core::watch::ReturnConfig {
                    absent_ns: OFFICE_RETURN_NS,
                    ..Default::default()
                },
                ..WatchConfig::default()
            })),
        };
        // The devices the detector sees while it learns: the gateway, the
        // workstations of the staged episodes.
        for (mac, ip) in [
            (GW_MAC, GW_IP),
            (EVIL_MAC, EVIL_IP),
            (WS_MAC, WS_IP),
            (LAPTOP_MAC, LAPTOP_IP),
            (FILES_MAC, FILES_IP),
        ] {
            let f = pktgen::arp_request(mac, ip, SCAN_DST);
            if let Ok(p) = parse::parse(linktype::ETHERNET, &f, f.len() as u32) {
                s.cls.watch.check(&p, 0);
            }
        }
        // The laptop renews its lease (with its host name) before lunch.
        let f = laptop_dhcp();
        if let Ok(p) = parse::parse(linktype::ETHERNET, &f, f.len() as u32) {
            s.cls.watch.check(&p, 0);
        }
        let _ = s.cls.watch.drain_notes().count();
        // Long-lived background flows: VPN tunnels and an SSH session.
        s.spawn(Profile::WireGuard);
        s.spawn(Profile::Ipsec);
        s.spawn(Profile::Ssh);
        s.spawn(Profile::Beacon);
        // Warm start: a few flows already running.
        for _ in 0..6 {
            s.spawn(Profile::Tls);
        }
        s.spawn(Profile::Quic);
        s.spawn(Profile::DiskRead);
        s.spawn(Profile::DiskWrite);
        s.spawn(Profile::Http);
        s.unannounced = s.flows.iter().map(|f| f.id).collect();
        s
    }

    /// `--scan`: a port scan across the whole range 2 s after the start and
    /// then every 15 s (the default demo scans the low ports every ~30 s).
    pub fn with_scan(mut self, on: bool) -> Synth {
        self.wide_scan = on;
        if on {
            self.next_scan_ns = 2_000_000_000;
        }
        self
    }

    pub fn now_ns(&self) -> u64 {
        self.now_ns
    }

    pub fn active_flows(&self) -> usize {
        self.flows.len()
    }

    pub fn traffic(&self) -> u8 {
        self.traffic
    }

    /// Global load modulation: slow waves plus the configured intensity.
    fn load(&self) -> f32 {
        let t = self.now_ns as f64 * 1e-9;
        let w = 0.8
            + 0.3 * (t * std::f64::consts::TAU / 47.0).sin()
            + 0.15 * (t * std::f64::consts::TAU / 13.0).sin();
        self.intensity * TRAFFIC_LOAD[self.traffic as usize] * w as f32
    }

    /// Advance simulated time to `until_ns`, emitting events into `sink`.
    pub fn advance(&mut self, until_ns: u64, sink: &mut FeedSink) {
        const STEP: u64 = 5_000_000; // 5 ms
        for id in std::mem::take(&mut self.unannounced) {
            if let Some(f) = self.flows.iter().find(|f| f.id == id) {
                let text = String::from_utf8_lossy(&f.text).into_owned();
                if let Some(rec) = self.flow_record(f, &text) {
                    sink.push_flow(rec);
                }
            }
        }
        while self.now_ns < until_ns {
            let step = (until_ns - self.now_ns).min(STEP);
            self.step(step, sink);
            self.now_ns += step;
        }
    }

    fn step(&mut self, step_ns: u64, sink: &mut FeedSink) {
        let dt = step_ns as f64 * 1e-9;
        let load = self.load();
        if self.traffic == 0 {
            // Silence: nothing new; every running flow ends (TCP with FIN)
            // within half a second.
            for f in self.flows.iter_mut() {
                f.persistent = false;
                f.life = f.life.min(f.age + 0.5);
            }
            self.step_flows(dt, step_ns, load, sink);
            return;
        }

        for &(p, rate) in SPAWN {
            if self.rng.chance((rate * load) * dt as f32) {
                let id = self.spawn(p);
                self.on_flow_start(id, sink);
            }
        }
        // Keep the persistent flows alive.
        for p in [
            Profile::WireGuard,
            Profile::Ipsec,
            Profile::Ssh,
            Profile::Beacon,
        ] {
            if !self.flows.iter().any(|f| f.profile == p) {
                let id = self.spawn(p);
                self.on_flow_start(id, sink);
            }
        }
        if self.now_ns >= self.next_scan_ns {
            self.next_scan_ns = if self.wide_scan {
                self.now_ns + 15_000_000_000
            } else {
                self.now_ns + 28_000_000_000 + self.rng.below(15_000) as u64 * 1_000_000
            };
            let id = self.spawn(Profile::Scan);
            self.on_flow_start(id, sink);
        }
        if self.now_ns >= self.next_unknown_mac_ns {
            self.next_unknown_mac_ns =
                self.now_ns + 40_000_000_000 + self.rng.below(30_000) as u64 * 1_000_000;
            self.unknown_mac(sink);
        }
        if self.now_ns >= self.next_gw_arp_ns {
            self.next_gw_arp_ns = self.now_ns + 20_000_000_000;
            let f = pktgen::arp_request(GW_MAC, GW_IP, WS_IP);
            self.staged(Profile::Arp, &[f], sink);
        }
        if self.now_ns >= self.next_arp_spoof_ns {
            self.next_arp_spoof_ns =
                self.now_ns + 55_000_000_000 + self.rng.below(20_000) as u64 * 1_000_000;
            self.arp_spoof(sink);
        }
        if self.now_ns >= self.next_rogue_dhcp_ns {
            self.next_rogue_dhcp_ns =
                self.now_ns + 70_000_000_000 + self.rng.below(20_000) as u64 * 1_000_000;
            self.rogue_dhcp(sink);
        }
        if self.now_ns >= self.next_llmnr_ns {
            self.next_llmnr_ns =
                self.now_ns + 65_000_000_000 + self.rng.below(20_000) as u64 * 1_000_000;
            self.llmnr_poison(sink);
        }
        if self.now_ns >= self.next_lunch_ns {
            // Back from lunch: the lease renewal, then an ARP now and then
            // for 20 s; then it leaves again until the next cycle.
            let t = self.next_lunch_ns;
            self.next_lunch_ns += OFFICE_LUNCH_CYCLE_NS;
            self.staged(Profile::Dhcp, &[laptop_dhcp()], sink);
            self.laptop_frames = (1..=4).map(|k| t + k * 5_000_000_000).rev().collect();
        }
        while self.laptop_frames.last().is_some_and(|&t| self.now_ns >= t) {
            self.laptop_frames.pop();
            let f = pktgen::arp_request(LAPTOP_MAC, LAPTOP_IP, GW_IP);
            self.staged(Profile::Arp, &[f], sink);
        }
        if self.now_ns >= self.next_ftp_login_ns {
            self.next_ftp_login_ns = self.now_ns + 97_000_000_000;
            self.ftp_login();
        }
        if self.now_ns >= self.next_tunnel_ns {
            self.next_tunnel_ns = self.now_ns + 240_000_000_000;
            self.dns_tunnel();
        }
        while self.real_frames.last().is_some_and(|f| self.now_ns >= f.0) {
            if let Some((_, f)) = self.real_frames.pop() {
                self.real(&f, sink);
            }
        }
        if self.now_ns >= self.next_flush_ns {
            self.next_flush_ns =
                self.now_ns + 1_500_000_000 + self.rng.below(3_000) as u64 * 1_000_000;
            self.flush(sink);
        }

        self.step_flows(dt, step_ns, load, sink);
    }

    fn step_flows(&mut self, dt: f64, step_ns: u64, load: f32, sink: &mut FeedSink) {
        let mut i = 0;
        while i < self.flows.len() {
            let done = self.step_flow(i, dt, step_ns, load, sink);
            if done {
                let f = self.flows.swap_remove(i);
                self.on_flow_end(f, sink);
            } else {
                i += 1;
            }
        }
    }

    fn spawn(&mut self, profile: Profile) -> u32 {
        let id = self.next_id;
        self.next_id = self.next_id.wrapping_add(1).max(1);
        let wide = self.wide_scan;
        let r = &mut self.rng;
        let eph = 32768 + r.below(28000) as u16;
        let lognorm = |r: &mut Rng, lo: f32, hi: f32| -> f32 {
            // log-uniform, good enough for heavy-tailed rates
            (lo.ln() + (hi.ln() - lo.ln()) * r.f32()).exp()
        };
        let (base_pps, life, sport, dport, out_ratio, persistent, source_id): (
            f32,
            f64,
            u16,
            u16,
            f32,
            bool,
            u8,
        ) = match profile {
            Profile::Tls => (
                lognorm(r, 3.0, 260.0),
                r.exp(7.0) + 0.5,
                eph,
                443,
                0.35,
                false,
                SOURCE_NET,
            ),
            Profile::Quic => (
                lognorm(r, 10.0, 400.0),
                r.exp(6.0) + 0.5,
                eph,
                443,
                0.3,
                false,
                SOURCE_NET,
            ),
            Profile::Dns => (40.0, 0.06, eph, 53, 0.5, false, SOURCE_NET),
            Profile::Http => (
                lognorm(r, 8.0, 60.0),
                r.exp(3.0) + 0.8,
                eph,
                80,
                0.4,
                false,
                SOURCE_NET,
            ),
            Profile::Mdns => (
                20.0,
                0.1 + r.f32() as f64 * 0.2,
                5353,
                5353,
                0.5,
                false,
                SOURCE_NET,
            ),
            Profile::Ssdp => (12.0, 0.25, eph, 1900, 0.5, false, SOURCE_NET),
            Profile::Dhcp => (8.0, 0.5, 68, 67, 0.5, false, SOURCE_NET),
            Profile::WireGuard => (
                lognorm(r, 30.0, 180.0),
                f64::INFINITY,
                51820,
                51820,
                0.5,
                true,
                SOURCE_NET,
            ),
            Profile::Ipsec => (
                lognorm(r, 6.0, 30.0),
                f64::INFINITY,
                4500,
                4500,
                0.5,
                true,
                SOURCE_NET,
            ),
            Profile::OpenVpn => (
                lognorm(r, 20.0, 90.0),
                r.exp(20.0) + 5.0,
                eph,
                1194,
                0.5,
                false,
                SOURCE_NET,
            ),
            Profile::Ssh => (6.0, f64::INFINITY, eph, 22, 0.55, true, SOURCE_NET),
            Profile::Media => (
                lognorm(r, 30.0, 220.0),
                r.exp(6.0) + 2.0,
                eph,
                80,
                0.08,
                false,
                SOURCE_NET,
            ),
            Profile::HighEntropy => (
                lognorm(r, 10.0, 120.0),
                r.exp(8.0) + 1.0,
                eph,
                6881 + r.below(9) as u16,
                0.5,
                false,
                SOURCE_NET,
            ),
            Profile::Ntp => (4.0, 0.6, 123, 123, 0.5, false, SOURCE_NET),
            Profile::Arp => (1.0, 0.0, 0, 0, 1.0, false, SOURCE_NET),
            Profile::Icmp => (1.0, 4.0 + r.below(6) as f64, 0, 0, 0.5, false, SOURCE_NET),
            Profile::DiskRead => (
                lognorm(r, 8.0, 400.0),
                r.exp(4.0) + 0.6,
                0,
                0,
                0.0,
                false,
                SOURCE_DISK,
            ),
            Profile::DiskWrite => (
                lognorm(r, 6.0, 300.0),
                r.exp(4.0) + 0.6,
                0,
                0,
                1.0,
                false,
                SOURCE_DISK,
            ),
            Profile::Scan if wide => (
                800.0,
                3.5,
                40000 + r.below(20000) as u16,
                1,
                1.0,
                false,
                SOURCE_NET,
            ),
            Profile::Scan => (
                320.0,
                3.0,
                40000 + r.below(20000) as u16,
                1,
                1.0,
                false,
                SOURCE_NET,
            ),
            Profile::Beacon => (0.0, f64::INFINITY, eph, BEACON_PORT, 1.0, true, SOURCE_NET),
        };
        let text: Vec<u8> = match profile {
            Profile::Http => r.pick(HTTP_TEXT).as_bytes().to_vec(),
            Profile::Dns => {
                if r.chance(0.08) {
                    r.pick(DNS_ODD).as_bytes().to_vec()
                } else {
                    r.pick(DOMAINS).as_bytes().to_vec()
                }
            }
            Profile::Mdns => r.pick(DEVICES).as_bytes().to_vec(),
            Profile::Ssdp => r.pick(SSDP).as_bytes().to_vec(),
            Profile::Dhcp => r.pick(DHCP).as_bytes().to_vec(),
            Profile::Arp => {
                format!("who-has 192.168.1.{} tell 192.168.1.1 ", 2 + r.below(250)).into_bytes()
            }
            Profile::DiskWrite if r.chance(0.4) => LOG_TEXT.as_bytes().to_vec(),
            Profile::Tls | Profile::Quic => r
                .pick(if profile == Profile::Quic {
                    QUIC_DOMAINS
                } else {
                    DOMAINS
                })
                .as_bytes()
                .to_vec(),
            Profile::Ssh => r.pick(SSH_BANNERS).as_bytes().to_vec(),
            Profile::DiskRead => r.pick(PROCS_R).as_bytes().to_vec(),
            Profile::Scan => b"10.13.37.66".to_vec(),
            Profile::Beacon => b"updates.example.net".to_vec(),
            _ => Vec::new(),
        };
        // Some TLS flows are big downloads: start with a burst.
        let (burst, burst_left) =
            if matches!(profile, Profile::Tls | Profile::Quic) && r.chance(0.08) {
                (8.0 + r.f32() * 10.0, 1.0 + r.f64() * 3.0)
            } else {
                (1.0, 0.0)
            };
        self.flows.push(SFlow {
            id,
            profile,
            source_id,
            base_pps,
            acc: 0.0,
            age: 0.0,
            life,
            packets: 0,
            src_port: sport,
            dst_port: dport,
            text,
            cursor: 0,
            out_ratio,
            burst,
            burst_left,
            handshake_done: false,
            persistent,
            payload_seq: 0,
            rtt: RttStats::default(),
            rtt_ns: 0,
        });
        id
    }

    fn string(
        &self,
        sink: &mut FeedSink,
        flow_id: u32,
        source_id: u8,
        kind: StrKind,
        vclass: VisualClass,
        text: String,
    ) {
        sink.push_string(StringEvent {
            ts_ns: self.now_ns,
            flow_id,
            source_id,
            kind,
            vclass,
            text,
        });
    }

    /// Flow record for the labels (M2). Remote addresses come from the
    /// documentation ranges (RFC 5737 / RFC 3849) or the private LAN.
    fn flow_record(&self, f: &SFlow, text: &str) -> Option<FlowRecord> {
        let (l7v, lan, name) = match f.profile {
            Profile::Tls => (l7::TLS, false, Some(NameKind::Sni)),
            Profile::Quic => (l7::QUIC, false, Some(NameKind::Sni)),
            Profile::Dns => (l7::DNS, true, Some(NameKind::Dns)),
            Profile::Http => (l7::HTTP, true, None),
            Profile::Media => (l7::HTTP, false, None),
            Profile::Ssh => (l7::SSH, true, None),
            Profile::WireGuard => (l7::WIREGUARD, false, None),
            Profile::Ipsec => (l7::IPSEC, false, None),
            Profile::OpenVpn => (l7::OPENVPN, false, None),
            Profile::Ntp => (l7::NTP, false, None),
            Profile::HighEntropy => (l7::UNKNOWN, false, None),
            Profile::Beacon => (l7::TLS, false, Some(NameKind::Sni)),
            Profile::Scan => (l7::UNKNOWN, true, None),
            _ => return None,
        };
        let h = f.id.wrapping_mul(0x9e37_79b9);
        let v6 = !lan && h.is_multiple_of(5);
        let mut remote = [0u8; 16];
        if v6 {
            remote[..4].copy_from_slice(&[0x20, 0x01, 0x0d, 0xb8]);
            remote[12..16].copy_from_slice(&h.to_be_bytes());
        } else if f.profile == Profile::Scan {
            // The scanner named in the anomaly string.
            remote[..4].copy_from_slice(&[10, 13, 37, 66]);
        } else if lan {
            remote[..4].copy_from_slice(&[
                192,
                168,
                1,
                if f.profile == Profile::Dns {
                    1
                } else {
                    2 + (h % 40) as u8
                },
            ]);
        } else {
            let nets = [[192, 0, 2], [198, 51, 100], [203, 0, 113]];
            let n = nets[(h >> 8) as usize % 3];
            remote[..4].copy_from_slice(&[n[0], n[1], n[2], 1 + (h >> 16) as u8 % 250]);
        }
        let mut local = [0u8; 16];
        if v6 {
            local[..4].copy_from_slice(&[0x20, 0x01, 0x0d, 0xb8]);
            local[15] = 0x10;
        } else {
            local[..4].copy_from_slice(&[192, 168, 1, 10]);
        }
        let mut r = FlowRecord {
            ts_ns: self.now_ns,
            flow_id: f.id,
            source_id: f.source_id,
            v6,
            ip_proto: if matches!(
                f.profile,
                Profile::Quic
                    | Profile::Dns
                    | Profile::WireGuard
                    | Profile::Ipsec
                    | Profile::OpenVpn
                    | Profile::Ntp
                    | Profile::HighEntropy
            ) {
                17
            } else {
                6
            },
            l7: l7v,
            local_ip: local,
            remote_ip: remote,
            local_port: f.src_port,
            remote_port: f.dst_port,
            local_initiated: true,
            ..Default::default()
        };
        // MACs of the first packet, as the classifier records them: this
        // workstation, and the far side's MAC on the LAN – the gateway for
        // the resolver and for every Internet peer, a per-address device
        // MAC for the other LAN hosts. The staged scanner's packets carry
        // no Ethernet header: its MAC stays unknown.
        r.local_mac = ME_MAC;
        r.remote_mac = if !lan || remote[..4] == GW_IP {
            GW_MAC
        } else if remote[..3] == [192, 168, 1] {
            [0x00, 0x1b, 0x21, 0x3a, 0x50, remote[3]]
        } else {
            [0; 6]
        };
        if let Some(k) = name {
            r.set_name(k, text.trim());
        }
        Some(r)
    }

    fn on_flow_start(&mut self, id: u32, sink: &mut FeedSink) {
        let Some(f) = self.flows.iter().find(|f| f.id == id) else {
            return;
        };
        let text = String::from_utf8_lossy(&f.text).into_owned();
        let mut peer = String::new();
        if let Some(rec) = self.flow_record(f, &text) {
            peer = mk::ip(&rec.remote_addr().to_string());
            sink.push_flow(rec);
        }
        let (fid, src, profile) = (f.id, f.source_id, f.profile);
        match profile {
            Profile::Tls | Profile::Beacon => {
                let line = format!("{} · h2 · TLS1.3", mk::name(text.trim()));
                self.string(sink, fid, src, StrKind::Sni, VisualClass::Tls, line);
            }
            Profile::Quic => {
                self.string(
                    sink,
                    fid,
                    src,
                    StrKind::Sni,
                    VisualClass::Quic,
                    format!("{} · h3 · TLS1.3 · QUIC", mk::name(text.trim())),
                );
            }
            Profile::Dns => {
                let name = text.trim();
                let (qtype, _, _) = office_dns_answer(name);
                sink.push_dns(DnsSample {
                    ts_ns: self.now_ns,
                    flow_id: fid,
                    source_id: src,
                    l7: l7::DNS,
                    id: fid as u16,
                    qname: name.to_string(),
                    qtype,
                    ..Default::default()
                });
                self.string(
                    sink,
                    fid,
                    src,
                    StrKind::Dns,
                    VisualClass::Plain,
                    format!(
                        "{} {}",
                        mk::name(name),
                        if qtype == 28 { "AAAA" } else { "A" }
                    ),
                )
            }
            Profile::Mdns => {
                // Like dns::mdns_names: "instance (service)".
                let t = text.trim();
                let (inst, rest) = t.split_once("._").unwrap_or((t, ""));
                let svc = rest
                    .split("._")
                    .next()
                    .unwrap_or("")
                    .trim_start_matches('_');
                let line = format!("{} ({svc})", mk::host(inst));
                self.string(
                    sink,
                    fid,
                    src,
                    StrKind::Device,
                    VisualClass::Broadcast,
                    line,
                )
            }
            Profile::Ssdp => self.string(
                sink,
                fid,
                src,
                StrKind::Device,
                VisualClass::Broadcast,
                text,
            ),
            Profile::Dhcp => {
                // Like dhcp::summary: "REQUEST host (vendor)".
                let t = text.trim();
                let (h, vendor) = t.split_once("  vendor ").unwrap_or((t, ""));
                let line = format!("REQUEST {} ({vendor})", mk::host(h));
                self.string(sink, fid, src, StrKind::Dhcp, VisualClass::Broadcast, line)
            }
            Profile::Http | Profile::Media => {
                let url = if profile == Profile::Media {
                    "GET http://camera-gate.local/mjpeg  image/jpeg".to_string()
                } else {
                    self.rng.pick(HTTP_URLS).to_string()
                };
                let vc = if profile == Profile::Media {
                    VisualClass::Compressed
                } else {
                    VisualClass::Plain
                };
                // Like the real engine (M2): an HTTP request is a file line
                // with the direction of the data.
                let upload = url.starts_with("POST") || url.starts_with("PUT");
                let req = url.split("  ").next().unwrap_or(&url);
                let (method, u) = req.split_once(' ').unwrap_or(("GET", req));
                let u = u.trim_start_matches("http://");
                let line = bitfrost_core::app::file_line_url(!upload, &peer, method, u);
                self.string(sink, fid, src, StrKind::File, vc, line);
            }
            Profile::Ssh => self.string(sink, fid, src, StrKind::Banner, VisualClass::Ssh, text),
            Profile::Arp => self.string(
                sink,
                fid,
                src,
                StrKind::Arp,
                VisualClass::Broadcast,
                text.split_whitespace()
                    .map(|w| {
                        if w.parse::<std::net::Ipv4Addr>().is_ok() {
                            mk::ip(w)
                        } else {
                            w.to_string()
                        }
                    })
                    .collect::<Vec<_>>()
                    .join(" "),
            ),
            Profile::DiskRead | Profile::DiskWrite => {
                let proc_name = if profile == Profile::DiskWrite {
                    self.rng.pick(PROCS_W).to_string()
                } else {
                    text
                };
                let vc = if profile == Profile::DiskRead {
                    VisualClass::DiskRead
                } else {
                    VisualClass::DiskWrite
                };
                let op = if profile == Profile::DiskRead {
                    "R"
                } else {
                    "W"
                };
                self.string(
                    sink,
                    fid,
                    src,
                    StrKind::Process,
                    vc,
                    format!("{proc_name} {op} nvme0n1"),
                );
            }
            Profile::OpenVpn => self.string(
                sink,
                fid,
                src,
                StrKind::Banner,
                VisualClass::Vpn,
                "OpenVPN P_CONTROL_HARD_RESET_CLIENT_V2".into(),
            ),
            _ => {}
        }
    }

    fn on_flow_end(&mut self, f: SFlow, sink: &mut FeedSink) {
        // The resolver's answer arrives as the exchange ends.
        if f.profile == Profile::Dns {
            let name = String::from_utf8_lossy(&f.text).trim().to_string();
            let (qtype, rcode, answers) = office_dns_answer(&name);
            sink.push_dns(DnsSample {
                ts_ns: self.now_ns,
                flow_id: f.id,
                source_id: f.source_id,
                l7: l7::DNS,
                id: f.id as u16,
                response: true,
                rcode,
                qname: name,
                qtype,
                an_count: answers.len() as u16,
                answers,
            });
        }
        // TCP teardown: FIN from one side, rarely RST.
        if matches!(f.profile, Profile::Tls | Profile::Http | Profile::Media) {
            let rst = self.rng.chance(0.06);
            let fl = if rst {
                flags::RST
            } else {
                flags::FIN | flags::ACK
            };
            let out = self.rng.chance(0.5);
            let mut ev = self.base_event(&f, out);
            ev.flags |= fl;
            ev.len = 66;
            sink.push(ev);
        }
    }

    fn base_event(&self, f: &SFlow, out: bool) -> Event {
        let (k, proto, cls, ent): (u8, u8, u8, u8) = match f.profile {
            Profile::Tls => (kind::TCP, l7::TLS, class::ENCRYPTED, 250),
            Profile::Quic => (kind::UDP, l7::QUIC, class::ENCRYPTED, 251),
            Profile::Dns => (kind::UDP, l7::DNS, class::PLAIN_TEXT, 140),
            Profile::Http => (kind::TCP, l7::HTTP, class::PLAIN_TEXT, 150),
            Profile::Mdns => (kind::UDP, l7::MDNS, class::PLAIN_TEXT, 145),
            Profile::Ssdp => (kind::UDP, l7::SSDP, class::PLAIN_TEXT, 140),
            Profile::Dhcp => (kind::UDP, l7::DHCP, class::PLAIN_BINARY, 120),
            Profile::WireGuard => (kind::UDP, l7::WIREGUARD, class::ENCRYPTED, 252),
            Profile::Ipsec => (kind::UDP, l7::IPSEC, class::ENCRYPTED, 252),
            Profile::OpenVpn => (kind::UDP, l7::OPENVPN, class::ENCRYPTED, 250),
            Profile::Ssh => (kind::TCP, l7::SSH, class::ENCRYPTED, 249),
            Profile::Media => (kind::TCP, l7::HTTP, class::MEDIA, 238),
            Profile::HighEntropy => (kind::UDP, l7::UNKNOWN, class::UNKNOWN_HIGH_ENTROPY, 247),
            Profile::Ntp => (kind::UDP, l7::NTP, class::PLAIN_BINARY, 110),
            Profile::Arp => (kind::ARP, l7::UNKNOWN, class::PLAIN_BINARY, 90),
            Profile::Icmp => (kind::ICMP, l7::UNKNOWN, class::PLAIN_BINARY, 100),
            Profile::DiskRead => (kind::DISK_R, l7::UNKNOWN, class::PLAIN_BINARY, 200),
            Profile::DiskWrite => (kind::DISK_W, l7::UNKNOWN, class::PLAIN_BINARY, 200),
            Profile::Scan => (kind::TCP, l7::UNKNOWN, class::UNKNOWN, 0),
            Profile::Beacon => (kind::TCP, l7::TLS, class::ENCRYPTED, 250),
        };
        let mut fl = if out { flags::OUT } else { 0 };
        if matches!(
            f.profile,
            Profile::Mdns | Profile::Ssdp | Profile::Dhcp | Profile::Arp
        ) {
            fl |= flags::BCAST;
        }
        let (sp, dp) = if out {
            (f.src_port, f.dst_port)
        } else {
            (f.dst_port, f.src_port)
        };
        Event {
            ts_ns: self.now_ns,
            flow_id: f.id,
            len: 0,
            src_port: sp,
            dst_port: dp,
            source_id: f.source_id,
            kind: k,
            l7: proto,
            class: cls,
            flags: fl,
            entropy: ent,
            sample: [0; 8],
        }
    }

    fn step_flow(
        &mut self,
        i: usize,
        dt: f64,
        step_ns: u64,
        load: f32,
        sink: &mut FeedSink,
    ) -> bool {
        let wide = self.wide_scan;
        let f = &mut self.flows[i];
        f.age += dt;
        if f.burst_left > 0.0 {
            f.burst_left -= dt;
            if f.burst_left <= 0.0 {
                f.burst = 1.0;
            }
        } else if !f.persistent
            && matches!(
                f.profile,
                Profile::Tls | Profile::Quic | Profile::DiskRead | Profile::DiskWrite
            )
            && self.rng.chance(0.05 * dt as f32)
        {
            f.burst = 3.0 + self.rng.f32() * 9.0;
            f.burst_left = 0.3 + self.rng.f64() * 1.5;
        }
        let f = &self.flows[i];
        if f.age > f.life && !f.persistent {
            return true;
        }

        // Single-shot flows.
        if f.profile == Profile::Arp {
            let f = &self.flows[i];
            let mut ev = self.base_event(f, true);
            ev.len = 60;
            ev.sample = sample_text(&f.text, 0);
            sink.push(ev);
            return true;
        }

        // Beacon: one packet on a fixed clock, independent of the load.
        if f.profile == Profile::Beacon {
            let end = self.now_ns + step_ns;
            while self.next_beacon_ns < end {
                let ts = self.next_beacon_ns.max(self.now_ns);
                self.next_beacon_ns += BEACON_PERIOD_NS;
                let f = &self.flows[i];
                let mut ev = self.base_event(f, true);
                ev.ts_ns = ts;
                ev.flags |= flags::ACK | flags::PSH;
                ev.len = 183;
                self.rng.fill(&mut ev.sample);
                ev.sample[..3].copy_from_slice(&[0x17, 0x03, 0x03]);
                sink.push(ev);
                self.payload(i, &ev, sink);
            }
            return false;
        }

        // Rates: SSH typing is bursty, VPN wobbles.
        let mut pps = f.base_pps * f.burst;
        match f.profile {
            Profile::Ssh => {
                let t = f.age;
                let typing = ((t * 0.7).sin() * 0.5 + 0.5).powi(3) as f32;
                pps = 2.0 + 40.0 * typing;
            }
            Profile::WireGuard | Profile::Ipsec => {
                pps *= (0.6 + 0.6 * ((f.age * 0.21).sin() * 0.5 + 0.5)) as f32 * load.max(0.2);
            }
            Profile::Scan => {}
            _ => pps *= load.clamp(0.3, 2.0),
        }
        let expected = pps as f64 * dt;
        let profile = f.profile;
        self.flows[i].acc += expected;
        let n = self.flows[i].acc.floor() as u32;
        self.flows[i].acc -= n as f64;
        let n = n.min(400);

        for k in 0..n {
            let ts = self.now_ns + step_ns * k as u64 / n.max(1) as u64;
            let out = self.rng.chance(self.flows[i].out_ratio);
            let mut ev = self.base_event(&self.flows[i], out);
            ev.ts_ns = ts;
            let f = &mut self.flows[i];
            let first = f.packets == 0;
            f.packets += 1;
            let r = &mut self.rng;
            match profile {
                Profile::Tls | Profile::Http | Profile::Media | Profile::Ssh => {
                    if !f.handshake_done {
                        // SYN out, SYN-ACK in, then data.
                        if first {
                            ev.flags = (ev.flags | flags::SYN | flags::OUT) & !flags::ACK;
                            ev.len = 74;
                        } else {
                            ev.flags = (ev.flags | flags::SYN | flags::ACK) & !flags::OUT;
                            ev.len = 74;
                            f.handshake_done = true;
                        }
                        let done = f.handshake_done;
                        sink.push(ev);
                        if done {
                            // SYN -> SYN-ACK: the first RTT sample.
                            self.rtt_sample(i, ts, sink);
                        }
                        continue;
                    }
                    ev.flags |= flags::ACK;
                    ev.len = match profile {
                        Profile::Ssh => 36 + r.below(120) as u16,
                        _ if out => 66 + r.below(500) as u16,
                        _ => 1200 + r.below(300) as u16,
                    };
                    if r.chance(0.2) {
                        ev.flags |= flags::PSH;
                    }
                }
                Profile::Quic
                | Profile::WireGuard
                | Profile::Ipsec
                | Profile::OpenVpn
                | Profile::HighEntropy => {
                    ev.len = if out {
                        80 + r.below(400) as u16
                    } else {
                        900 + r.below(500) as u16
                    };
                    if profile == Profile::WireGuard && r.chance(0.03) {
                        ev.len = 32; // keepalive
                    }
                }
                Profile::Dns => {
                    ev.flags = if f.packets == 1 {
                        ev.flags | flags::OUT
                    } else {
                        ev.flags & !flags::OUT
                    };
                    ev.len = if f.packets == 1 {
                        70 + f.text.len() as u16
                    } else {
                        120 + r.below(200) as u16
                    };
                }
                Profile::Mdns | Profile::Ssdp | Profile::Dhcp => ev.len = 120 + r.below(300) as u16,
                Profile::Ntp => ev.len = 90,
                Profile::Icmp => {
                    ev.len = 98;
                    // echo request out then reply in, alternating
                    if f.packets % 2 == 1 {
                        ev.flags |= flags::OUT;
                        ev.src_port = 0x0800;
                    } else {
                        ev.flags &= !flags::OUT;
                        ev.src_port = 0x0000;
                    }
                    ev.dst_port = 0;
                }
                Profile::DiskRead | Profile::DiskWrite => {
                    let sizes = [8u16, 8, 8, 8, 8, 16, 16, 32, 64, 128, 256, 1024];
                    ev.len = *r.pick(&sizes);
                }
                Profile::Scan => {
                    // Inbound bare SYNs from the scanner, one port after another.
                    ev.flags = (ev.flags | flags::SYN) & !(flags::OUT | flags::ACK);
                    ev.src_port = f.src_port;
                    ev.len = 60;
                    let step = if wide {
                        20 + r.below(8) as u16
                    } else {
                        1 + r.below(3) as u16
                    };
                    f.dst_port = f.dst_port.saturating_add(step);
                    ev.dst_port = f.dst_port;
                }
                Profile::Arp | Profile::Beacon => {}
            }
            // Payload sample.
            ev.sample = match profile {
                Profile::Http | Profile::Dns | Profile::Mdns | Profile::Ssdp | Profile::Dhcp => {
                    let s = sample_text(&f.text, f.cursor);
                    f.cursor = (f.cursor + 8) % f.text.len().max(1);
                    s
                }
                Profile::DiskWrite if !f.text.is_empty() => {
                    let s = sample_text(&f.text, f.cursor);
                    f.cursor = (f.cursor + 8) % f.text.len().max(1);
                    s
                }
                Profile::Media if f.packets <= 3 => {
                    [0xFF, 0xD8, 0xFF, 0xE0, 0x00, 0x10, b'J', b'F']
                }
                Profile::Tls => {
                    let mut s = [0u8; 8];
                    r.fill(&mut s);
                    if r.chance(0.15) {
                        s[0] = 0x17;
                        s[1] = 0x03;
                        s[2] = 0x03;
                    }
                    s
                }
                Profile::Icmp => [
                    0x08,
                    0x00,
                    0x4d,
                    0x5a,
                    0x00,
                    0x01,
                    (f.packets & 0xff) as u8,
                    0x61,
                ],
                _ => {
                    let mut s = [0u8; 8];
                    r.fill(&mut s);
                    s
                }
            };
            if profile == Profile::Scan {
                let frame = pktgen::ip_packet(
                    Ip::v4(SCAN_SRC, SCAN_DST),
                    Proto::Tcp {
                        sport: ev.src_port,
                        dport: ev.dst_port,
                        flags: 0x02,
                        seq: ev.ts_ns as u32,
                        ack: 0,
                    },
                    &[],
                );
                self.detect(&frame, linktype::RAW, &mut ev, sink);
            }
            sink.push(ev);
            self.payload(i, &ev, sink);
            // Answers carry RTT samples: UDP request/response at once, then
            // every 5 s of traffic (TCP data/ACK timing on a real probe).
            let f = &self.flows[i];
            if !out && f.packets >= 2 {
                let first = f.rtt.samples == 0 && profile != Profile::Scan;
                let tcp = matches!(
                    profile,
                    Profile::Tls | Profile::Http | Profile::Media | Profile::Ssh
                );
                let again = f.rtt.samples > 0 && ts.saturating_sub(f.rtt_ns) >= RTT_EVERY_NS;
                if (first && !tcp) || again {
                    self.rtt_sample(i, ts, sink);
                }
            }
        }
        false
    }

    /// Report an RTT sample of flow `i` in a flow record: the region's
    /// round trip (by the remote address), later samples a few per cent
    /// above it (queueing), deterministic.
    fn rtt_sample(&mut self, i: usize, ts: u64, sink: &mut FeedSink) {
        let f = &self.flows[i];
        let text = String::from_utf8_lossy(&f.text).into_owned();
        let Some(mut rec) = self.flow_record(f, &text) else {
            return;
        };
        let base = DemoRegion::of(&rec.remote_ip, rec.v6).rtt_us();
        let k = f.rtt.samples;
        let jitter = ((k as f32 * 2.1 + f.id as f32).sin() * 0.5 + 0.5) * 0.08;
        let v = if k == 0 {
            base
        } else {
            base + (base as f32 * jitter) as u32
        };
        let f = &mut self.flows[i];
        f.rtt.add(v);
        f.rtt_ns = ts;
        rec.rtt = f.rtt;
        rec.ts_ns = ts;
        sink.push_flow(rec);
    }

    /// PayloadSample channel: every n-th payload packet of the flow gets up
    /// to 64 bytes that look like what the profile carries.
    fn payload(&mut self, i: usize, ev: &Event, sink: &mut FeedSink) {
        let f = &mut self.flows[i];
        let carries = !matches!(
            f.profile,
            Profile::Arp | Profile::Scan | Profile::DiskRead | Profile::DiskWrite
        ) && ev.len > 80
            && !(ev.has(flags::SYN) || ev.has(flags::FIN) || ev.has(flags::RST));
        if !carries {
            return;
        }
        sink.payload_seen();
        f.payload_seq += 1;
        if !PayloadSample::due(f.payload_seq) {
            return;
        }
        let mut d = [0u8; PAYLOAD_SAMPLE_MAX];
        let n = (ev.len as usize - 60).min(PAYLOAD_SAMPLE_MAX);
        let r = &mut self.rng;
        match f.profile {
            Profile::Http | Profile::Dns | Profile::Mdns | Profile::Ssdp => {
                for (k, b) in d.iter_mut().enumerate() {
                    *b = f.text[(f.cursor + k) % f.text.len().max(1)];
                }
            }
            Profile::Ssh if f.payload_seq == 1 => {
                for (k, b) in d.iter_mut().enumerate() {
                    *b = *f.text.get(k).unwrap_or(&b'\n');
                }
            }
            Profile::Media => {
                // Compressed: nearly uniform, with a faint structure (every
                // 8th byte a small value, like block headers).
                r.fill(&mut d);
                for k in (0..PAYLOAD_SAMPLE_MAX).step_by(8) {
                    d[k] &= 0x3f;
                }
            }
            Profile::Ntp | Profile::Dhcp => {
                // Binary structure: header, zero padding, counters.
                d[0] = 0x23;
                d[2] = 0x06;
                d[3] = 0xec;
                let t = (ev.ts_ns / 1_000_000) as u32;
                d[40..44].copy_from_slice(&t.to_be_bytes());
                d[48..52].copy_from_slice(&(t ^ 0x5a5a).to_be_bytes());
            }
            Profile::Icmp => {
                for (k, b) in d.iter_mut().enumerate() {
                    *b = b'a' + (k % 23) as u8;
                }
            }
            _ => r.fill(&mut d),
        }
        sink.push_payload(PayloadSample::new(
            ev.ts_ns,
            ev.flow_id,
            ev.source_id,
            ev.class,
            ev.entropy,
            &d[..n.max(1)],
        ));
    }

    /// Show a real frame to the detectors; their verdict marks the event
    /// and their alert line is the only anomaly string.
    fn detect(&mut self, frame: &[u8], lt: u32, ev: &mut Event, sink: &mut FeedSink) {
        let Ok(p) = parse::parse(lt, frame, frame.len() as u32) else {
            return;
        };
        let v = self.cls.watch.check(&p, ev.ts_ns);
        if v.mark {
            ev.flags |= flags::ANOMALY;
        }
        for n in self.cls.watch.drain_notes() {
            sink.push_string(StringEvent {
                ts_ns: ev.ts_ns,
                flow_id: ev.flow_id,
                source_id: ev.source_id,
                kind: StrKind::Anomaly,
                vclass: VisualClass::Anomaly,
                text: n.text,
            });
        }
    }

    /// Real frames for the Watcher, each shown as an event of a short flow
    /// of `profile`; the detectors decide what is an anomaly.
    fn staged(&mut self, profile: Profile, frames: &[Vec<u8>], sink: &mut FeedSink) {
        let id = self.spawn(profile);
        let Some(f) = self.flows.iter().find(|f| f.id == id) else {
            return;
        };
        let base = self.base_event(f, false);
        for frame in frames {
            let mut ev = base;
            ev.len = frame.len().min(u16::MAX as usize) as u16;
            self.detect(frame, linktype::ETHERNET, &mut ev, sink);
            sink.push(ev);
        }
    }

    /// The compromised workstation tells the victim it is the gateway
    /// (unsolicited ARP replies).
    fn arp_spoof(&mut self, sink: &mut FeedSink) {
        let f: Vec<Vec<u8>> = (0..3)
            .map(|_| pktgen::arp_reply(EVIL_MAC, GW_IP, WS_MAC, WS_IP))
            .collect();
        self.staged(Profile::Arp, &f, sink);
    }

    /// A travel router answers a laptop's DHCP DISCOVER before the real
    /// server, with itself as gateway and DNS.
    fn rogue_dhcp(&mut self, sink: &mut FeedSink) {
        let client = [0x02, 0x5e, 0x77, 0x10, 0x20, self.rng.below(256) as u8];
        let announce = pktgen::arp_request(ROGUE_MAC, ROGUE_IP, ROGUE_IP);
        let offer =
            pktgen::dhcp_v4_server(2, client, [192, 168, 8, 100], ROGUE_IP, ROGUE_IP, ROGUE_IP);
        let offer = pktgen::frame(
            &pktgen::Eth::new(ROGUE_MAC, [0xff; 6]),
            Ip::v4(ROGUE_IP, [255; 4]),
            Proto::Udp {
                sport: 67,
                dport: 68,
            },
            &offer,
        );
        let real = pktgen::dhcp_v4_server(2, client, [192, 168, 1, 160], GW_IP, GW_IP, GW_IP);
        let real = pktgen::frame(
            &pktgen::Eth::new(GW_MAC, [0xff; 6]),
            Ip::v4(GW_IP, [255; 4]),
            Proto::Udp {
                sport: 67,
                dport: 68,
            },
            &real,
        );
        self.staged(
            Profile::Dhcp,
            &[announce.clone(), announce, offer, real],
            sink,
        );
    }

    /// The workstation asks for names over LLMNR; the compromised one
    /// answers all of them with its own address.
    fn llmnr_poison(&mut self, sink: &mut FeedSink) {
        let mut frames = Vec::new();
        for (k, name) in ["fileserv", "wpad", "printer-3og"].iter().enumerate() {
            let id = 0x5150 + k as u16;
            let q = pktgen::llmnr_query(id, name);
            frames.push(pktgen::frame(
                &pktgen::Eth::new(WS_MAC, [0x01, 0x00, 0x5e, 0x00, 0x00, 0xfc]),
                Ip::v4(WS_IP, [224, 0, 0, 252]),
                Proto::Udp {
                    sport: 55_000 + k as u16,
                    dport: 5355,
                },
                &q,
            ));
            let a = pktgen::llmnr_response(id, name, EVIL_IP);
            frames.push(pktgen::frame(
                &pktgen::Eth::new(EVIL_MAC, WS_MAC),
                Ip::v4(EVIL_IP, WS_IP),
                Proto::Udp {
                    sport: 5355,
                    dport: 55_000 + k as u16,
                },
                &a,
            ));
        }
        self.staged(Profile::Mdns, &frames, sink);
    }

    /// One frame through the whole classifier, as a capture would.
    fn real(&mut self, frame: &[u8], sink: &mut FeedSink) {
        let ev = self.cls.process_with(
            &RawPacket {
                ts_ns: self.now_ns,
                linktype: linktype::ETHERNET,
                data: frame,
                wire_len: frame.len() as u32,
                dir: parse::LinkDir::Unknown,
                source_id: SOURCE_NET,
            },
            &mut RealOut(sink),
        );
        if let Some(mut ev) = ev {
            ev.flow_id |= REAL_FLOWS;
            sink.push(ev);
        }
        // The other staged frames are judged as on-link.
        self.cls.watch.set_src_on_link(true);
        self.cls.watch.set_link_known(true);
    }

    /// Frames to send from now on (times relative to now).
    fn send_real(&mut self, frames: impl IntoIterator<Item = (u64, Vec<u8>)>) {
        let now = self.now_ns;
        self.real_frames
            .extend(frames.into_iter().map(|(t, f)| (now + t, f)));
        self.real_frames.sort_by_key(|f| std::cmp::Reverse(f.0));
    }

    /// A workstation fetches a file from the old server over plain FTP.
    fn ftp_login(&mut self) {
        let port = 50_000 + (self.now_ns / 1_000_000_000 % 10_000) as u16;
        let mut c = Conn::open(
            pktgen::Eth::new(WS_MAC, FILES_MAC),
            Ip::v4(WS_IP, FILES_IP),
            port,
            21,
            0,
        );
        c.down("220 files.corp.local FTP ready\r\n")
            .up("USER demo\r\n")
            .down("331 Password required\r\n")
            .up("PASS not-a-real-password\r\n")
            .down("230 Logged in\r\n")
            .up("CWD /plans\r\n")
            .down("250 OK\r\n")
            .up("RETR floor-2.pdf\r\n")
            .down("150 Opening data connection\r\n");
        self.send_real(c.frames);
    }

    /// The compromised workstation smuggles data out in DNS questions to
    /// the office resolver.
    fn dns_tunnel(&mut self) {
        // Its own generator: the rest of the demo stays as it was.
        let mut rng = Rng::new(self.now_ns);
        let eth = pktgen::Eth::new(EVIL_MAC, GW_MAC);
        let mut frames = Vec::new();
        for k in 0..TUNNEL_QUESTIONS {
            let t = k as u64 * TUNNEL_STEP_NS;
            let p = tunnel_pair(eth.clone(), EVIL_IP, GW_IP, k, TUNNEL_DOMAIN, &mut rng);
            frames.push((t, p.question));
            frames.push((t + 20_000_000, p.answer));
        }
        self.send_real(frames);
    }

    /// A device the network has not seen asks for an address (ARP from an
    /// unknown MAC); the new-device detector decides.
    fn unknown_mac(&mut self, sink: &mut FeedSink) {
        let id = self.spawn(Profile::Arp);
        let mac = [
            0x3c,
            0x22,
            0xfb,
            self.rng.below(256) as u8,
            self.rng.below(256) as u8,
            self.rng.below(256) as u8,
        ];
        let ip = [192, 168, 1, 100 + self.rng.below(100) as u8];
        if let Some(f) = self.flows.iter().find(|f| f.id == id) {
            let base = self.base_event(f, false);
            // A device announces its address (twice, like a real one).
            for _ in 0..2 {
                let mut ev = base;
                ev.len = 60;
                let frame = pktgen::arp_request(mac, ip, ip);
                self.detect(&frame, linktype::ETHERNET, &mut ev, sink);
                sink.push(ev);
            }
        }
    }

    fn flush(&mut self, sink: &mut FeedSink) {
        let ev = Event {
            ts_ns: self.now_ns,
            flow_id: 0xF1F1,
            len: 0,
            source_id: SOURCE_DISK,
            kind: kind::DISK_FLUSH,
            ..Default::default()
        };
        sink.push(ev);
    }
}

/// The office demo's classifier: its detectors, and the office subnet as
/// the link.
fn office_classifier(watch: WatchConfig) -> Classifier {
    let mut c = Classifier::new(Config {
        flow_slots: 256,
        watch,
        ..Config::default()
    });
    c.set_iface_nets(
        vec![bitfrost_core::netmodel::Cidr::parse("192.168.1.0/24").expect("valid")],
        Vec::new(),
    );
    c
}

fn sample_text(text: &[u8], cursor: usize) -> [u8; 8] {
    let mut s = [b' '; 8];
    if text.is_empty() {
        return s;
    }
    for (k, b) in s.iter_mut().enumerate() {
        *b = text[(cursor + k) % text.len()];
    }
    s
}

pub fn demo_sources() -> Vec<SourceInfo> {
    vec![
        SourceInfo {
            id: SOURCE_NET,
            name: "demo-lan".into(),
            kind: SourceKind::Demo,
        },
        SourceInfo {
            id: SOURCE_DISK,
            name: "demo-nvme0n1".into(),
            kind: SourceKind::Demo,
        },
    ]
}

/// Demo profile (`--profile`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum DemoProfile {
    /// A US household on a mirror port: real packets through the real
    /// classifier, a ten-minute timeline with staged attacks (`home.rs`).
    #[default]
    Home,
    /// The busy office machine: every traffic class, events directly.
    Office,
}

impl DemoProfile {
    pub fn parse(s: &str) -> Option<DemoProfile> {
        match s {
            "home" => Some(DemoProfile::Home),
            "office" => Some(DemoProfile::Office),
            _ => None,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            DemoProfile::Home => "home",
            DemoProfile::Office => "office",
        }
    }
}

/// What a demo source is built from.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DemoOptions {
    pub profile: DemoProfile,
    pub seed: u64,
    pub intensity: f32,
    pub traffic: u8,
    /// Office only: wide port scans every 15 s.
    pub scan: bool,
}

impl Default for DemoOptions {
    fn default() -> Self {
        DemoOptions {
            profile: DemoProfile::Home,
            seed: 1,
            intensity: 1.0,
            traffic: DEFAULT_TRAFFIC,
            scan: false,
        }
    }
}

enum Inner {
    Office(Box<(Synth, FeedSink)>),
    Home(Box<crate::home::SyncHome>),
}

/// Synchronous demo source, driven by the caller's (simulated) clock.
/// Used by `snapshot` so the output is deterministic.
pub struct SyncDemo {
    inner: Inner,
}

impl SyncDemo {
    /// The office profile (the constructors below predate the profiles).
    pub fn new(seed: u64, intensity: f32) -> (SyncDemo, Feed) {
        SyncDemo::with_traffic(seed, intensity, DEFAULT_TRAFFIC)
    }

    pub fn with_traffic(seed: u64, intensity: f32, traffic: u8) -> (SyncDemo, Feed) {
        SyncDemo::with_options(seed, intensity, traffic, false)
    }

    pub fn with_options(seed: u64, intensity: f32, traffic: u8, scan: bool) -> (SyncDemo, Feed) {
        SyncDemo::open(&DemoOptions {
            profile: DemoProfile::Office,
            seed,
            intensity,
            traffic,
            scan,
        })
    }

    pub fn open(o: &DemoOptions) -> (SyncDemo, Feed) {
        match o.profile {
            DemoProfile::Office => {
                let (sink, feed) = feed::channel(
                    feed::DEFAULT_EVENT_RING,
                    feed::DEFAULT_STRING_RING,
                    "demo (synthetic)",
                    demo_sources(),
                );
                let synth = Synth::with_traffic(o.seed, o.intensity, o.traffic).with_scan(o.scan);
                (
                    SyncDemo {
                        inner: Inner::Office(Box::new((synth, sink))),
                    },
                    feed,
                )
            }
            DemoProfile::Home => {
                let (h, feed) = crate::home::SyncHome::new(o.seed, o.intensity, o.traffic);
                (
                    SyncDemo {
                        inner: Inner::Home(Box::new(h)),
                    },
                    feed,
                )
            }
        }
    }

    pub fn advance_to(&mut self, t_ns: u64) {
        match &mut self.inner {
            Inner::Office(b) => {
                let (synth, sink) = &mut **b;
                synth.advance(t_ns, sink)
            }
            Inner::Home(h) => h.advance_to(t_ns),
        }
    }

    /// Counters of the detectors that raised every anomaly so far.
    pub fn watch_stats(&self) -> bitfrost_core::watch::WatchStats {
        match &self.inner {
            Inner::Office(b) => b.0.cls.watch.stats,
            Inner::Home(h) => h.classifier().watch.stats,
        }
    }

    /// The home generator (None for the office profile).
    pub fn home(&self) -> Option<&crate::home::SyncHome> {
        match &self.inner {
            Inner::Home(h) => Some(h),
            Inner::Office(_) => None,
        }
    }
}

/// Spawn the demo generator on its own thread, driven by the wall clock.
pub fn spawn_demo(o: &DemoOptions) -> Feed {
    if o.profile == DemoProfile::Home {
        return crate::home::spawn_home(o.seed, o.intensity, o.traffic);
    }
    let (seed, intensity, traffic, scan) = (o.seed, o.intensity, o.traffic, o.scan);
    let (mut sink, feed) = feed::channel(
        feed::DEFAULT_EVENT_RING,
        feed::DEFAULT_STRING_RING,
        "demo (synthetic)",
        demo_sources(),
    );
    let stop = Arc::new(AtomicBool::new(false));
    let stop2 = stop.clone();
    let handle = std::thread::Builder::new()
        .name("bitfrost-demo".into())
        .spawn(move || {
            let mut synth = Synth::with_traffic(seed, intensity, traffic).with_scan(scan);
            let start = Instant::now();
            while !stop2.load(Ordering::Relaxed) {
                let now = start.elapsed().as_nanos() as u64;
                synth.advance(now, &mut sink);
                std::thread::sleep(Duration::from_millis(2));
            }
        })
        .expect("spawn demo thread");
    feed.with_worker(stop, handle)
}

#[cfg(test)]
mod tests {
    use super::*;
    use bitfrost_core::classify;
    use std::collections::HashSet;

    #[test]
    fn produces_every_visual_class() {
        let (mut demo, mut feed) = SyncDemo::new(42, 1.0);
        let mut seen = HashSet::new();
        // 60 simulated seconds, draining as we go.
        for s in 1..=600u64 {
            demo.advance_to(s * 100_000_000);
            feed.drain_events(usize::MAX, |e| {
                seen.insert(classify(e));
            });
        }
        for vc in VisualClass::ALL {
            assert!(seen.contains(&vc), "missing class {vc:?}");
        }
    }

    #[test]
    fn beacon_every_five_seconds_and_scan_on_request() {
        let (mut demo, mut feed) = SyncDemo::with_options(3, 1.0, 1, true);
        let mut beacon = Vec::new();
        let mut ports = HashSet::new();
        for s in 1..=300u64 {
            demo.advance_to(s * 100_000_000);
            feed.drain_events(usize::MAX, |e| {
                if e.dst_port == BEACON_PORT {
                    beacon.push(e.ts_ns);
                }
                if e.kind == kind::TCP && e.flags & flags::SYN != 0 {
                    ports.insert(e.dst_port);
                }
            });
        }
        assert!(beacon.len() >= 5, "{beacon:?}");
        for w in beacon.windows(2) {
            assert_eq!(w[1] - w[0], BEACON_PERIOD_NS, "{beacon:?}");
        }
        assert!(
            ports.len() > 1000,
            "wide scan reached {} ports",
            ports.len()
        );
    }

    /// The colleague's laptop is back from lunch at 140 s (the office
    /// demo's two-minute "two hours"): one orange notice with its name,
    /// none before, the next one a lunch cycle later.
    #[test]
    fn office_laptop_back_from_lunch() {
        use bitfrost_core::markup::plain;
        use bitfrost_core::watch::{self, Detector, Severity};
        let (mut demo, mut feed) = SyncDemo::new(1, 1.0);
        let mut back = Vec::new();
        let mut t = 0;
        while t < 460 * 1_000_000_000 {
            t += 100_000_000;
            demo.advance_to(t);
            feed.drain_events(usize::MAX, |_| {});
            while let Some(s) = feed.pop_string() {
                if s.kind == StrKind::Anomaly {
                    let n = watch::decode(&s.text).unwrap();
                    if n.det == Detector::Return {
                        assert_eq!(n.sev, Severity::Notice);
                        back.push((n.last_ns, plain(&s.text)));
                    }
                }
            }
            while feed.pop_flow().is_some() {}
            while feed.pop_dns().is_some() {}
            while feed.pop_payload().is_some() {}
        }
        assert!(!back.is_empty(), "no return");
        assert_eq!(back[0].0, OFFICE_LUNCH_BACK_NS, "{back:?}");
        assert!(
            back[0].1.starts_with("dana-laptop back-after 2 min"),
            "{back:?}"
        );
        assert!(
            back.iter()
                .any(|b| b.0 == OFFICE_LUNCH_BACK_NS + OFFICE_LUNCH_CYCLE_NS),
            "{back:?}"
        );
    }

    #[test]
    fn deterministic() {
        let run = || {
            let (mut demo, mut feed) = SyncDemo::new(7, 1.0);
            demo.advance_to(5_000_000_000);
            let mut v = Vec::new();
            feed.drain_events(usize::MAX, |e| v.push(*e));
            v
        };
        assert_eq!(run(), run());
    }

    #[test]
    fn emits_strings() {
        let (mut demo, mut feed) = SyncDemo::new(1, 1.0);
        demo.advance_to(10_000_000_000);
        let mut kinds = HashSet::new();
        while let Some(s) = feed.pop_string() {
            kinds.insert(s.kind);
        }
        assert!(kinds.contains(&StrKind::Sni));
        assert!(kinds.contains(&StrKind::Dns));
    }

    /// SCENES 0.1: every anomaly on screen was raised by a detector. Both
    /// demo profiles stage attacks only as packets: each event flagged
    /// `ANOMALY` is one the detectors marked, each anomaly line is one of
    /// their notes, and exactly the staged attacks are found.
    #[test]
    fn every_shown_anomaly_comes_from_a_detector() {
        use bitfrost_core::watch::{self, Detector};
        for (profile, secs, want) in [
            (
                DemoProfile::Office,
                150u64,
                vec![
                    Detector::PortScan,
                    Detector::NewDevice,
                    Detector::ArpSpoof,
                    Detector::RogueDhcp,
                    Detector::LlmnrPoison,
                    Detector::Return,
                    Detector::DnsTunnel,
                    Detector::CleartextLogin,
                ],
            ),
            (
                DemoProfile::Home,
                400,
                vec![
                    Detector::PortScan,
                    Detector::NewDevice,
                    Detector::ArpSpoof,
                    Detector::RogueDhcp,
                ],
            ),
        ] {
            let (mut demo, mut feed) = SyncDemo::open(&DemoOptions {
                profile,
                ..Default::default()
            });
            let (mut flagged, mut news) = (0u64, Vec::new());
            let mut t = 0;
            while t < secs * 1_000_000_000 {
                t += 100_000_000;
                demo.advance_to(t);
                feed.drain_events(usize::MAX, |e| {
                    if e.has(flags::ANOMALY) {
                        flagged += 1;
                    }
                });
                while let Some(s) = feed.pop_string() {
                    if s.kind == StrKind::Anomaly || s.vclass == VisualClass::Anomaly {
                        let n = watch::decode(&s.text).expect("anomaly lines are Watcher notes");
                        if n.new {
                            news.push(n.det);
                        }
                    }
                }
                while feed.pop_flow().is_some() {}
                while feed.pop_dns().is_some() {}
                while feed.pop_payload().is_some() {}
            }
            let w = demo.watch_stats();
            assert_eq!(flagged, w.marked, "{profile:?}: flagged events");
            assert_eq!(news.len() as u64, w.total(), "{profile:?}: {news:?}");
            let mut got: Vec<Detector> = news.clone();
            got.sort_by_key(|d| d.index());
            got.dedup();
            assert_eq!(got, want, "{profile:?}: {news:?}");
        }
    }
}
