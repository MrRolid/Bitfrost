//! The "home" demo profile (default of `bitfrost demo`): a US household with
//! about thirty devices, seen on a mirror port behind the router.
//!
//! Unlike the office generator (`synth.rs`, events directly) this one builds
//! real Ethernet frames and pushes them through the real classifier, exactly
//! like a replay. Names, RTT, L7 verdicts and every anomaly therefore come
//! from the same code that handles live traffic: the staged attacks are only
//! packets, and the detectors (`bitfrost_core::watch`) find them on their own
//! (SCENES 0.1: no anomaly that a detector did not produce).
//!
//! Dramaturgy is a deterministic timeline of about ten minutes that loops:
//! long calm passages (sensor polls, keepalives, light browsing), natural
//! swells (a stream, firmware updates, a backup) and attack episodes. The
//! current phase is published for the HUD ("DEMO · port scan") so a viewer
//! knows what is staged. `--traffic` scales the whole timeline: the load
//! of every phase (browsing, streams, transfers, bursts) follows it, while
//! device heartbeats (sensor polls, keepalives) keep their real periods;
//! traffic 0 is silence.
//!
//! Addresses: LAN 192.168.1.0/24 (router .1), public peers only from the
//! documentation ranges (192.0.2.0/24, 198.51.100.0/24, 203.0.113.0/24,
//! 2001:db8::/32); all names are fictional (`.example`). Vendor prefixes
//! (OUI) match the devices; phones use private (randomised) addresses.
//!
//! The generator is a pure function of the seed and the simulated time: it
//! works in fixed chunks of simulated time, so the same seed gives the same
//! packets however the caller advances the clock.

use std::cmp::Ordering as CmpOrdering;
use std::collections::BinaryHeap;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU8, Ordering};
use std::time::{Duration, Instant};

use bitfrost_core::app::quic;
use bitfrost_core::classifier::{Classifier, Config, RawPacket};
use bitfrost_core::parse::{LinkDir, linktype, tcpflag};
use bitfrost_core::pktgen::{self, Eth, Ip, Proto};
use bitfrost_core::watch::Detector;
use bitfrost_core::{Rng, SourceInfo, SourceKind};

use crate::feed::{self, Feed, FeedSink};
use crate::fixtures::captured;

/// Simulated time is generated in chunks of this length.
pub const CHUNK_NS: u64 = 100_000_000;
const MS: u64 = 1_000_000;
const S: u64 = 1_000_000_000;
const MSS: usize = 1448;

// ---------------------------------------------------------------- timeline

/// One phase of the demo timeline.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
#[repr(u8)]
pub enum Phase {
    /// Devices check in, sensor polls, light browsing.
    Evening = 1,
    /// The TV starts a stream, later the Chromecast joins.
    Stream = 2,
    Calm = 3,
    /// Attack: the compromised garage camera scans the NAS and the router.
    PortScan = 4,
    /// The Sonos speakers play music.
    Music = 5,
    /// Firmware updates: the Shelly relays, the TV, the console.
    Update = 6,
    /// Attack: an unknown phone joins the network.
    NewDevice = 7,
    /// Attack: the compromised Windows laptop poisons the gateway's ARP
    /// entry on the NAS and Home Assistant.
    ArpSpoof = 8,
    /// Attack: a guest's travel router answers DHCP with itself as gateway.
    RogueDhcp = 9,
    /// Reserved (no detector yet, skipped).
    DnsTunnel = 10,
    /// Attack: the compromised camera answers LLMNR names it does not own.
    LlmnrPoison = 11,
    /// The laptop backs up to the NAS, the NAS to the cloud.
    Backup = 12,
    /// Only sensors and keepalives; the vacuum cleans.
    Night = 13,
}

impl Phase {
    pub const ALL: [Phase; 13] = [
        Phase::Evening,
        Phase::Stream,
        Phase::Calm,
        Phase::PortScan,
        Phase::Music,
        Phase::Update,
        Phase::NewDevice,
        Phase::ArpSpoof,
        Phase::RogueDhcp,
        Phase::DnsTunnel,
        Phase::LlmnrPoison,
        Phase::Backup,
        Phase::Night,
    ];

    /// Message id of the HUD label (`demo-phase-*` in the .ftl files).
    pub fn key(self) -> &'static str {
        match self {
            Phase::Evening => "demo-phase-evening",
            Phase::Stream => "demo-phase-stream",
            Phase::Calm => "demo-phase-calm",
            Phase::PortScan => "demo-phase-port-scan",
            Phase::Music => "demo-phase-music",
            Phase::Update => "demo-phase-update",
            Phase::NewDevice => "demo-phase-new-device",
            Phase::ArpSpoof => "demo-phase-arp-spoof",
            Phase::RogueDhcp => "demo-phase-rogue-dhcp",
            Phase::DnsTunnel => "demo-phase-dns-tunnel",
            Phase::LlmnrPoison => "demo-phase-llmnr",
            Phase::Backup => "demo-phase-backup",
            Phase::Night => "demo-phase-night",
        }
    }

    pub fn from_u8(v: u8) -> Option<Phase> {
        Phase::ALL.iter().copied().find(|p| *p as u8 == v)
    }

    /// The detector that must find this staged attack (None: not an attack).
    pub fn detector(self) -> Option<Detector> {
        match self {
            Phase::PortScan => Some(Detector::PortScan),
            Phase::NewDevice => Some(Detector::NewDevice),
            Phase::ArpSpoof => Some(Detector::ArpSpoof),
            Phase::RogueDhcp => Some(Detector::RogueDhcp),
            Phase::DnsTunnel => Some(Detector::DnsTunnel),
            Phase::LlmnrPoison => Some(Detector::LlmnrPoison),
            _ => None,
        }
    }

    /// Light browsing relative to the evening.
    fn browsing(self) -> f64 {
        match self {
            Phase::Night => 0.25,
            Phase::Update | Phase::Backup => 0.7,
            Phase::Stream | Phase::PortScan => 0.8,
            Phase::NewDevice => 1.2,
            _ => 1.0,
        }
    }
}

/// The script: phase and its length in seconds. Attack slots whose detector
/// does not exist yet are skipped (the loop gets shorter).
/// The port scan comes first: its first probe goes out 20 s after the
/// start (the phase begins at 16 s, the camera probes 4 s into it), so a
/// viewer sees an anomaly quickly. Attacks alternate with calm passages.
const SCRIPT: [(Phase, u64); 13] = [
    (Phase::Evening, 16),
    (Phase::PortScan, 34),
    (Phase::Stream, 100),
    (Phase::ArpSpoof, 30),
    (Phase::Calm, 50),
    (Phase::Music, 60),
    (Phase::Update, 50),
    (Phase::NewDevice, 40),
    (Phase::RogueDhcp, 30),
    (Phase::Backup, 70),
    (Phase::DnsTunnel, 30),
    (Phase::LlmnrPoison, 30),
    (Phase::Night, 90),
];

#[derive(Clone, Debug)]
pub struct Timeline {
    /// (phase, start, end) in ns within one loop.
    slots: Vec<(Phase, u64, u64)>,
    len: u64,
}

impl Default for Timeline {
    fn default() -> Self {
        Timeline::new()
    }
}

impl Timeline {
    pub fn new() -> Timeline {
        let mut slots = Vec::new();
        let mut t = 0;
        for (p, secs) in SCRIPT {
            if p.detector().is_some_and(|d| !d.enabled()) {
                continue;
            }
            slots.push((p, t, t + secs * S));
            t += secs * S;
        }
        Timeline { slots, len: t }
    }

    /// Length of one loop (ns).
    pub fn len_ns(&self) -> u64 {
        self.len
    }

    pub fn slots(&self) -> &[(Phase, u64, u64)] {
        &self.slots
    }

    /// Phase at simulated time `t`: (phase, its start in absolute time).
    pub fn at(&self, t: u64) -> (Phase, u64) {
        let lp = t / self.len;
        let off = t % self.len;
        let i = self
            .slots
            .iter()
            .position(|&(_, a, b)| off >= a && off < b)
            .unwrap_or(0);
        let (p, a, _) = self.slots[i];
        (p, lp * self.len + a)
    }

    /// Absolute start of every phase in `[0, until)`.
    pub fn starts(&self, from: u64, until: u64) -> Vec<(Phase, u64)> {
        let mut v = Vec::new();
        let first = from / self.len;
        let last = until / self.len;
        for lp in first..=last {
            for &(p, a, _) in &self.slots {
                let t = lp * self.len + a;
                if t >= from && t < until {
                    v.push((p, t));
                }
            }
        }
        v
    }
}

// ---------------------------------------------------------------- devices

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Addr {
    V4([u8; 4]),
    V6([u8; 16]),
}

struct Dev {
    host: &'static str,
    mac: [u8; 6],
    last: u8,
    /// On Wi-Fi (a few ms of LAN RTT) rather than wired (a fraction of one).
    wifi: bool,
    /// DHCP vendor class.
    vendor: &'static str,
}

const fn d(host: &'static str, mac: [u8; 6], last: u8, wifi: bool, vendor: &'static str) -> Dev {
    Dev {
        host,
        mac,
        last,
        wifi,
        vendor,
    }
}

const DEVS: [Dev; 30] = [
    d(
        "router",
        [0x50, 0xc7, 0xbf, 0x5e, 0x10, 0x01],
        1,
        false,
        "udhcp 1.36",
    ),
    d(
        "homeassistant",
        [0xdc, 0xa6, 0x32, 0x4b, 0x21, 0x7e],
        10,
        false,
        "dhcpcd-10.0.6",
    ),
    d(
        "shellyplus1-kitchen",
        [0xc4, 0x5b, 0xbe, 0x61, 0x0a, 0x11],
        21,
        true,
        "ESP32",
    ),
    d(
        "shellyplus1-porch",
        [0xc4, 0x5b, 0xbe, 0x61, 0x0a, 0x12],
        22,
        true,
        "ESP32",
    ),
    d(
        "shellyplus2pm-hall",
        [0x08, 0x3a, 0xf2, 0x3c, 0x77, 0x01],
        23,
        true,
        "ESP32",
    ),
    d(
        "shellyplus2pm-garage",
        [0x08, 0x3a, 0xf2, 0x3c, 0x77, 0x02],
        24,
        true,
        "ESP32",
    ),
    d(
        "shellyplug-us-desk",
        [0x84, 0xcc, 0xa8, 0x9e, 0x40, 0x31],
        25,
        true,
        "ESP8266",
    ),
    d(
        "shellyplug-us-tv",
        [0x84, 0xcc, 0xa8, 0x9e, 0x40, 0x32],
        26,
        true,
        "ESP8266",
    ),
    d(
        "shellyplug-us-fridge",
        [0x84, 0xcc, 0xa8, 0x9e, 0x40, 0x33],
        27,
        true,
        "ESP8266",
    ),
    d(
        "shellydimmer-bedroom",
        [0x30, 0xae, 0xa4, 0x12, 0x5d, 0x08],
        28,
        true,
        "ESP32",
    ),
    d(
        "esphome-ble-living",
        [0x24, 0x0a, 0xc4, 0x7a, 0x01, 0x01],
        31,
        true,
        "ESP32",
    ),
    d(
        "esphome-ble-bedroom",
        [0x24, 0x0a, 0xc4, 0x7a, 0x01, 0x02],
        32,
        true,
        "ESP32",
    ),
    d(
        "esphome-ble-garage",
        [0xa4, 0xcf, 0x12, 0x55, 0x09, 0x03],
        33,
        true,
        "ESP32",
    ),
    d(
        "nas",
        [0x00, 0x11, 0x32, 0x8c, 0x4e, 0x20],
        40,
        false,
        "udhcp 1.32",
    ),
    d(
        "hp-laserjet",
        [0x3c, 0xd9, 0x2b, 0x6f, 0x12, 0x41],
        41,
        true,
        "Hewlett-Packard",
    ),
    d(
        "chromecast-den",
        [0xf4, 0xf5, 0xd8, 0x21, 0x9c, 0x50],
        50,
        true,
        "dhcpcd-9.4",
    ),
    d(
        "roku-tv-living",
        [0xb0, 0xa7, 0x37, 0x44, 0x01, 0x51],
        51,
        false,
        "Roku",
    ),
    d(
        "sonos-kitchen",
        [0x00, 0x0e, 0x58, 0xa1, 0xb2, 0x52],
        52,
        true,
        "Sonos",
    ),
    d(
        "hue-bridge",
        [0x00, 0x17, 0x88, 0x6b, 0x0c, 0x53],
        53,
        false,
        "udhcp 1.31",
    ),
    d(
        "sonos-living",
        [0x48, 0xa6, 0xb8, 0x0d, 0x3e, 0x54],
        54,
        true,
        "Sonos",
    ),
    d(
        "alex-iphone",
        [0x5a, 0x3f, 0x91, 0x0c, 0x7e, 0x60],
        60,
        true,
        "iOS",
    ),
    d(
        "sam-pixel",
        [0x96, 0x2d, 0x44, 0xb1, 0x08, 0x61],
        61,
        true,
        "android-dhcp-14",
    ),
    d(
        "alex-macbook",
        [0xf0, 0x18, 0x98, 0x3a, 0x6c, 0x70],
        70,
        true,
        "macOS",
    ),
    d(
        "LAPTOP-4H7K2QX",
        [0x00, 0x1b, 0x21, 0x9a, 0x5f, 0x71],
        71,
        true,
        "MSFT 5.0",
    ),
    d(
        "family-ipad",
        [0x3c, 0x22, 0xfb, 0x18, 0x77, 0x72],
        72,
        true,
        "iPadOS",
    ),
    d(
        "doorbell-front",
        [0x18, 0xb4, 0x30, 0x2e, 0x91, 0x80],
        80,
        true,
        "Nest",
    ),
    d(
        "ipcam-garage",
        [0x02, 0x1a, 0x7c, 0x33, 0x85, 0x85],
        85,
        true,
        "udhcp 1.24",
    ),
    d(
        "playstation",
        [0x00, 0xd9, 0xd1, 0x5c, 0x21, 0x90],
        90,
        false,
        "PS5",
    ),
    d(
        "vacuum",
        [0x50, 0x14, 0x79, 0x08, 0x6a, 0x91],
        91,
        true,
        "iRobot",
    ),
    d(
        "thermostat",
        [0x44, 0x61, 0x32, 0x7b, 0x02, 0x92],
        92,
        true,
        "ecobee",
    ),
];

/// The household phone of the return episode (a private Wi-Fi MAC, not
/// one of the always-on devices).
const PHONE_MAC: [u8; 6] = [0x6e, 0x3a, 0x91, 0x07, 0x5c, 0x2b];
const PHONE_LAST: u8 = 118;
const PHONE_HOST: &str = "Kims-iPhone";

const ROUTER: usize = 0;
const HA: usize = 1;
const SHELLY: std::ops::Range<usize> = 2..10;
const ESP: std::ops::Range<usize> = 10..13;
const NAS: usize = 13;
const PRINTER: usize = 14;
const CAST: usize = 15;
const TV: usize = 16;
const SONOS_K: usize = 17;
const HUE: usize = 18;
const SONOS_L: usize = 19;
const IPHONE: usize = 20;
const PIXEL: usize = 21;
const MACBOOK: usize = 22;
const WINDOWS: usize = 23;
const IPAD: usize = 24;
const DOORBELL: usize = 25;
const CAMERA: usize = 26;
const CONSOLE: usize = 27;
const VACUUM: usize = 28;
const THERMOSTAT: usize = 29;
/// People's devices that browse.
const BROWSERS: [usize; 5] = [IPHONE, PIXEL, MACBOOK, WINDOWS, IPAD];

/// The router's DHCP OFFER / ACK: itself as server, gateway and DNS.
fn router_dhcp(msg_type: u8, mac: [u8; 6], ip: [u8; 4]) -> Vec<u8> {
    let r = lan_ip(DEVS[ROUTER].last);
    pktgen::dhcp_v4_server(msg_type, mac, ip, r, r, r)
}

fn lan_ip(last: u8) -> [u8; 4] {
    [192, 168, 1, last]
}

/// The household's IPv6 prefix (2001:db8:1::/48 is the demo LAN).
fn lan_ip6(last: u8) -> [u8; 16] {
    let mut a = [0u8; 16];
    a[..6].copy_from_slice(&[0x20, 0x01, 0x0d, 0xb8, 0x00, 0x01]);
    a[15] = last;
    a
}

/// Mirror port at a home router: a few ms of Wi-Fi, a fraction of a ms wired.
fn lan_rtt(dev: usize) -> u64 {
    let h = (dev as u64 * 2_654_435_761) % 1000;
    if DEVS[dev].wifi {
        1_800_000 + h * 4_000
    } else {
        150_000 + h * 200
    }
}

// ---------------------------------------------------------------- servers

struct Srv {
    name: &'static str,
    ip: Addr,
    /// Round trip from the house (ms).
    rtt_ms: f32,
}

const fn v4(name: &'static str, a: [u8; 4], rtt_ms: f32) -> Srv {
    Srv {
        name,
        ip: Addr::V4(a),
        rtt_ms,
    }
}

const fn v6(name: &'static str, last: [u8; 2], rtt_ms: f32) -> Srv {
    Srv {
        name,
        ip: Addr::V6([
            0x20, 0x01, 0x0d, 0xb8, 0x00, 0x99, 0, 0, 0, 0, 0, 0, 0, 0, last[0], last[1],
        ]),
        rtt_ms,
    }
}

const SRV_VIDEO: usize = 0;
const SRV_TUBE: usize = 1;
const SRV_MUSIC: usize = 2;
const SRV_FW: usize = 3;
const SRV_TVOS: usize = 4;
const SRV_GAME: usize = 5;
const SRV_DOORCAM: usize = 6;
const SRV_VACUUM: usize = 7;
const SRV_HUE: usize = 8;
const SRV_THERMO: usize = 9;
const SRV_BACKUP: usize = 10;
const SRV_PUSH_IOS: usize = 11;
const SRV_PUSH_AND: usize = 12;
const SRV_NTP: usize = 13;
const SRV_WEATHER: usize = 14;
const SRV_SYNC: usize = 15;
const SRV_TELEMETRY: usize = 16;
const SRV_CAMRELAY: usize = 17;
const SRV_BACKDROP: usize = 18;
const SRV_PHOTOS: usize = 19;
/// First browsing site.
const SITES: usize = 20;

const SERVERS: [Srv; 32] = [
    v4("edge-7.vidstream.example", [203, 0, 113, 21], 11.0),
    v6("r4.tubecdn.example", [0x01, 0x37], 9.0),
    v4("audio.tunecast.example", [198, 51, 100, 44], 18.0),
    v4("fw.iot-updates.example", [198, 51, 100, 80], 96.0),
    v4("updates.tvos.example", [203, 0, 113, 60], 14.0),
    v4("patch.gamenet.example", [203, 0, 113, 70], 16.0),
    v4("upload.doorcam.example", [198, 51, 100, 90], 24.0),
    v4("mqtt.vacuumcloud.example", [198, 51, 100, 100], 41.0),
    v4("bridge.lightcloud.example", [198, 51, 100, 110], 29.0),
    v4("api.thermo-cloud.example", [198, 51, 100, 120], 33.0),
    v4("backup.cloudvault.example", [192, 0, 2, 50], 21.0),
    v4("push.phone-os.example", [192, 0, 2, 60], 19.0),
    v6("mtalk.mobile-push.example", [0x02, 0x61], 17.0),
    v4("time.ntp-pool.example", [192, 0, 2, 123], 12.0),
    v4("api.weather-feed.example", [198, 51, 100, 130], 27.0),
    v4("sync.clouddrive.example", [192, 0, 2, 70], 15.0),
    v4("telemetry.tvos.example", [203, 0, 113, 61], 14.0),
    v4("p2p.camrelay.example", [203, 0, 113, 200], 182.0),
    v4("backdrop.tubecdn.example", [203, 0, 113, 38], 9.0),
    v6("photos.picshare.example", [0x03, 0x19], 13.0),
    // Browsing.
    v4("news.daily-herald.example", [192, 0, 2, 80], 13.0),
    v4("www.recipe-box.example", [198, 51, 100, 140], 31.0),
    v6("shop.megamart.example", [0x04, 0x22], 10.0),
    v4("scores.sports-now.example", [203, 0, 113, 90], 22.0),
    v6("mail.webmail.example", [0x05, 0x31], 12.0),
    v4("docs.office-suite.example", [192, 0, 2, 90], 16.0),
    v6("social.photogram.example", [0x06, 0x48], 14.0),
    v4("maps.route-finder.example", [198, 51, 100, 150], 25.0),
    v4("video.clipshare.example", [203, 0, 113, 100], 9.0),
    v4("forum.diy-home.example", [198, 51, 100, 160], 48.0),
    v4("www.wiki-encyclopedia.example", [192, 0, 2, 100], 38.0),
    v4("radar.weather-feed.example", [198, 51, 100, 131], 27.0),
];

fn srv_rtt(i: usize) -> u64 {
    (SERVERS[i].rtt_ms * 1e6) as u64
}

// ---------------------------------------------------------------- packets

#[derive(Clone, Copy, Debug)]
struct Ep {
    mac: [u8; 6],
    ip: Addr,
}

fn dev_ep(dev: usize) -> Ep {
    Ep {
        mac: DEVS[dev].mac,
        ip: Addr::V4(lan_ip(DEVS[dev].last)),
    }
}

fn dev_ep6(dev: usize) -> Ep {
    Ep {
        mac: DEVS[dev].mac,
        ip: Addr::V6(lan_ip6(DEVS[dev].last)),
    }
}

/// A public server as seen on the LAN: behind the router's MAC.
fn srv_ep(i: usize) -> Ep {
    Ep {
        mac: DEVS[ROUTER].mac,
        ip: SERVERS[i].ip,
    }
}

fn ip_of(src: Ep, dst: Ep) -> Ip {
    match (src.ip, dst.ip) {
        (Addr::V4(a), Addr::V4(b)) => Ip::v4(a, b),
        (Addr::V6(a), Addr::V6(b)) => Ip::v6(a, b),
        // Never mixed by construction; keep the source family.
        (Addr::V4(a), Addr::V6(_)) => Ip::v4(a, [0, 0, 0, 0]),
        (Addr::V6(a), Addr::V4(_)) => Ip::v6(a, [0; 16]),
    }
}

/// One TCP connection with real sequence numbers (the RTT tracker uses them).
#[derive(Clone, Copy, Debug)]
struct Tcp {
    c: Ep,
    s: Ep,
    cp: u16,
    sp: u16,
    cseq: u32,
    sseq: u32,
    rtt: u64,
}

#[derive(Clone, Copy, Debug)]
struct Udp {
    c: Ep,
    s: Ep,
    cp: u16,
    sp: u16,
    rtt: u64,
}

struct Out {
    ts: u64,
    seq: u64,
    data: Vec<u8>,
    wire: u32,
}

impl PartialEq for Out {
    fn eq(&self, o: &Self) -> bool {
        (self.ts, self.seq) == (o.ts, o.seq)
    }
}
impl Eq for Out {}
impl PartialOrd for Out {
    fn partial_cmp(&self, o: &Self) -> Option<CmpOrdering> {
        Some(self.cmp(o))
    }
}
impl Ord for Out {
    // Reversed: BinaryHeap pops the earliest frame.
    fn cmp(&self, o: &Self) -> CmpOrdering {
        (o.ts, o.seq).cmp(&(self.ts, self.seq))
    }
}

/// Transport of a long transfer.
#[derive(Clone, Copy, Debug)]
enum Wire {
    Tcp(Tcp),
    Quic(Udp),
}

/// A long transfer that runs chunk by chunk: bursts of `burst` bytes every
/// `period` (one burst = one segment of a stream, one block of a backup),
/// sent at `rate` bytes/s inside the burst.
#[derive(Clone, Debug)]
struct Transfer {
    wire: Wire,
    /// Data flows from the client to the server.
    up: bool,
    burst: u64,
    period: u64,
    rate: f64,
    next_burst: u64,
    left: u64,
    next_pkt: u64,
    until: u64,
    sent: u32,
    /// Plaintext request that opens each burst (HTTP range, SMB write...).
    ask: &'static str,
}

#[derive(Clone, Debug)]
struct Scan {
    src: usize,
    dst: usize,
    ports: Vec<u16>,
    open: &'static [u16],
    i: usize,
    next: u64,
    gap: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Task {
    ShellyPoll(usize),
    ShellyMqtt(usize),
    Coiot(usize),
    EspAdv(usize),
    Announce(usize),
    HaBrowse,
    Ssdp(usize),
    MSearch(usize),
    Browse,
    Feed(usize),
    Push(usize),
    Keepalive(usize),
    Ntp(usize),
    CloudSync(usize),
    Weather,
    Backdrop,
    TvTelemetry,
    ArpRefresh,
    CamRelay,
    HueEvents,
    DoorbellClip,
    VacuumMap,
    LanDns,
    OddDns,
}

/// TTLs the home resolver hands out (seconds): short ones let leaves fall
/// during the demo, long ones stay.
const DNS_TTLS: [u32; 7] = [30, 60, 90, 120, 300, 600, 3600];

#[derive(Clone, Copy, Debug)]
struct Timer {
    next: u64,
    period: u64,
    /// Fraction of the period added at random (0..jitter).
    jitter: f32,
    /// Follows `--traffic` (sensor polls and keepalives do not).
    scaled: bool,
    task: Task,
}

/// Packet-level home network generator.
pub struct Home {
    rng: Rng,
    timeline: Timeline,
    load: f64,
    traffic: u8,
    /// End of the generated time (chunk boundary).
    gen_ns: u64,
    pending: BinaryHeap<Out>,
    seq: u64,
    timers: Vec<Timer>,
    transfers: Vec<Transfer>,
    scans: Vec<Scan>,
    ports: [u16; DEVS.len()],
    /// Persistent connections (opened at check-in, kept across loops).
    mqtt: Vec<Option<Tcp>>,
    esp_api: Vec<Option<Tcp>>,
    cloud: Vec<Option<Tcp>>,
    hue_events: Option<Tcp>,
    /// The guest that joined in this loop (MAC, IP).
    guest: Option<([u8; 6], [u8; 4])>,
    /// The guest has its address from this time on (it browses only then).
    guest_from: u64,
    loop_index: u64,
}

pub const TRAFFIC_LOAD: [f64; 4] = [0.0, 0.3, 1.0, 2.5];

fn hash(s: &str) -> u32 {
    s.bytes().fold(0x811c_9dc5u32, |h, b| {
        (h ^ b as u32).wrapping_mul(0x0100_0193)
    })
}

impl Home {
    pub fn new(seed: u64, intensity: f32, traffic: u8) -> Home {
        let traffic = traffic.min(3);
        let load = intensity.max(0.01) as f64 * TRAFFIC_LOAD[traffic as usize];
        let mut h = Home {
            rng: Rng::new(seed ^ 0x40_4d45),
            timeline: Timeline::new(),
            load,
            traffic,
            gen_ns: 0,
            pending: BinaryHeap::new(),
            seq: 0,
            timers: Vec::new(),
            transfers: Vec::new(),
            scans: Vec::new(),
            ports: [0; DEVS.len()],
            mqtt: vec![None; DEVS.len()],
            esp_api: vec![None; DEVS.len()],
            cloud: vec![None; DEVS.len()],
            hue_events: None,
            guest: None,
            guest_from: u64::MAX,
            loop_index: 0,
        };
        for (i, p) in h.ports.iter_mut().enumerate() {
            *p = 49_152 + (i as u16 * 397) % 9000;
        }
        h.install_timers();
        h
    }

    pub fn timeline(&self) -> &Timeline {
        &self.timeline
    }

    pub fn traffic(&self) -> u8 {
        self.traffic
    }

    /// The phase at `t` (None with traffic 0: nothing is staged).
    pub fn phase_at(&self, t: u64) -> Option<Phase> {
        (self.traffic > 0).then(|| self.timeline.at(t).0)
    }

    fn timer(&mut self, first_s: f64, period_s: f64, jitter: f32, scaled: bool, task: Task) {
        let period = (period_s * 1e9) as u64;
        self.timers.push(Timer {
            next: (first_s * 1e9) as u64,
            period,
            jitter,
            scaled,
            task,
        });
    }

    fn install_timers(&mut self) {
        // Home Assistant polls every Shelly over HTTP, the Shellys publish
        // over MQTT; the first-generation plugs also send CoIoT multicast.
        for (k, i) in SHELLY.enumerate() {
            let k = k as f64;
            self.timer(6.0 + k * 3.7, 30.0, 0.05, false, Task::ShellyPoll(i));
            self.timer(9.0 + k * 1.9, 15.0, 0.1, false, Task::ShellyMqtt(i));
            if DEVS[i].vendor == "ESP8266" {
                self.timer(4.0 + k, 15.0, 0.05, false, Task::Coiot(i));
            }
        }
        // BLE proxies relay the thermometers' advertisements.
        for (k, i) in ESP.enumerate() {
            self.timer(5.0 + k as f64 * 0.7, 2.5, 0.6, false, Task::EspAdv(i));
        }
        // mDNS announcements of every device with a service.
        for (k, i) in [
            HA,
            SHELLY.start,
            3,
            4,
            5,
            6,
            7,
            8,
            9,
            10,
            11,
            12,
            NAS,
            PRINTER,
            CAST,
            SONOS_K,
            HUE,
            SONOS_L,
        ]
        .into_iter()
        .enumerate()
        {
            self.timer(20.0 + k as f64 * 4.1, 120.0, 0.2, false, Task::Announce(i));
        }
        self.timer(14.0, 120.0, 0.1, false, Task::HaBrowse);
        for (k, i) in [ROUTER, TV, SONOS_K, SONOS_L].into_iter().enumerate() {
            self.timer(3.0 + k as f64 * 7.0, 60.0, 0.15, false, Task::Ssdp(i));
        }
        for (k, i) in [IPHONE, PIXEL, IPAD].into_iter().enumerate() {
            self.timer(40.0 + k as f64 * 33.0, 90.0, 0.5, true, Task::MSearch(i));
        }
        // People.
        self.timer(2.0, 0.8, 1.0, true, Task::Browse);
        for (k, i) in [IPHONE, PIXEL, IPAD].into_iter().enumerate() {
            self.timer(8.0 + k as f64 * 5.0, 6.0, 1.0, true, Task::Feed(i));
        }
        for (k, i) in [IPHONE, PIXEL, IPAD, MACBOOK].into_iter().enumerate() {
            self.timer(11.0 + k as f64 * 13.0, 240.0, 0.2, false, Task::Push(i));
        }
        for (k, i) in [MACBOOK, WINDOWS].into_iter().enumerate() {
            self.timer(17.0 + k as f64 * 9.0, 20.0, 0.5, true, Task::CloudSync(i));
        }
        // Cloud keepalives of the gadgets.
        for (k, i) in [DOORBELL, VACUUM, HUE, THERMOSTAT, CONSOLE]
            .into_iter()
            .enumerate()
        {
            self.timer(12.0 + k as f64 * 2.3, 30.0, 0.1, false, Task::Keepalive(i));
        }
        for (k, i) in [
            HA, NAS, TV, CAST, SONOS_K, IPHONE, MACBOOK, WINDOWS, THERMOSTAT, CONSOLE,
        ]
        .into_iter()
        .enumerate()
        {
            self.timer(25.0 + k as f64 * 19.0, 300.0, 0.1, false, Task::Ntp(i));
        }
        self.timer(31.0, 300.0, 0.0, false, Task::Weather);
        self.timer(36.0, 60.0, 0.2, false, Task::Backdrop);
        self.timer(18.0, 10.0, 0.4, true, Task::TvTelemetry);
        self.timer(42.0, 8.0, 0.5, false, Task::ArpRefresh);
        self.timer(15.0, 30.0, 0.1, false, Task::CamRelay);
        self.timer(7.0, 6.0, 0.8, false, Task::HueEvents);
        self.timer(95.0, 180.0, 0.3, false, Task::DoorbellClip);
        self.timer(3.5, 12.0, 0.5, false, Task::LanDns);
        self.timer(9.5, 45.0, 0.4, true, Task::OddDns);
    }

    fn port(&mut self, dev: usize) -> u16 {
        let p = &mut self.ports[dev];
        *p = if *p >= 60_999 { 49_152 } else { *p + 1 };
        *p
    }

    fn push(&mut self, ts: u64, full: Vec<u8>) {
        let wire = full.len() as u32;
        let data = captured(linktype::ETHERNET, &full).to_vec();
        self.seq += 1;
        self.pending.push(Out {
            ts,
            seq: self.seq,
            data,
            wire,
        });
    }

    fn frame(&mut self, ts: u64, src: Ep, dst: Ep, proto: Proto, payload: &[u8]) {
        let f = pktgen::frame(&Eth::new(src.mac, dst.mac), ip_of(src, dst), proto, payload);
        self.push(ts, f);
    }

    fn udp(&mut self, ts: u64, src: Ep, dst: Ep, sport: u16, dport: u16, payload: &[u8]) {
        self.frame(ts, src, dst, Proto::Udp { sport, dport }, payload);
    }

    /// One TCP segment; advances the sender's sequence number.
    fn seg(&mut self, ts: u64, c: &mut Tcp, from_client: bool, flags: u8, payload: &[u8]) {
        let (src, dst, sp, dp, seq, ack) = if from_client {
            (c.c, c.s, c.cp, c.sp, c.cseq, c.sseq)
        } else {
            (c.s, c.c, c.sp, c.cp, c.sseq, c.cseq)
        };
        self.frame(
            ts,
            src,
            dst,
            Proto::Tcp {
                sport: sp,
                dport: dp,
                flags,
                seq,
                ack,
            },
            payload,
        );
        let adv = payload.len() as u32 + (flags & (tcpflag::SYN | tcpflag::FIN) != 0) as u32;
        if from_client {
            c.cseq = c.cseq.wrapping_add(adv);
        } else {
            c.sseq = c.sseq.wrapping_add(adv);
        }
    }

    /// Open a TCP connection; returns it and the time after the handshake.
    fn connect(&mut self, t: u64, c: Ep, s: Ep, sp: u16, cdev: usize, rtt: u64) -> (Tcp, u64) {
        let cp = self.port(cdev);
        let mut k = Tcp {
            c,
            s,
            cp,
            sp,
            cseq: self.rng.next_u32(),
            sseq: self.rng.next_u32(),
            rtt,
        };
        self.seg(t, &mut k, true, tcpflag::SYN, b"");
        self.seg(t + rtt, &mut k, false, tcpflag::SYN | tcpflag::ACK, b"");
        self.seg(t + rtt + 40_000, &mut k, true, tcpflag::ACK, b"");
        (k, t + rtt + 80_000)
    }

    fn close(&mut self, t: u64, k: &mut Tcp) {
        let rtt = k.rtt;
        self.seg(t, k, true, tcpflag::FIN | tcpflag::ACK, b"");
        self.seg(t + rtt, k, false, tcpflag::FIN | tcpflag::ACK, b"");
        self.seg(t + rtt + 30_000, k, true, tcpflag::ACK, b"");
    }

    /// Request (client) and a response of `resp` bytes; returns the end.
    fn exchange(&mut self, t: u64, k: &mut Tcp, req: &[u8], resp: &[u8]) -> u64 {
        self.seg(t, k, true, tcpflag::ACK | tcpflag::PSH, req);
        let mut tt = t + k.rtt;
        let n = resp.len().div_ceil(MSS).max(1);
        for (i, chunk) in resp.chunks(MSS).enumerate() {
            let fl = if i + 1 == n {
                tcpflag::ACK | tcpflag::PSH
            } else {
                tcpflag::ACK
            };
            self.seg(tt, k, false, fl, chunk);
            if i % 2 == 1 || i + 1 == n {
                self.seg(tt + 60_000, k, true, tcpflag::ACK, b"");
            }
            tt += 120_000;
        }
        tt
    }

    fn dns(&mut self, t: u64, dev: usize, name: &str, srv: usize) -> u64 {
        let c = dev_ep(dev);
        let r = dev_ep(ROUTER);
        let id = self.rng.next_u32() as u16;
        let sp = self.port(dev);
        let v6 = matches!(SERVERS[srv].ip, Addr::V6(_));
        let qtype = if v6 { 28 } else { 1 };
        let q = pktgen::dns_query(id, name, qtype);
        self.udp(t, c, r, sp, 53, &q);
        // The router's forwarder: cached answers are quick.
        let cached = self.rng.chance(0.6);
        let delay = lan_rtt(dev)
            + if cached {
                300_000
            } else {
                srv_rtt(SRV_NTP) + 2_000_000
            };
        // The firmware server's resolver is flaky: now and then SERVFAIL,
        // and the device asks again.
        if !cached && srv == SRV_FW && self.rng.chance(0.25) {
            let fail = pktgen::dns_answer(id, name, qtype, 2, &[]);
            self.udp(t + delay, r, c, 53, sp, &fail);
            return self.dns(t + delay + 400 * MS, dev, name, srv);
        }
        let h = hash(name);
        let ttl = DNS_TTLS[(h >> 3) as usize % DNS_TTLS.len()];
        // A quarter of the services sit behind a CDN: a CNAME chain.
        let edge;
        let (owner, mut rrs) = if h.is_multiple_of(4) {
            let mut parts = name.splitn(2, '.');
            let (head, rest) = (parts.next().unwrap_or(""), parts.next().unwrap_or(""));
            let site = rest.split('.').next().unwrap_or("");
            edge = format!("{site}-{head}.edge.example.net");
            (
                edge.as_str(),
                vec![pktgen::DnsRr::Cname(name, edge.as_str(), 300)],
            )
        } else {
            (name, Vec::new())
        };
        match SERVERS[srv].ip {
            Addr::V4(a) => rrs.push(pktgen::DnsRr::A(owner, a, ttl)),
            Addr::V6(a) => rrs.push(pktgen::DnsRr::Aaaa(owner, a, ttl)),
        }
        let a = pktgen::dns_answer(id, name, qtype, 0, &rrs);
        self.udp(t + delay, r, c, 53, sp, &a);
        t + delay + 200_000
    }

    /// A question to the router's local zone (`home.arpa`) or about a
    /// name that does not exist: answered from the router at once.
    fn dns_local(
        &mut self,
        t: u64,
        dev: usize,
        name: &str,
        qtype: u16,
        rcode: u8,
        rrs: &[pktgen::DnsRr<'_>],
    ) {
        let c = dev_ep(dev);
        let r = dev_ep(ROUTER);
        let id = self.rng.next_u32() as u16;
        let sp = self.port(dev);
        let q = pktgen::dns_query(id, name, qtype);
        self.udp(t, c, r, sp, 53, &q);
        let a = pktgen::dns_answer(id, name, qtype, rcode, rrs);
        self.udp(t + lan_rtt(dev) + 250_000, r, c, 53, sp, &a);
    }

    /// Home Assistant and the NAS resolve the LAN: a device by name, an
    /// address back to its name (PTR), and the printer's IPv6 address,
    /// which it does not have (an empty answer).
    fn lan_dns(&mut self, t: u64) {
        let n = DEVS.len() as u32 - 1;
        let dev = 1 + self.rng.below(n) as usize;
        let host = format!("{}.home.arpa", DEVS[dev].host.to_ascii_lowercase());
        let ip = [192, 168, 1, DEVS[dev].last];
        match self.rng.below(3) {
            0 => self.dns_local(t, HA, &host, 1, 0, &[pktgen::DnsRr::A(&host, ip, 60)]),
            1 => {
                let rev = format!("{}.1.168.192.in-addr.arpa", DEVS[dev].last);
                self.dns_local(t, NAS, &rev, 12, 0, &[pktgen::DnsRr::Ptr(&rev, &host, 300)]);
            }
            _ => self.dns_local(t, NAS, "printer.home.arpa", 28, 0, &[]),
        }
    }

    /// The Windows laptop looks for a proxy (WPAD) and Chrome checks for a
    /// hijacking resolver with three made-up names: all NXDOMAIN.
    fn odd_dns(&mut self, t: u64) {
        self.dns_local(t, WINDOWS, "wpad.home.arpa", 1, 3, &[]);
        if self.rng.chance(0.5) {
            for k in 0..3u64 {
                let len = 7 + self.rng.below(9) as usize;
                let probe: String = (0..len)
                    .map(|_| (b'a' + self.rng.below(26) as u8) as char)
                    .collect();
                self.dns_local(t + 50 * MS + k * 10 * MS, WINDOWS, &probe, 1, 3, &[]);
            }
        } else {
            // A typo in the address bar, then the right name.
            let srv = SITES + self.rng.below((SERVERS.len() - SITES) as u32) as usize;
            let name = SERVERS[srv].name;
            let mut b: Vec<u8> = name.bytes().collect();
            let i = 1 + self.rng.below((b.len() / 2).max(2) as u32 - 1) as usize;
            b.swap(i, i + 1);
            let typo = String::from_utf8(b).unwrap_or_default();
            if typo != name {
                self.dns_local(t + 80 * MS, MACBOOK, &typo, 1, 3, &[]);
            }
        }
    }

    /// DNS, TCP and a TLS 1.3 handshake with the server's name in the SNI.
    fn tls_open(&mut self, t: u64, dev: usize, srv: usize, port: u16) -> (Tcp, u64) {
        let t = self.dns(t, dev, SERVERS[srv].name, srv);
        let c = if matches!(SERVERS[srv].ip, Addr::V6(_)) {
            dev_ep6(dev)
        } else {
            dev_ep(dev)
        };
        let rtt = srv_rtt(srv) + lan_rtt(dev);
        let (mut k, mut t) = self.connect(t, c, srv_ep(srv), port, dev, rtt);
        let pq = DEVS[dev].vendor != "ESP32";
        let spec = pktgen::HelloSpec::chrome_like(SERVERS[srv].name, pq);
        let ch = pktgen::tls_record(&pktgen::client_hello_msg(&spec, &mut self.rng));
        for seg in ch.chunks(MSS) {
            self.seg(t, &mut k, true, tcpflag::ACK | tcpflag::PSH, seg);
            t += 30_000;
        }
        t += rtt;
        let mut sh = pktgen::tls_record(&pktgen::server_hello_msg(0x0304, &mut self.rng));
        sh.extend_from_slice(&[0x14, 0x03, 0x03, 0x00, 0x01, 0x01]);
        let pad = 2600 - sh.len();
        sh.extend_from_slice(&pktgen::tls_app_data(pad, &mut self.rng));
        for (i, chunk) in sh.chunks(MSS).enumerate() {
            self.seg(t + i as u64 * 100_000, &mut k, false, tcpflag::ACK, chunk);
        }
        let t = t + 300_000;
        let fin = pktgen::tls_app_data(80, &mut self.rng);
        self.seg(t, &mut k, true, tcpflag::ACK | tcpflag::PSH, &fin);
        (k, t + 100_000)
    }

    /// Encrypted request and response on an open TLS connection.
    fn tls_exchange(&mut self, t: u64, k: &mut Tcp, req: usize, resp: usize) -> u64 {
        let q = pktgen::tls_app_data(req, &mut self.rng);
        let r = pktgen::tls_app_data(resp, &mut self.rng);
        self.exchange(t, k, &q, &r)
    }

    fn quic_open(&mut self, t: u64, dev: usize, srv: usize) -> (Udp, u64) {
        let t = self.dns(t, dev, SERVERS[srv].name, srv);
        let c = if matches!(SERVERS[srv].ip, Addr::V6(_)) {
            dev_ep6(dev)
        } else {
            dev_ep(dev)
        };
        let rtt = srv_rtt(srv) + lan_rtt(dev);
        let u = Udp {
            c,
            s: srv_ep(srv),
            cp: self.port(dev),
            sp: 443,
            rtt,
        };
        let dcid: Vec<u8> = (0..8).map(|_| self.rng.below(256) as u8).collect();
        let spec = pktgen::HelloSpec::chrome_quic(SERVERS[srv].name);
        let dgrams = pktgen::quic_client_initials(quic::V1, &dcid, &spec, 2, &mut self.rng);
        for (i, dg) in dgrams.iter().enumerate() {
            self.udp(t + i as u64 * 200_000, u.c, u.s, u.cp, u.sp, dg);
        }
        let p = pktgen::quic_initial(1200, &mut self.rng);
        self.udp(t + rtt, u.s, u.c, u.sp, u.cp, &p);
        (u, t + rtt + 300_000)
    }

    /// `n` short-header packets down with an ACK every few.
    fn quic_burst(&mut self, t: u64, u: Udp, n: u32, spacing: u64) -> u64 {
        let mut t = t;
        let q = pktgen::quic_short(60, &mut self.rng);
        self.udp(t, u.c, u.s, u.cp, u.sp, &q);
        t += u.rtt;
        for i in 0..n {
            let p = pktgen::quic_short(1250, &mut self.rng);
            self.udp(t, u.s, u.c, u.sp, u.cp, &p);
            if i % 4 == 3 {
                let a = pktgen::quic_short(45, &mut self.rng);
                self.udp(t + 50_000, u.c, u.s, u.cp, u.sp, &a);
            }
            t += spacing;
        }
        t
    }

    fn arp_pair(&mut self, t: u64, asker: usize, target: usize) {
        let q = pktgen::arp_request(
            DEVS[asker].mac,
            lan_ip(DEVS[asker].last),
            lan_ip(DEVS[target].last),
        );
        self.push(t, q);
        let r = pktgen::arp_reply(
            DEVS[target].mac,
            lan_ip(DEVS[target].last),
            DEVS[asker].mac,
            lan_ip(DEVS[asker].last),
        );
        self.push(t + lan_rtt(target) / 2, r);
    }

    fn dhcp_renew(&mut self, t: u64, dev: usize) {
        let me = dev_ep(dev);
        let r = dev_ep(ROUTER);
        let ip = lan_ip(DEVS[dev].last);
        let req = pktgen::dhcp_v4(
            3,
            DEVS[dev].mac,
            Some(DEVS[dev].host),
            Some(DEVS[dev].vendor),
            [0; 4],
        );
        self.udp(t, me, r, 68, 67, &req);
        let ack = router_dhcp(5, DEVS[dev].mac, ip);
        self.udp(t + lan_rtt(dev) + 500_000, r, me, 67, 68, &ack);
    }

    fn mdns(&mut self, t: u64, dev: usize, payload: &[u8]) {
        let src = dev_ep(dev);
        let dst = Ep {
            mac: [0x01, 0x00, 0x5e, 0x00, 0x00, 0xfb],
            ip: Addr::V4([224, 0, 0, 251]),
        };
        self.udp(t, src, dst, 5353, 5353, payload);
    }

    fn announce(&mut self, t: u64, dev: usize) {
        let host = DEVS[dev].host;
        let (inst, svc): (String, &str) = match dev {
            HA => ("Home".into(), "_home-assistant._tcp.local"),
            NAS => ("nas".into(), "_smb._tcp.local"),
            PRINTER => ("HP LaserJet M234".into(), "_ipp._tcp.local"),
            CAST => ("Den TV".into(), "_googlecast._tcp.local"),
            SONOS_K => ("Kitchen".into(), "_sonos._tcp.local"),
            SONOS_L => ("Living Room".into(), "_sonos._tcp.local"),
            HUE => ("Hue Bridge".into(), "_hue._tcp.local"),
            i if ESP.contains(&i) => (host.into(), "_esphomelib._tcp.local"),
            _ => (host.into(), "_shelly._tcp.local"),
        };
        let p = pktgen::mdns_announce(&inst, svc, &format!("{host}.local"), lan_ip(DEVS[dev].last));
        self.mdns(t, dev, &p);
    }

    fn ssdp_notify(&mut self, t: u64, dev: usize) {
        let ip = lan_ip(DEVS[dev].last);
        let (nt, server, port) = match dev {
            ROUTER => (
                "urn:schemas-upnp-org:device:InternetGatewayDevice:1",
                "Linux/5.4 UPnP/1.0 home-router/2.1",
                1900,
            ),
            TV => ("roku:ecp", "Roku/12.5.0 UPnP/1.0 Roku/12.5.0", 8060),
            _ => (
                "urn:schemas-upnp-org:device:ZonePlayer:1",
                "Linux UPnP/1.0 Sonos/80.1",
                1400,
            ),
        };
        let body = format!(
            "NOTIFY * HTTP/1.1\r\nHOST: 239.255.255.250:1900\r\nCACHE-CONTROL: max-age=1800\r\n\
             LOCATION: http://{}.{}.{}.{}:{port}/description.xml\r\nNT: {nt}\r\nNTS: ssdp:alive\r\n\
             SERVER: {server}\r\nUSN: uuid:{:08x}-4d2c-11ee-be56-{:012x}::{nt}\r\n\r\n",
            ip[0],
            ip[1],
            ip[2],
            ip[3],
            hash(DEVS[dev].host),
            dev * 7919
        );
        let dst = Ep {
            mac: [0x01, 0x00, 0x5e, 0x7f, 0xff, 0xfa],
            ip: Addr::V4([239, 255, 255, 250]),
        };
        self.udp(t, dev_ep(dev), dst, 1900, 1900, body.as_bytes());
    }

    fn msearch(&mut self, t: u64, dev: usize) {
        let body = "M-SEARCH * HTTP/1.1\r\nHOST: 239.255.255.250:1900\r\nMAN: \"ssdp:discover\"\r\nMX: 1\r\nST: urn:dial-multiscreen-org:service:dial:1\r\n\r\n";
        let dst = Ep {
            mac: [0x01, 0x00, 0x5e, 0x7f, 0xff, 0xfa],
            ip: Addr::V4([239, 255, 255, 250]),
        };
        let sp = self.port(dev);
        self.udp(t, dev_ep(dev), dst, sp, 1900, body.as_bytes());
        // The phone also asks mDNS for cast targets.
        let q = pktgen::dns_query(0, "_googlecast._tcp.local", 12);
        self.mdns(t + 3 * MS, dev, &q);
    }

    fn shelly_poll(&mut self, t: u64, i: usize) {
        let rtt = lan_rtt(i);
        let (mut k, t) = self.connect(t, dev_ep(HA), dev_ep(i), 80, HA, rtt);
        let req = format!(
            "GET /rpc/Shelly.GetStatus HTTP/1.1\r\nHost: 192.168.1.{}\r\nUser-Agent: HomeAssistant/2026.11\r\nAccept: application/json\r\n\r\n",
            DEVS[i].last
        );
        let w = 8 + (hash(DEVS[i].host) % 90);
        let json = format!(
            "{{\"id\":1,\"src\":\"{}\",\"result\":{{\"switch:0\":{{\"id\":0,\"output\":{},\"apower\":{}.{},\"voltage\":120.{},\"current\":0.{:03},\"aenergy\":{{\"total\":{}.{}}},\"temperature\":{{\"tC\":41.{},\"tF\":106.{}}}}},\"sys\":{{\"uptime\":{},\"ram_free\":{}}},\"wifi\":{{\"sta_ip\":\"192.168.1.{}\",\"status\":\"got ip\",\"rssi\":-{}}}}}}}",
            DEVS[i].host,
            w > 20,
            w,
            t / S % 10,
            t / (3 * S) % 10,
            w * 8,
            1000 + w * 31,
            t / (7 * S) % 10,
            t / (5 * S) % 10,
            t / (11 * S) % 10,
            86_400 + t / S,
            150_000 + w * 113,
            DEVS[i].last,
            48 + w % 20
        );
        let resp = format!(
            "HTTP/1.1 200 OK\r\nServer: ShellyHTTP/1.0.0\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{json}",
            json.len()
        );
        let end = self.exchange(t, &mut k, req.as_bytes(), resp.as_bytes());
        self.close(end + 200_000, &mut k);
    }

    fn mqtt_publish(&mut self, t: u64, i: usize) {
        let k = match self.mqtt[i] {
            Some(k) => k,
            None => {
                let rtt = lan_rtt(i);
                let (mut k, t2) = self.connect(t, dev_ep(i), dev_ep(HA), 1883, i, rtt);
                let mut con = vec![0x10];
                let id = DEVS[i].host.as_bytes();
                let body_len = 10 + 2 + id.len();
                con.push(body_len as u8);
                con.extend_from_slice(&[0, 4, b'M', b'Q', b'T', b'T', 4, 2, 0, 60]);
                con.extend_from_slice(&(id.len() as u16).to_be_bytes());
                con.extend_from_slice(id);
                let end = self.exchange(t2, &mut k, &con, &[0x20, 2, 0, 0]);
                self.mqtt[i] = Some(k);
                let _ = end;
                return;
            }
        };
        let mut k = k;
        let w = 8 + (hash(DEVS[i].host) % 90);
        let topic = format!("{}/status/switch:0", DEVS[i].host);
        let payload = format!(
            "{{\"id\":0,\"source\":\"timer\",\"output\":{},\"apower\":{}.{},\"voltage\":120.{},\"aenergy\":{{\"total\":{}.{}}}}}",
            w > 20,
            w,
            t / S % 10,
            t / (3 * S) % 10,
            1000 + w * 31,
            t / (7 * S) % 10
        );
        let mut m = vec![0x30];
        let rl = 2 + topic.len() + payload.len();
        if rl < 128 {
            m.push(rl as u8);
        } else {
            m.push((rl % 128) as u8 | 0x80);
            m.push((rl / 128) as u8);
        }
        m.extend_from_slice(&(topic.len() as u16).to_be_bytes());
        m.extend_from_slice(topic.as_bytes());
        m.extend_from_slice(payload.as_bytes());
        self.seg(t, &mut k, true, tcpflag::ACK | tcpflag::PSH, &m);
        self.seg(t + k.rtt, &mut k, false, tcpflag::ACK, b"");
        self.mqtt[i] = Some(k);
    }

    fn coiot(&mut self, t: u64, i: usize) {
        let w = 8 + (hash(DEVS[i].host) % 90);
        let mut p = vec![0x50, 0x02, (t / S) as u8, ((t / S) >> 8) as u8];
        p.extend_from_slice(&[0xb3, b'c', b'i', b't', 0x01, b's', 0xff]);
        p.extend_from_slice(
            format!(
                "{{\"G\":[[0,9103,0],[0,1101,1],[0,4101,{w}.{}]]}}",
                t / S % 10
            )
            .as_bytes(),
        );
        let dst = Ep {
            mac: [0x01, 0x00, 0x5e, 0x00, 0x01, 0xbb],
            ip: Addr::V4([224, 0, 1, 187]),
        };
        self.udp(t, dev_ep(i), dst, 5683, 5683, &p);
    }

    fn esp_adv(&mut self, t: u64, i: usize) {
        let k = match self.esp_api[i] {
            Some(k) => k,
            None => {
                let rtt = lan_rtt(i);
                let (mut k, t2) = self.connect(t, dev_ep(HA), dev_ep(i), 6053, HA, rtt);
                // Hello and the device info (plaintext API framing).
                let mut hello = vec![0x00, 0x16, 0x01, 0x0a, 0x14];
                hello.extend_from_slice(b"Home Assistant 2026.11");
                let mut info = vec![0x00, 0x30, 0x0a, 0x0a, 0x12];
                info.extend_from_slice(DEVS[i].host.as_bytes());
                info.extend_from_slice(b" ESPHome 2026.11.0 bluetooth_proxy");
                self.exchange(t2, &mut k, &hello, &info);
                self.esp_api[i] = Some(k);
                return;
            }
        };
        let mut k = k;
        // BluetoothLERawAdvertisementsResponse with one or two thermometers.
        let n = 1 + self.rng.below(2) as usize;
        let mut m = vec![0x00, 0x00, 0x5d];
        for s in 0..n {
            let id = (i as u8) << 4 | s as u8;
            m.extend_from_slice(&[0x0a, 0x1c, 0x08]);
            m.extend_from_slice(&[0xa4, 0xc1, 0x38, 0x5e, id, 0x2f]);
            m.extend_from_slice(&[0x10, 0xb6, 0x01, 0x22, 0x10]);
            // pvvx/ATC service data: temperature, humidity, battery.
            let temp = 2050 + (hash(DEVS[i].host) % 300) as u16 + ((t / (40 * S)) % 7) as u16;
            m.extend_from_slice(&[0x1a, 0x18]);
            m.extend_from_slice(&temp.to_le_bytes());
            m.extend_from_slice(&[0x12, 0x13, 0x0b, 0x5a, 0x00, 0x00]);
        }
        m[1] = (m.len() - 3) as u8;
        self.seg(t, &mut k, false, tcpflag::ACK | tcpflag::PSH, &m);
        self.seg(t + k.rtt / 2, &mut k, true, tcpflag::ACK, b"");
        self.esp_api[i] = Some(k);
    }

    fn browse(&mut self, t: u64) {
        let mut who: Vec<usize> = BROWSERS.to_vec();
        if self.guest.is_some() && t >= self.guest_from {
            who.push(usize::MAX);
        }
        let dev = *self.rng.pick(&who);
        let n_sites = SERVERS.len() - SITES;
        let srv = SITES + self.rng.below(n_sites as u32) as usize;
        if dev == usize::MAX {
            self.guest_browse(t, srv);
            return;
        }
        // Phones and the iPad prefer QUIC, the laptops mix.
        let quic = match dev {
            IPHONE | PIXEL | IPAD => self.rng.chance(0.6),
            _ => self.rng.chance(0.35),
        };
        let resources = 4 + self.rng.below(16);
        if quic {
            let (u, t) = self.quic_open(t, dev, srv);
            let n = resources * 8;
            self.quic_burst(t, u, n, 90_000);
        } else {
            let (mut k, mut t) = self.tls_open(t, dev, srv, 443);
            for _ in 0..resources {
                let resp = 2_000 + self.rng.below(30_000) as usize;
                let req = 300 + self.rng.below(400) as usize;
                t = self.tls_exchange(t, &mut k, req, resp);
                t += 20 * MS + self.rng.below(200) as u64 * MS;
            }
            self.close(t + 2 * S, &mut k);
        }
    }

    /// A phone's feed: a few images or short clips.
    fn feed(&mut self, t: u64, dev: usize) {
        let srv = SRV_PHOTOS;
        let (u, t) = self.quic_open(t, dev, srv);
        let n = 30 + self.rng.below(120);
        self.quic_burst(t, u, n, 110_000);
    }

    fn keepalive(&mut self, t: u64, dev: usize) {
        let (srv, port) = match dev {
            DOORBELL => (SRV_DOORCAM, 443),
            VACUUM => (SRV_VACUUM, 8883),
            HUE => (SRV_HUE, 443),
            THERMOSTAT => (SRV_THERMO, 443),
            _ => (SRV_GAME, 443),
        };
        let mut k = match self.cloud[dev] {
            Some(k) => k,
            None => {
                let (k, _) = self.tls_open(t, dev, srv, port);
                self.cloud[dev] = Some(k);
                return;
            }
        };
        let t = self.tls_exchange(t, &mut k, 60, 60);
        let _ = t;
        self.cloud[dev] = Some(k);
    }

    fn push_keepalive(&mut self, t: u64, dev: usize) {
        let srv = if dev == PIXEL {
            SRV_PUSH_AND
        } else {
            SRV_PUSH_IOS
        };
        let (mut k, t) = self.tls_open(t, dev, srv, 5223);
        let t = self.tls_exchange(t, &mut k, 90, 120);
        self.close(t + 3 * S, &mut k);
    }

    fn ntp(&mut self, t: u64, dev: usize) {
        let t = self.dns(t, dev, SERVERS[SRV_NTP].name, SRV_NTP);
        let mut q = vec![0u8; 48];
        q[0] = 0x23;
        let mut r = vec![0u8; 48];
        r[0] = 0x24;
        r[1] = 2;
        let sp = self.port(dev);
        let rtt = srv_rtt(SRV_NTP) + lan_rtt(dev);
        self.udp(t, dev_ep(dev), srv_ep(SRV_NTP), sp, 123, &q);
        self.udp(t + rtt, srv_ep(SRV_NTP), dev_ep(dev), 123, sp, &r);
    }

    fn cloud_sync(&mut self, t: u64, dev: usize) {
        let (mut k, t) = self.tls_open(t, dev, SRV_SYNC, 443);
        let up = self.rng.chance(0.3);
        let (q, r) = if up {
            (20_000 + self.rng.below(60_000) as usize, 400)
        } else {
            (500, 3_000 + self.rng.below(20_000) as usize)
        };
        // An upload is many client segments: send it as a request body.
        let body = pktgen::tls_app_data(q, &mut self.rng);
        let mut tt = t;
        for chunk in body.chunks(MSS) {
            self.seg(tt, &mut k, true, tcpflag::ACK, chunk);
            tt += 90_000;
        }
        let resp = pktgen::tls_app_data(r, &mut self.rng);
        tt += k.rtt;
        for chunk in resp.chunks(MSS) {
            self.seg(tt, &mut k, false, tcpflag::ACK | tcpflag::PSH, chunk);
            tt += 110_000;
        }
        self.close(tt + S, &mut k);
    }

    fn weather(&mut self, t: u64) {
        let (mut k, t) = self.tls_open(t, HA, SRV_WEATHER, 443);
        let t = self.tls_exchange(t, &mut k, 350, 6_500);
        self.close(t + 500 * MS, &mut k);
    }

    fn backdrop(&mut self, t: u64) {
        let (mut k, t) = self.tls_open(t, CAST, SRV_BACKDROP, 443);
        let size = 120_000 + self.rng.below(200_000) as usize;
        let t = self.tls_exchange(t, &mut k, 400, size);
        self.close(t + S, &mut k);
    }

    fn tv_telemetry(&mut self, t: u64) {
        let (mut k, t) = self.tls_open(t, TV, SRV_TELEMETRY, 443);
        let req = 900 + self.rng.below(1500) as usize;
        let t = self.tls_exchange(t, &mut k, req, 200);
        self.close(t + 300 * MS, &mut k);
    }

    fn cam_relay(&mut self, t: u64) {
        let rtt = srv_rtt(SRV_CAMRELAY) + lan_rtt(CAMERA);
        let mut p = vec![0xf1, 0x00, 0x00, 0x14];
        p.extend_from_slice(b"KEEPALIVE ipcam-garage");
        self.udp(t, dev_ep(CAMERA), srv_ep(SRV_CAMRELAY), 32_100, 32_100, &p);
        let r = vec![0xf1, 0x01, 0x00, 0x00];
        self.udp(
            t + rtt,
            srv_ep(SRV_CAMRELAY),
            dev_ep(CAMERA),
            32_100,
            32_100,
            &r,
        );
    }

    fn hue_events(&mut self, t: u64) {
        let mut k = match self.hue_events {
            Some(k) => k,
            None => {
                let rtt = lan_rtt(HUE);
                let (mut k, t2) = self.connect(t, dev_ep(HA), dev_ep(HUE), 443, HA, rtt);
                let spec = pktgen::HelloSpec::chrome_like("hue-bridge.local", false);
                let ch = pktgen::tls_record(&pktgen::client_hello_msg(&spec, &mut self.rng));
                let sh = pktgen::tls_record(&pktgen::server_hello_msg(0x0303, &mut self.rng));
                self.exchange(t2, &mut k, &ch, &sh);
                self.hue_events = Some(k);
                return;
            }
        };
        // Server-sent events: a light or a motion sensor changed.
        let ev = pktgen::tls_app_data(180 + self.rng.below(300) as usize, &mut self.rng);
        self.seg(t, &mut k, false, tcpflag::ACK | tcpflag::PSH, &ev);
        self.seg(t + 2 * MS, &mut k, true, tcpflag::ACK, b"");
        self.hue_events = Some(k);
    }

    fn doorbell_clip(&mut self, t: u64) {
        let (k, t) = self.tls_open(t, DOORBELL, SRV_DOORCAM, 443);
        let bytes = (900_000.0 * self.load.max(0.2)) as u64;
        self.transfers.push(Transfer {
            wire: Wire::Tcp(k),
            up: true,
            burst: bytes,
            period: 60 * S,
            rate: 450_000.0,
            next_burst: t,
            left: 0,
            next_pkt: t,
            until: t + 4 * S,
            sent: 0,
            ask: "",
        });
    }

    fn vacuum_map(&mut self, t: u64) {
        if let Some(mut k) = self.cloud[VACUUM] {
            let size = 4_000 + self.rng.below(9_000) as usize;
            let body = pktgen::tls_app_data(size, &mut self.rng);
            let mut tt = t;
            for chunk in body.chunks(MSS) {
                self.seg(tt, &mut k, true, tcpflag::ACK | tcpflag::PSH, chunk);
                tt += 2 * MS;
            }
            self.seg(tt + k.rtt, &mut k, false, tcpflag::ACK, b"");
            self.cloud[VACUUM] = Some(k);
        }
    }

    fn run(&mut self, t: u64, task: Task) {
        match task {
            Task::ShellyPoll(i) => self.shelly_poll(t, i),
            Task::ShellyMqtt(i) => self.mqtt_publish(t, i),
            Task::Coiot(i) => self.coiot(t, i),
            Task::EspAdv(i) => self.esp_adv(t, i),
            Task::Announce(i) => self.announce(t, i),
            Task::HaBrowse => {
                let q = pktgen::dns_query(0, "_shelly._tcp.local", 12);
                self.mdns(t, HA, &q);
                let q = pktgen::dns_query(0, "_esphomelib._tcp.local", 12);
                self.mdns(t + 20 * MS, HA, &q);
            }
            Task::Ssdp(i) => self.ssdp_notify(t, i),
            Task::MSearch(i) => self.msearch(t, i),
            Task::Browse => {
                let (ph, _) = self.timeline.at(t);
                // Thinning by phase keeps the same rhythm, just sparser.
                if self.rng.f64() < ph.browsing() {
                    self.browse(t);
                }
            }
            Task::Feed(i) => {
                let (ph, _) = self.timeline.at(t);
                if self.rng.f64() < ph.browsing() {
                    self.feed(t, i);
                }
            }
            Task::Push(i) => self.push_keepalive(t, i),
            Task::Keepalive(i) => self.keepalive(t, i),
            Task::Ntp(i) => self.ntp(t, i),
            Task::CloudSync(i) => {
                let (ph, _) = self.timeline.at(t);
                if self.rng.f64() < ph.browsing() {
                    self.cloud_sync(t, i);
                }
            }
            Task::Weather => self.weather(t),
            Task::Backdrop => self.backdrop(t),
            Task::TvTelemetry => self.tv_telemetry(t),
            Task::ArpRefresh => {
                let n = DEVS.len() as u32 - 1;
                let target = 1 + self.rng.below(n) as usize;
                self.arp_pair(t, ROUTER, target);
            }
            Task::CamRelay => self.cam_relay(t),
            Task::HueEvents => self.hue_events(t),
            Task::DoorbellClip => self.doorbell_clip(t),
            Task::VacuumMap => {
                if self.timeline.at(t).0 == Phase::Night {
                    self.vacuum_map(t);
                }
            }
            Task::LanDns => self.lan_dns(t),
            Task::OddDns => self.odd_dns(t),
        }
    }

    /// Long transfer starting at `t` (DNS, handshake, then bursts).
    #[allow(clippy::too_many_arguments)]
    fn transfer_tls(
        &mut self,
        t: u64,
        dev: usize,
        srv: usize,
        up: bool,
        burst: u64,
        period: u64,
        rate: f64,
        dur: u64,
    ) {
        let (k, t2) = self.tls_open(t, dev, srv, 443);
        self.transfers.push(Transfer {
            wire: Wire::Tcp(k),
            up,
            burst: (burst as f64 * self.load).max(MSS as f64) as u64,
            period,
            rate: rate * self.load.max(0.1),
            next_burst: t2,
            left: 0,
            next_pkt: t2,
            until: t + dur,
            sent: 0,
            ask: "",
        });
    }

    #[allow(clippy::too_many_arguments)]
    fn transfer_quic(
        &mut self,
        t: u64,
        dev: usize,
        srv: usize,
        burst: u64,
        period: u64,
        rate: f64,
        dur: u64,
    ) {
        let (u, t2) = self.quic_open(t, dev, srv);
        self.transfers.push(Transfer {
            wire: Wire::Quic(u),
            up: false,
            burst: (burst as f64 * self.load).max(MSS as f64) as u64,
            period,
            rate: rate * self.load.max(0.1),
            next_burst: t2,
            left: 0,
            next_pkt: t2,
            until: t + dur,
            sent: 0,
            ask: "",
        });
    }

    /// Plain HTTP download (firmware): a readable request, binary data.
    fn http_download(
        &mut self,
        t: u64,
        dev: usize,
        srv: usize,
        path: &'static str,
        bytes: u64,
        rate: f64,
    ) {
        let t = self.dns(t, dev, SERVERS[srv].name, srv);
        let rtt = srv_rtt(srv) + lan_rtt(dev);
        let (mut k, t) = self.connect(t, dev_ep(dev), srv_ep(srv), 80, dev, rtt);
        let req = format!(
            "GET {path} HTTP/1.1\r\nHost: {}\r\nUser-Agent: ESP32-http-Update\r\n\r\n",
            SERVERS[srv].name
        );
        self.seg(t, &mut k, true, tcpflag::ACK | tcpflag::PSH, req.as_bytes());
        let hdr = format!(
            "HTTP/1.1 200 OK\r\nContent-Type: application/octet-stream\r\nContent-Length: {bytes}\r\n\r\n"
        );
        self.seg(t + rtt, &mut k, false, tcpflag::ACK, hdr.as_bytes());
        let b = (bytes as f64 * self.load.clamp(0.3, 1.5)) as u64;
        let start = t + rtt + 200_000;
        self.transfers.push(Transfer {
            wire: Wire::Tcp(k),
            up: false,
            burst: b,
            period: 3600 * S,
            rate,
            next_burst: start,
            left: 0,
            next_pkt: start,
            // One burst, then the connection closes.
            until: start + 1,
            sent: 0,
            ask: "",
        });
    }

    /// Phase entry: the swells and the staged attacks.
    fn enter(&mut self, phase: Phase, t: u64) {
        match phase {
            Phase::Evening => {
                self.loop_index = t / self.timeline.len_ns();
                self.guest = None;
                // Check-in: the router refreshes its ARP table, every device
                // renews its lease (with its host name).
                for dev in 1..DEVS.len() {
                    let at = t + 500 * MS + dev as u64 * 900 * MS;
                    self.arp_pair(at, ROUTER, dev);
                    self.dhcp_renew(at + 300 * MS, dev);
                }
                // A print job a little later.
                self.print_job(t + 52 * S);
                // A household phone checks in, then leaves the house
                // (seen while the Watcher learns; back at night).
                self.phone_join(t + 12 * S);
            }
            Phase::Stream => {
                // The TV streams a show; the Chromecast joins later.
                self.transfer_tls(
                    t + 2 * S,
                    TV,
                    SRV_VIDEO,
                    false,
                    2_400_000,
                    4 * S,
                    3_000_000.0,
                    88 * S,
                );
                self.transfer_quic(
                    t + 45 * S,
                    CAST,
                    SRV_TUBE,
                    1_500_000,
                    5 * S,
                    2_500_000.0,
                    44 * S,
                );
            }
            Phase::PortScan => {
                // The compromised garage camera probes the NAS, then the router.
                let mut nas_ports: Vec<u16> = vec![
                    21, 22, 23, 25, 53, 80, 110, 111, 135, 139, 143, 443, 445, 548, 873, 993, 995,
                    1433, 1883, 2049, 3306, 3389, 5000, 5001, 5432, 5900, 6379, 8080, 8443, 9000,
                ];
                // Then the low range, each port once.
                for p in 1..=90u16 {
                    if !nas_ports.contains(&p) {
                        nas_ports.push(p);
                    }
                }
                self.scans.push(Scan {
                    src: CAMERA,
                    dst: NAS,
                    ports: nas_ports,
                    open: &[22, 80, 139, 443, 445, 548, 873, 5000, 5001],
                    i: 0,
                    next: t + 4 * S,
                    gap: 45 * MS,
                });
                let router_ports: Vec<u16> = vec![
                    22, 23, 53, 80, 443, 1900, 5000, 7547, 8080, 8443, 49152, 20005, 8888, 9999,
                    81, 8000, 8081, 8181, 10000, 32764,
                ];
                self.scans.push(Scan {
                    src: CAMERA,
                    dst: ROUTER,
                    ports: router_ports,
                    open: &[53, 80, 443, 1900],
                    i: 0,
                    next: t + 18 * S,
                    gap: 60 * MS,
                });
            }
            Phase::Music => {
                self.transfer_tls(
                    t + 3 * S,
                    SONOS_K,
                    SRV_MUSIC,
                    false,
                    160_000,
                    4 * S,
                    400_000.0,
                    66 * S,
                );
                // The kitchen player feeds the living-room player (group).
                let rtt = lan_rtt(SONOS_L);
                let (k, t2) = self.connect(
                    t + 5 * S,
                    dev_ep(SONOS_L),
                    dev_ep(SONOS_K),
                    4444,
                    SONOS_L,
                    rtt,
                );
                self.transfers.push(Transfer {
                    wire: Wire::Tcp(k),
                    up: false,
                    burst: (160_000.0 * self.load) as u64,
                    period: 4 * S,
                    rate: 600_000.0,
                    next_burst: t2,
                    left: 0,
                    next_pkt: t2,
                    until: t + 66 * S,
                    sent: 0,
                    ask: "",
                });
            }
            Phase::Update => {
                for (k, i) in SHELLY.enumerate() {
                    let path = if DEVS[i].vendor == "ESP8266" {
                        "/firmware/shellyplug-us/v1.14.1.zip"
                    } else {
                        "/firmware/shelly-plus/1.4.4-g6d2a586.bin"
                    };
                    self.http_download(
                        t + 2 * S + k as u64 * 5 * S,
                        i,
                        SRV_FW,
                        path,
                        1_600_000,
                        120_000.0,
                    );
                }
                self.transfer_tls(
                    t + 8 * S,
                    TV,
                    SRV_TVOS,
                    false,
                    18_000_000,
                    3600 * S,
                    1_000_000.0,
                    50 * S,
                );
                self.transfer_tls(
                    t + 25 * S,
                    CONSOLE,
                    SRV_GAME,
                    false,
                    30_000_000,
                    3600 * S,
                    1_400_000.0,
                    34 * S,
                );
            }
            Phase::NewDevice => self.guest_join(t + 3 * S),
            Phase::ArpSpoof => self.arp_spoof(t),
            Phase::RogueDhcp => self.rogue_dhcp(t),
            Phase::DnsTunnel => self.dns_tunnel(t),
            Phase::LlmnrPoison => self.llmnr_poison(t),
            Phase::Backup => {
                self.smb_backup(t + 2 * S);
                self.transfer_tls(
                    t + 30 * S,
                    NAS,
                    SRV_BACKUP,
                    true,
                    1_000_000,
                    2 * S,
                    600_000.0,
                    58 * S,
                );
            }
            Phase::Night => {
                // The household phone comes home: a notice (the demo's
                // [watch.return] waits 5 minutes, not 2 hours).
                self.phone_join(t + 8 * S);
                // The vacuum cleans and uploads its map now and then.
                let first = self.timers.iter().any(|x| x.task == Task::VacuumMap);
                if !first {
                    self.timer((t + 10 * S) as f64 / 1e9, 9.0, 0.3, false, Task::VacuumMap);
                }
            }
            Phase::Calm => {}
        }
    }

    fn print_job(&mut self, t: u64) {
        let rtt = lan_rtt(PRINTER);
        let (mut k, t) = self.connect(t, dev_ep(MACBOOK), dev_ep(PRINTER), 631, MACBOOK, rtt);
        let mut job = b"POST /ipp/print HTTP/1.1\r\nHost: hp-laserjet.local:631\r\nContent-Type: application/ipp\r\nTransfer-Encoding: chunked\r\n\r\n".to_vec();
        job.extend_from_slice(b"\x02\x00\x00\x02\x00\x00\x00\x01\x01G\x00\x12attributes-charset\x00\x05utf-8H\x00\x1battributes-natural-language\x00\x05en-usB\x00\x08job-name\x00\x11grocery-list.pdf");
        let mut data = job;
        let mut r = Rng::new(7);
        data.extend_from_slice(&pktgen::random(60_000, &mut r));
        let mut tt = t;
        for chunk in data.chunks(MSS) {
            self.seg(tt, &mut k, true, tcpflag::ACK, chunk);
            tt += 400_000;
        }
        let resp = b"HTTP/1.1 200 OK\r\nContent-Type: application/ipp\r\n\r\n\x02\x00\x00\x00\x00\x00\x00\x01";
        self.seg(tt + rtt, &mut k, false, tcpflag::ACK | tcpflag::PSH, resp);
        self.close(tt + 2 * S, &mut k);
    }

    fn smb_backup(&mut self, t: u64) {
        use pktgen::smb;
        let rtt = lan_rtt(MACBOOK);
        let (mut k, t) = self.connect(t, dev_ep(MACBOOK), dev_ep(NAS), 445, MACBOOK, rtt);
        let t = self.exchange(
            t,
            &mut k,
            &smb::tree_connect_req(4, "\\\\nas\\TimeMachine"),
            &smb::tree_connect_resp(4, 7),
        );
        let name = "alex-macbook.sparsebundle\\bands\\1f3a";
        let t = self.exchange(
            t,
            &mut k,
            &smb::create_req(5, 7, name),
            &smb::create_resp(5, 7, 0x77),
        );
        self.transfers.push(Transfer {
            wire: Wire::Tcp(k),
            up: true,
            burst: (6_400_000.0 * self.load) as u64,
            period: 4 * S,
            rate: 2_400_000.0,
            next_burst: t,
            left: 0,
            next_pkt: t,
            until: t + 80 * S,
            sent: 0,
            ask: "",
        });
    }

    /// The household phone joins the Wi-Fi: DHCP with its host name, then
    /// an ARP announcement. Silent otherwise.
    fn phone_join(&mut self, t: u64) {
        let (mac, ip) = (PHONE_MAC, lan_ip(PHONE_LAST));
        let me = Ep {
            mac,
            ip: Addr::V4(ip),
        };
        let r = dev_ep(ROUTER);
        // It still holds its lease: a renewal from its address.
        let req = pktgen::dhcp_v4(3, mac, Some(PHONE_HOST), Some("iOS"), [0; 4]);
        self.udp(t, me, r, 68, 67, &req);
        let ack = router_dhcp(5, mac, ip);
        self.udp(t + 3 * MS, r, me, 67, 68, &ack);
        self.push(t + 40 * MS, pktgen::arp_request(mac, ip, ip));
    }

    fn guest_join(&mut self, t: u64) {
        // A different private address every loop: it is new every time.
        let lp = self.loop_index;
        let mac = [0xa6, 0x4c, 0x1e, 0x70, (lp >> 8) as u8, lp as u8 ^ 0x5d];
        let ip = [192, 168, 1, 120 + (lp % 60) as u8];
        let me = Ep {
            mac,
            ip: Addr::V4([0, 0, 0, 0]),
        };
        let bcast = Ep {
            mac: [0xff; 6],
            ip: Addr::V4([255, 255, 255, 255]),
        };
        let r = dev_ep(ROUTER);
        let disc = pktgen::dhcp_v4(1, mac, Some("Galaxy-A54"), Some("android-dhcp-14"), [0; 4]);
        self.udp(t, me, bcast, 68, 67, &disc);
        let offer = router_dhcp(2, mac, ip);
        self.udp(
            t + 2 * MS,
            r,
            Ep {
                mac,
                ip: Addr::V4(ip),
            },
            67,
            68,
            &offer,
        );
        let req = pktgen::dhcp_v4(3, mac, Some("Galaxy-A54"), Some("android-dhcp-14"), [0; 4]);
        self.udp(t + 6 * MS, me, bcast, 68, 67, &req);
        let ack = router_dhcp(5, mac, ip);
        self.udp(
            t + 8 * MS,
            r,
            Ep {
                mac,
                ip: Addr::V4(ip),
            },
            67,
            68,
            &ack,
        );
        let g = pktgen::arp_request(mac, ip, ip);
        self.push(t + 30 * MS, g);
        self.guest = Some((mac, ip));
        self.guest_from = t + 30 * MS;
        // The guest looks around and browses a bit.
        let q = pktgen::dns_query(0, "_googlecast._tcp.local", 12);
        let me2 = Ep {
            mac,
            ip: Addr::V4(ip),
        };
        let mc = Ep {
            mac: [0x01, 0x00, 0x5e, 0x00, 0x00, 0xfb],
            ip: Addr::V4([224, 0, 0, 251]),
        };
        self.udp(t + 2 * S, me2, mc, 5353, 5353, &q);
        for k in 0..4u64 {
            self.guest_browse(
                t + 4 * S + k * 7 * S,
                SITES + (k as usize * 3) % (SERVERS.len() - SITES),
            );
        }
    }

    fn guest_browse(&mut self, t: u64, srv: usize) {
        let Some((mac, ip)) = self.guest else { return };
        let me = Ep {
            mac,
            ip: Addr::V4(ip),
        };
        let r = dev_ep(ROUTER);
        let id = self.rng.next_u32() as u16;
        let name = SERVERS[srv].name;
        self.udp(
            t,
            me,
            r,
            41_000 + (t / S % 1000) as u16,
            53,
            &pktgen::dns_query(id, name, 1),
        );
        let a = match SERVERS[srv].ip {
            Addr::V4(a) => a,
            Addr::V6(_) => [203, 0, 113, 99],
        };
        self.udp(
            t + 3 * MS,
            r,
            me,
            53,
            41_000 + (t / S % 1000) as u16,
            &pktgen::dns_response(id, name, a),
        );
        let s = Ep {
            mac: DEVS[ROUTER].mac,
            ip: Addr::V4(a),
        };
        let rtt = srv_rtt(srv) + 4 * MS;
        let cp = 40_000 + (t / MS % 20_000) as u16;
        let mut k = Tcp {
            c: me,
            s,
            cp,
            sp: 443,
            cseq: self.rng.next_u32(),
            sseq: self.rng.next_u32(),
            rtt,
        };
        let t0 = t + 5 * MS;
        self.seg(t0, &mut k, true, tcpflag::SYN, b"");
        self.seg(t0 + rtt, &mut k, false, tcpflag::SYN | tcpflag::ACK, b"");
        self.seg(t0 + rtt + 40_000, &mut k, true, tcpflag::ACK, b"");
        let spec = pktgen::HelloSpec::chrome_like(name, true);
        let ch = pktgen::tls_record(&pktgen::client_hello_msg(&spec, &mut self.rng));
        let mut tt = t0 + rtt + 100_000;
        for seg in ch.chunks(MSS) {
            self.seg(tt, &mut k, true, tcpflag::ACK | tcpflag::PSH, seg);
            tt += 30_000;
        }
        let resp = pktgen::tls_app_data(30_000, &mut self.rng);
        let q = pktgen::tls_app_data(400, &mut self.rng);
        let end = self.exchange(tt + rtt, &mut k, &q, &resp);
        self.close(end + S, &mut k);
    }

    // Staged attacks for the Watcher: packets only, the detectors decide.

    /// The compromised Windows laptop claims the router's address towards
    /// the NAS and Home Assistant (unsolicited ARP replies every 2 s).
    fn arp_spoof(&mut self, t: u64) {
        let gw = lan_ip(DEVS[ROUTER].last);
        for k in 0..12u64 {
            let victim = if k % 2 == 0 { NAS } else { HA };
            let f = pktgen::arp_reply(
                DEVS[WINDOWS].mac,
                gw,
                DEVS[victim].mac,
                lan_ip(DEVS[victim].last),
            );
            self.push(t + 3 * S + k * 2 * S, f);
        }
    }

    /// A guest plugs a travel router into the LAN: it announces itself and
    /// answers the iPad's and later the phone's DHCP DISCOVER with its own
    /// network (itself as gateway and DNS), next to the real router.
    fn rogue_dhcp(&mut self, t: u64) {
        let lp = self.loop_index;
        // A different travel router every loop: new every time.
        let mac = [0x94, 0x83, 0xc4, 0x3e, (lp >> 8) as u8, lp as u8 ^ 0x21];
        let tr = [192, 168, 8, 1];
        let me = Ep {
            mac,
            ip: Addr::V4(tr),
        };
        let bcast = Ep {
            mac: [0xff; 6],
            ip: Addr::V4([255, 255, 255, 255]),
        };
        for k in 0..2u64 {
            self.push(t + 2 * S + k * S, pktgen::arp_request(mac, tr, tr));
        }
        for (i, (dev, os)) in [(IPAD, "iPadOS"), (PIXEL, "android-dhcp-14")]
            .into_iter()
            .enumerate()
        {
            let at = t + 5 * S + i as u64 * 9 * S;
            let c = DEVS[dev].mac;
            let client = Ep {
                mac: c,
                ip: Addr::V4([0; 4]),
            };
            let disc = pktgen::dhcp_v4(1, c, Some(DEVS[dev].host), Some(os), [0; 4]);
            self.udp(at, client, bcast, 68, 67, &disc);
            // The travel router is quicker than the real one.
            let offer = pktgen::dhcp_v4_server(2, c, [192, 168, 8, 100 + i as u8], tr, tr, tr);
            self.udp(at + MS, me, bcast, 67, 68, &offer);
            let real = router_dhcp(2, c, lan_ip(DEVS[dev].last));
            self.udp(at + 2 * MS, dev_ep(ROUTER), bcast, 67, 68, &real);
        }
    }

    fn dns_tunnel(&mut self, t: u64) {
        // Long random labels to one domain, several a second.
        for k in 0..100u64 {
            let label: String = (0..48)
                .map(|_| b"abcdefghijklmnopqrstuvwxyz234567"[self.rng.below(32) as usize] as char)
                .collect();
            let name = format!("{label}.t.sync-cdn.example");
            let id = self.rng.next_u32() as u16;
            let q = pktgen::dns_query(id, &name, 16);
            self.udp(
                t + 3 * S + k * 200 * MS,
                dev_ep(WINDOWS),
                dev_ep(ROUTER),
                53_000,
                53,
                &q,
            );
        }
    }

    /// The Windows laptop asks for a mistyped share and for a proxy (WPAD)
    /// over LLMNR; the compromised camera answers both with itself.
    fn llmnr_poison(&mut self, t: u64) {
        let dst = Ep {
            mac: [0x01, 0x00, 0x5e, 0x00, 0x00, 0xfc],
            ip: Addr::V4([224, 0, 0, 252]),
        };
        for (k, name) in ["nass", "wpad"].iter().enumerate() {
            let at = t + 3 * S + k as u64 * 6 * S;
            let id = 0x4242 + k as u16;
            let sp = 54_000 + k as u16;
            let q = pktgen::llmnr_query(id, name);
            self.udp(at, dev_ep(WINDOWS), dst, sp, 5355, &q);
            let a = pktgen::llmnr_response(id, name, lan_ip(DEVS[CAMERA].last));
            self.udp(at + MS, dev_ep(CAMERA), dev_ep(WINDOWS), 5355, sp, &a);
        }
    }

    /// Run the long transfers and scans over `[t0, t1)`.
    fn run_flows(&mut self, t0: u64, t1: u64) {
        let mut transfers = std::mem::take(&mut self.transfers);
        for x in transfers.iter_mut() {
            self.transfer_step(x, t0, t1);
        }
        // Finished transfers have closed their connection.
        transfers.retain(|x| x.next_pkt != u64::MAX);
        self.transfers.append(&mut transfers);
        let mut scans = std::mem::take(&mut self.scans);
        for sc in scans.iter_mut() {
            self.scan_step(sc, t1);
        }
        scans.retain(|s| s.i < s.ports.len());
        self.scans.append(&mut scans);
    }

    fn transfer_step(&mut self, x: &mut Transfer, t0: u64, t1: u64) {
        let _ = t0;
        let gap = (MSS as f64 / x.rate.max(1.0) * 1e9) as u64;
        while x.next_pkt < t1 {
            if x.left == 0 {
                if x.next_burst >= x.until {
                    x.next_pkt = u64::MAX;
                    if let Wire::Tcp(mut k) = x.wire {
                        let at = x.next_burst.min(x.until).max(t0);
                        self.close(at, &mut k);
                        x.wire = Wire::Tcp(k);
                    }
                    return;
                }
                if x.next_burst >= t1 {
                    x.next_pkt = x.next_burst;
                    return;
                }
                // Start a burst: the asking side sends a small request.
                let at = x.next_burst;
                x.left = x.burst;
                x.next_burst += x.period;
                match &mut x.wire {
                    Wire::Tcp(k) => {
                        let mut kk = *k;
                        if !x.up {
                            let q = if x.ask.is_empty() {
                                pktgen::tls_app_data(120 + (x.sent as usize % 300), &mut self.rng)
                            } else {
                                x.ask.as_bytes().to_vec()
                            };
                            self.seg(at, &mut kk, true, tcpflag::ACK | tcpflag::PSH, &q);
                        }
                        *k = kk;
                        x.next_pkt = at + kk.rtt;
                    }
                    Wire::Quic(u) => {
                        let uu = *u;
                        let q = pktgen::quic_short(70, &mut self.rng);
                        self.udp(at, uu.c, uu.s, uu.cp, uu.sp, &q);
                        x.next_pkt = at + uu.rtt;
                    }
                }
                continue;
            }
            let at = x.next_pkt;
            let n = (x.left as usize).min(MSS);
            x.left -= n as u64;
            x.sent += 1;
            match &mut x.wire {
                Wire::Tcp(k) => {
                    let mut kk = *k;
                    let data = pktgen::tls_app_data(n, &mut self.rng);
                    let from_client = x.up;
                    self.seg(at, &mut kk, from_client, tcpflag::ACK, &data);
                    if x.sent.is_multiple_of(2) || x.left == 0 {
                        let back = if from_client { kk.rtt } else { 80_000 };
                        self.seg(at + back, &mut kk, !from_client, tcpflag::ACK, b"");
                    }
                    *k = kk;
                }
                Wire::Quic(u) => {
                    let uu = *u;
                    let p = pktgen::quic_short(n.min(1250), &mut self.rng);
                    self.udp(at, uu.s, uu.c, uu.sp, uu.cp, &p);
                    if x.sent.is_multiple_of(4) {
                        let a = pktgen::quic_short(45, &mut self.rng);
                        self.udp(at + 60_000, uu.c, uu.s, uu.cp, uu.sp, &a);
                    }
                }
            }
            x.next_pkt = at + gap;
        }
    }

    fn scan_step(&mut self, sc: &mut Scan, t1: u64) {
        while sc.i < sc.ports.len() && sc.next < t1 {
            let port = sc.ports[sc.i];
            let at = sc.next;
            let src = dev_ep(sc.src);
            let dst = dev_ep(sc.dst);
            let sp = 40_000 + (sc.i as u16 % 2000);
            let seq = 0x1000_0000u32.wrapping_add(sc.i as u32 * 7919);
            self.frame(
                at,
                src,
                dst,
                Proto::Tcp {
                    sport: sp,
                    dport: port,
                    flags: tcpflag::SYN,
                    seq,
                    ack: 0,
                },
                b"",
            );
            let rtt = lan_rtt(sc.src) + lan_rtt(sc.dst) / 2;
            if sc.open.contains(&port) {
                self.frame(
                    at + rtt,
                    dst,
                    src,
                    Proto::Tcp {
                        sport: port,
                        dport: sp,
                        flags: tcpflag::SYN | tcpflag::ACK,
                        seq: 0x2000_0000,
                        ack: seq.wrapping_add(1),
                    },
                    b"",
                );
                self.frame(
                    at + rtt + 100_000,
                    src,
                    dst,
                    Proto::Tcp {
                        sport: sp,
                        dport: port,
                        flags: tcpflag::RST,
                        seq: seq.wrapping_add(1),
                        ack: 0,
                    },
                    b"",
                );
            } else {
                self.frame(
                    at + rtt,
                    dst,
                    src,
                    Proto::Tcp {
                        sport: port,
                        dport: sp,
                        flags: tcpflag::RST | tcpflag::ACK,
                        seq: 0,
                        ack: seq.wrapping_add(1),
                    },
                    b"",
                );
            }
            sc.i += 1;
            sc.next += sc.gap;
        }
    }

    /// Generate one chunk `[t0, t0 + CHUNK_NS)`.
    fn chunk(&mut self, t0: u64) {
        let t1 = t0 + CHUNK_NS;
        if self.traffic == 0 {
            return;
        }
        for (p, at) in self.timeline.starts(t0, t1) {
            self.enter(p, at);
        }
        // Timers in a fixed order.
        for i in 0..self.timers.len() {
            while self.timers[i].next < t1 {
                let tm = self.timers[i];
                self.run(tm.next, tm.task);
                let scale = if tm.scaled {
                    1.0 / self.load.max(0.05)
                } else {
                    1.0
                };
                let jit = 1.0 + tm.jitter as f64 * self.rng.f64();
                let step = (tm.period as f64 * scale * jit).max(1e6) as u64;
                self.timers[i].next = tm.next + step;
            }
        }
        self.run_flows(t0, t1);
    }

    /// Generate up to `t` and hand every frame due by then to `f`.
    pub fn advance(&mut self, t: u64, mut f: impl FnMut(u64, &[u8], u32)) {
        while self.gen_ns <= t {
            let t0 = self.gen_ns;
            self.chunk(t0);
            self.gen_ns += CHUNK_NS;
        }
        while self.pending.peek().is_some_and(|o| o.ts <= t) {
            let o = self.pending.pop().unwrap();
            f(o.ts, &o.data, o.wire);
        }
    }
}

// ---------------------------------------------------------------- feeds

pub fn home_sources() -> Vec<SourceInfo> {
    vec![SourceInfo {
        id: 0,
        name: "demo-home-lan".into(),
        kind: SourceKind::Demo,
    }]
}

/// The classifier as the demo uses it: the router mirror sees all of the
/// LAN, no local addresses (direction by the private side).
fn classifier() -> Classifier {
    let mut c = Config::default();
    // The return episode: the household phone is away for about 9
    // minutes of demo time.
    c.watch.ret.enabled = true;
    c.watch.ret.absent_ns = DEMO_RETURN_NS;
    let mut c = Classifier::new(c);
    c.set_vantage(bitfrost_core::netmodel::Vantage::Demo, &[]);
    c
}

/// The demo's classifier publishing to a new handle on `feed`.
fn attach(c: &mut Classifier, feed: &mut Feed) {
    let net = bitfrost_core::netmodel::shared();
    c.set_net_shared(net.clone());
    feed.net = Some(net);
}

/// `[watch.return] absent_after` of the demo: 5 minutes.
pub const DEMO_RETURN_NS: u64 = 300 * S;

fn feed_frame(c: &mut Classifier, sink: &mut FeedSink, ts: u64, data: &[u8], wire: u32) {
    let ev = c.process_with(
        &RawPacket {
            ts_ns: ts,
            linktype: linktype::ETHERNET,
            data,
            wire_len: wire,
            dir: LinkDir::Unknown,
            source_id: 0,
        },
        sink,
    );
    if let Some(ev) = ev {
        sink.push(ev);
    }
}

/// Synchronous home demo driven by the caller's simulated clock.
pub struct SyncHome {
    home: Home,
    classifier: Classifier,
    sink: FeedSink,
    stage: Arc<AtomicU8>,
}

impl SyncHome {
    pub fn new(seed: u64, intensity: f32, traffic: u8) -> (SyncHome, Feed) {
        let (sink, mut feed) = feed::channel(
            feed::DEFAULT_EVENT_RING,
            feed::DEFAULT_STRING_RING,
            "demo home (synthetic)",
            home_sources(),
        );
        let stage = Arc::new(AtomicU8::new(0));
        feed.stage = Some(stage.clone());
        let mut classifier = classifier();
        attach(&mut classifier, &mut feed);
        (
            SyncHome {
                home: Home::new(seed, intensity, traffic),
                classifier,
                sink,
                stage,
            },
            feed,
        )
    }

    pub fn advance_to(&mut self, t_ns: u64) {
        let (c, sink) = (&mut self.classifier, &mut self.sink);
        self.home
            .advance(t_ns, |ts, data, wire| feed_frame(c, sink, ts, data, wire));
        self.stage.store(
            self.home.phase_at(t_ns).map_or(0, |p| p as u8),
            Ordering::Relaxed,
        );
    }

    pub fn home(&self) -> &Home {
        &self.home
    }

    pub fn classifier(&self) -> &Classifier {
        &self.classifier
    }
}

/// The home demo on its own thread, paced by the wall clock.
pub fn spawn_home(seed: u64, intensity: f32, traffic: u8) -> Feed {
    let (mut sink, mut feed) = feed::channel(
        feed::DEFAULT_EVENT_RING,
        feed::DEFAULT_STRING_RING,
        "demo home (synthetic)",
        home_sources(),
    );
    let stage = Arc::new(AtomicU8::new(0));
    feed.stage = Some(stage.clone());
    let mut c = classifier();
    attach(&mut c, &mut feed);
    let stop = Arc::new(AtomicBool::new(false));
    let stop2 = stop.clone();
    let handle = std::thread::Builder::new()
        .name("bitfrost-demo-home".into())
        .spawn(move || {
            let mut home = Home::new(seed, intensity, traffic);
            let start = Instant::now();
            while !stop2.load(Ordering::Relaxed) {
                let now = start.elapsed().as_nanos() as u64;
                home.advance(now, |ts, data, wire| {
                    feed_frame(&mut c, &mut sink, ts, data, wire)
                });
                stage.store(home.phase_at(now).map_or(0, |p| p as u8), Ordering::Relaxed);
                std::thread::sleep(Duration::from_millis(2));
            }
        })
        .expect("spawn demo thread");
    feed.with_worker(stop, handle)
}

#[cfg(test)]
mod tests {
    use super::*;
    use bitfrost_core::StrKind;
    use bitfrost_core::markup::plain;

    fn packets_hash(seed: u64, traffic: u8, until: u64) -> (u64, u64) {
        let mut h = Home::new(seed, 1.0, traffic);
        let (mut hash, mut n) = (0xcbf2_9ce4_8422_2325u64, 0u64);
        let mut eat = |b: &[u8]| {
            for &x in b {
                hash = (hash ^ x as u64).wrapping_mul(0x100_0000_01b3);
            }
        };
        let mut t = 0;
        while t < until {
            t += 250 * MS;
            h.advance(t, |ts, data, wire| {
                n += 1;
                eat(&ts.to_le_bytes());
                eat(&wire.to_le_bytes());
                eat(data);
            });
        }
        (hash, n)
    }

    #[test]
    fn same_seed_same_packets_and_traffic_scales_everything() {
        let a = packets_hash(1, 2, 90 * S);
        assert_eq!(a, packets_hash(1, 2, 90 * S), "same seed, other packets");
        assert_ne!(
            a.0,
            packets_hash(2, 2, 90 * S).0,
            "the seed changes nothing"
        );
        let low = packets_hash(1, 1, 90 * S).1;
        let high = packets_hash(1, 3, 90 * S).1;
        assert!(low < a.1 && a.1 < high, "{low} {} {high}", a.1);
        assert_eq!(packets_hash(1, 0, 30 * S).1, 0, "traffic 0 is silence");
    }

    #[test]
    fn timeline_follows_the_script_and_loops() {
        let tl = Timeline::new();
        let order: Vec<Phase> = tl.slots().iter().map(|s| s.0).collect();
        let enabled: Vec<Phase> = SCRIPT
            .iter()
            .map(|s| s.0)
            .filter(|p| p.detector().is_none_or(|d| d.enabled()))
            .collect();
        assert_eq!(order, enabled);
        // The hook of a detector that does not exist is not in the loop.
        assert!(!order.contains(&Phase::DnsTunnel));
        for p in [Phase::ArpSpoof, Phase::RogueDhcp, Phase::LlmnrPoison] {
            assert!(order.contains(&p), "{p:?}");
        }
        assert_eq!(tl.len_ns(), 600 * S, "ten minutes");
        // The first staged attack: the camera's first probe at 20 s.
        let (p, a, _) = tl.slots()[1];
        assert_eq!(p, Phase::PortScan);
        assert_eq!(a + 4 * S, 20 * S, "first probe at 20 s");
        for w in tl.slots().windows(2) {
            assert_eq!(w[0].2, w[1].1, "gap in the timeline");
        }
        assert_eq!(tl.at(tl.len_ns() + 5 * S), (Phase::Evening, tl.len_ns()));
    }

    /// One loop through the classifier: the HUD stage follows the phases in
    /// order, each staged attack is found by exactly its detectors within
    /// the expected time, and nothing else is ever reported.
    #[test]
    fn phases_in_order_and_staged_attacks_are_detected() {
        use bitfrost_core::watch::{self, Severity};
        let (mut demo, mut feed) = SyncHome::new(1, 1.0, 2);
        let tl = demo.home().timeline().clone();
        let stage = feed.stage.clone().unwrap();
        let mut seen: Vec<Phase> = Vec::new();
        // (time, detector, severity, summary) of every new occurrence.
        let mut alerts: Vec<(u64, Detector, Severity, String)> = Vec::new();
        let mut t = 0;
        while t < tl.len_ns() + 2 * S {
            t += 100 * MS;
            demo.advance_to(t);
            let p = Phase::from_u8(stage.load(Ordering::Relaxed)).unwrap();
            if seen.last() != Some(&p) {
                seen.push(p);
            }
            feed.drain_events(usize::MAX, |_| {});
            while let Some(s) = feed.pop_string() {
                if s.kind == StrKind::Anomaly {
                    let n = watch::decode(&s.text).expect("a Watcher note");
                    if n.new {
                        alerts.push((n.first_ns, n.det, n.sev, plain(&s.text)));
                    }
                }
            }
            while feed.pop_flow().is_some() {}
        }
        let mut want: Vec<Phase> = tl.slots().iter().map(|s| s.0).collect();
        want.push(Phase::Evening);
        assert_eq!(seen, want, "phases out of order");
        let slot = |p: Phase| *tl.slots().iter().find(|s| s.0 == p).unwrap();
        let in_phase = |p: Phase| -> Vec<(u64, Detector, Severity)> {
            let (_, a, b) = slot(p);
            alerts
                .iter()
                .filter(|x| x.0 >= a && x.0 < b)
                .map(|x| (x.0 - a, x.1, x.2))
                .collect()
        };
        // The camera starts probing 4 s into the phase; the detector needs
        // 16 ports at 45 ms per probe (under a second).
        let scan = in_phase(Phase::PortScan);
        assert_eq!(scan.len(), 1, "{alerts:?}");
        assert_eq!((scan[0].1, scan[0].2), (Detector::PortScan, Severity::Warn));
        assert!(scan[0].0 >= 4 * S && scan[0].0 <= 6 * S, "{scan:?}");
        // The guest's first frame (DHCP) arrives 3 s into the phase.
        let new = in_phase(Phase::NewDevice);
        assert_eq!(new.len(), 1, "{alerts:?}");
        assert_eq!(new[0].1, Detector::NewDevice);
        assert!(new[0].0 >= 3 * S && new[0].0 <= 4 * S, "{new:?}");
        // The laptop's first spoofed reply 3 s in: the gateway, an alert.
        let arp = in_phase(Phase::ArpSpoof);
        assert_eq!(
            arp,
            [(3 * S, Detector::ArpSpoof, Severity::Alert)],
            "{alerts:?}"
        );
        // The travel router: a new device (2 s), then its offer (5 s).
        let dhcp = in_phase(Phase::RogueDhcp);
        assert_eq!(
            dhcp,
            [
                (2 * S, Detector::NewDevice, Severity::Warn),
                (5 * S + MS, Detector::RogueDhcp, Severity::Alert),
            ],
            "{alerts:?}"
        );
        // The camera answers the laptop's LLMNR question 3 s in.
        let llmnr = in_phase(Phase::LlmnrPoison);
        assert_eq!(
            llmnr,
            [(3 * S + MS, Detector::LlmnrPoison, Severity::Alert)],
            "{alerts:?}"
        );
        // The household phone, seen in the evening, comes home 8 s into
        // the night: one orange notice with its announced name.
        let night = in_phase(Phase::Night);
        assert_eq!(
            night.iter().map(|x| (x.0, x.1, x.2)).collect::<Vec<_>>(),
            [(8 * S, Detector::Return, Severity::Notice)],
            "{alerts:?}"
        );
        let back = alerts.iter().find(|a| a.1 == Detector::Return).unwrap();
        assert!(
            back.3.starts_with("Kims-iPhone back-after 8 min"),
            "{}",
            back.3
        );
        // Nothing else, ever.
        assert_eq!(alerts.len(), 7, "{alerts:?}");
    }
}
