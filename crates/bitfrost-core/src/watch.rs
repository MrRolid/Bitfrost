//! The Watcher: anomaly detectors (SPEC 2.7: highlighting, not an IDS).
//!
//! Every anomaly the viewer shows comes from here (SCENES 0.1): a detector
//! looks at real packets, marks the ones that make the pattern
//! (`flags::ANOMALY`) and reports an *incident*. Nothing else may raise an
//! anomaly – the demo generators stage attacks only as packets and let these
//! detectors find them.
//!
//! Passive only: the Watcher never sends a packet and never blocks
//! anything. It sees what the capture sees – on a switched network without
//! a mirror port that is broadcast, multicast and this host's own traffic.
//!
//! # Rules
//!
//! Learning: everything seen during the first `learn_ns` of a capture
//! (devices, DHCP servers, IPv6 routers, DNS resolvers) is the baseline,
//! together with what the config lists. Devices seen in an earlier live
//! run ([`known`], `WatchConfig::remembered`) are part of the baseline too. When no DHCP server, router or
//! resolver was seen during learning, the first one seen later is trusted.
//!
//! - **PortScan** (warn): one source sends bare SYNs to at least
//!   `scan_ports` distinct ports within `scan_window_ns`.
//! - **NewDevice** (warn): a source MAC that was not seen during learning,
//!   is not in `known_macs` and was not seen in an earlier run shows up in at least two frames (a lone
//!   frame is not a device – random-MAC floods are the MacFlood detector's).
//! - **ArpSpoof**: an ARP sender claims an IPv4 address that is bound to a
//!   different MAC while that MAC is still active (seen within
//!   `arp_quiet_ns` and not moved to another address). Gateway address:
//!   alert; any other address: warn (two MACs answer for one IP). Not
//!   reported: ARP probes (sender 0.0.0.0), a boot gratuitous ARP or a DHCP
//!   lease that moved to a new device after the old one went quiet, and
//!   VRRP / HSRP / CARP virtual router MACs.
//! - **RogueDhcp** (alert): a DHCP OFFER or ACK from a server that is not
//!   trusted, or from a trusted server that suddenly hands out a different
//!   router or DNS option than it did before.
//! - **RogueRa**: an IPv6 Router Advertisement from an unknown router with
//!   a non-zero lifetime (alert), from a trusted router's address but
//!   another MAC (alert, also with lifetime 0: that removes the real
//!   router), with lifetime 0 from an unknown source that still carries a
//!   prefix or DNS servers (alert), or from a trusted router with a prefix
//!   or RDNSS it did not announce before (warn).
//! - **LlmnrPoison**: an LLMNR, NBNS or mDNS answer that maps a name to the
//!   responder's own address although another host announced that name
//!   (DHCP host name, mDNS, NetBIOS registration), or an LLMNR / NBNS
//!   responder that answers a name other than its own or at least
//!   `llmnr_names` different names in a minute. Alert for LLMNR / NBNS,
//!   warn for mDNS. An answer that points at a third host (a sleep proxy) is
//!   not poisoning.
//! - **MacFlood** (alert): at least `mac_flood_rate` previously unseen source
//!   MACs within one second and `flood_factor` times the learned baseline
//!   (not in the first 10 s of a capture, when every address is new).
//! - **SynFlood** (alert) / **RstStorm** (warn): per target address, the
//!   rate of half-open SYNs (SYNs whose handshake was not completed) or of
//!   RSTs reaches `syn_flood_rate` / `rst_storm_rate` per second and
//!   `flood_factor` times its own baseline.
//! - **ForeignDns** (info): a local device sends DNS queries to a resolver
//!   that is neither configured nor learned (DHCP option 6, RDNSS, or used
//!   during learning). One incident per device, never marks packets.
//! - **CleartextLogin** (warn): a client sends a password in plain text
//!   (HTTP Basic, FTP, POP3, IMAP, SMTP, Telnet; see [`login`]). One
//!   incident per client, server and protocol, reported once; every
//!   further login only counts up. The password and the user name are
//!   never kept, not even their length.
//! - **DnsTunnel** (warn): at least three of four signs of data smuggled in
//!   plain DNS for one client and registered domain within two minutes
//!   (see [`tunnel`]).
//!
//! # Incidents and notes
//!
//! Repeats aggregate: an incident is keyed by detector and subject (the
//! scanner, the claimed address, the rogue server...). A new occurrence of
//! the same incident counts up instead of opening a new line. Each
//! incident carries evidence: severity, addresses with vendors, first and
//! last time, packet count and the matched rule. It leaves the Watcher as
//! a [`Note`]: a marked-up summary with a machine-readable trailer
//! ([`crate::markup::meta`]), decoded by [`decode`].
//!
//! Fixed memory, no allocation per packet: every table is allocated once;
//! only a note (a new occurrence, or an update at most every 2 s per
//! active incident) allocates its text, like every decoded string.

use crate::markup as mk;
use crate::parse::{L3, L4, Packet, tcpflag};

const S: u64 = 1_000_000_000;

/// Distinct destination ports probed with a bare SYN within the window.
pub const SCAN_PORTS: usize = 16;
pub const SCAN_WINDOW_NS: u64 = 5 * S;
/// A scanner's probes stay marked until it pauses this long.
pub const SCAN_HOLD_NS: u64 = 10 * S;
/// Devices, servers and resolvers seen in the first this many ns of a
/// capture are the baseline.
pub const LEARN_NS: u64 = 120 * S;
/// An IP's old MAC that has been silent this long may hand the address over.
pub const ARP_QUIET_NS: u64 = 300 * S;

const SCAN_SLOTS: usize = 64;
const PROBES: usize = 32;
const MAC_SLOTS: usize = 4096;
const CANDIDATES: usize = 64;
const ARP_SLOTS: usize = 1024;
const INCIDENTS: usize = 64;
const FIELDS: usize = 8;
const NAME_SLOTS: usize = 512;
const RESPONDERS: usize = 32;
const RESPONDER_NAMES: usize = 8;
const RATE_SLOTS: usize = 64;
const PENDING: usize = 4096;
const ROUTERS: usize = 8;
const SERVERS: usize = 8;
const RESOLVERS: usize = 16;
const DNS_DEVICES: usize = 64;
const ARP_ASKS: usize = 32;
const LOGINS: usize = 512;
/// An ARP reply within this time of a matching request is solicited.
const ARP_ASK_NS: u64 = 2 * S;

/// Minimum time between two update notes of one incident.
const UPDATE_NS: u64 = 2 * S;
/// MacFlood is quiet while every address is new.
const WARMUP_NS: u64 = 10 * S;
const ARP_HOLD_NS: u64 = 30 * S;
const DHCP_HOLD_NS: u64 = 60 * S;
const RA_HOLD_NS: u64 = 60 * S;
const NAME_HOLD_NS: u64 = 60 * S;
const NAME_WINDOW_NS: u64 = 60 * S;
const FLOOD_HOLD_NS: u64 = 10 * S;
const DNS_HOLD_NS: u64 = 600 * S;
const TUNNEL_HOLD_NS: u64 = 60 * S;

/// How serious an incident is; drives the presentation (SPEC 2.7):
/// info = the anomaly box only, notice (orange) = plus the event log and a
/// soft chime, warn = plus the earcon and the scenes, alert = plus the
/// glitch and the enlarged anomaly box.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Severity {
    Info,
    /// Between info and warn: worth noticing, not an attack (a device
    /// came back).
    Notice,
    Warn,
    Alert,
}

impl Severity {
    pub fn key(self) -> &'static str {
        match self {
            Severity::Info => "info",
            Severity::Notice => "notice",
            Severity::Warn => "warn",
            Severity::Alert => "alert",
        }
    }

    pub const ALL: [Severity; 4] = [
        Severity::Info,
        Severity::Notice,
        Severity::Warn,
        Severity::Alert,
    ];

    fn letter(self) -> char {
        match self {
            Severity::Info => 'i',
            Severity::Notice => 'o',
            Severity::Warn => 'w',
            Severity::Alert => 'a',
        }
    }

    fn from_letter(s: &str) -> Option<Severity> {
        Some(match s {
            "i" => Severity::Info,
            "o" => Severity::Notice,
            "w" => Severity::Warn,
            "a" => Severity::Alert,
            _ => return None,
        })
    }
}

/// The detectors.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Detector {
    PortScan,
    NewDevice,
    ArpSpoof,
    RogueDhcp,
    RogueRa,
    LlmnrPoison,
    MacFlood,
    SynFlood,
    RstStorm,
    ForeignDns,
    /// A known device is back after a long absence (`[watch.return]`, off
    /// by default: it tracks when people come and go).
    Return,
    /// Data smuggled in plain DNS ([`tunnel`]).
    DnsTunnel,
    /// A login sent in plain text ([`login`]).
    CleartextLogin,
}

impl Detector {
    pub const COUNT: usize = 13;
    pub const ALL: [Detector; Detector::COUNT] = [
        Detector::PortScan,
        Detector::NewDevice,
        Detector::ArpSpoof,
        Detector::RogueDhcp,
        Detector::RogueRa,
        Detector::LlmnrPoison,
        Detector::MacFlood,
        Detector::SynFlood,
        Detector::RstStorm,
        Detector::ForeignDns,
        Detector::Return,
        Detector::DnsTunnel,
        Detector::CleartextLogin,
    ];

    pub fn index(self) -> usize {
        self as usize
    }

    /// Stable id: config (`[watch] disable`), notes, `.ftl` keys
    /// (`watch-det-<key>`).
    pub fn key(self) -> &'static str {
        match self {
            Detector::PortScan => "port-scan",
            Detector::NewDevice => "new-device",
            Detector::ArpSpoof => "arp-spoof",
            Detector::RogueDhcp => "rogue-dhcp",
            Detector::RogueRa => "rogue-ra",
            Detector::LlmnrPoison => "llmnr-poison",
            Detector::MacFlood => "mac-flood",
            Detector::SynFlood => "syn-flood",
            Detector::RstStorm => "rst-storm",
            Detector::ForeignDns => "foreign-dns",
            Detector::Return => "return",
            Detector::DnsTunnel => "dns-tunnel",
            Detector::CleartextLogin => "cleartext-login",
        }
    }

    /// The rule shown for the detector as a whole (Settings).
    pub fn rule(self) -> &'static str {
        match self {
            Detector::ArpSpoof => "arp-gateway",
            Detector::RogueDhcp => "dhcp-rogue-server",
            Detector::RogueRa => "ra-rogue-router",
            Detector::LlmnrPoison => "name-not-own",
            Detector::Return => "device-returned",
            d => d.key(),
        }
    }

    pub fn from_key(s: &str) -> Option<Detector> {
        let s = s.replace('_', "-");
        Detector::ALL.iter().copied().find(|d| d.key() == s)
    }

    /// English name (logs, `bitfrost watch`).
    pub fn name(self) -> &'static str {
        match self {
            Detector::PortScan => "port scan",
            Detector::NewDevice => "new device",
            Detector::ArpSpoof => "ARP spoofing",
            Detector::RogueDhcp => "rogue DHCP",
            Detector::RogueRa => "rogue IPv6 router advertisement",
            Detector::LlmnrPoison => "LLMNR/NBNS/mDNS poisoning",
            Detector::MacFlood => "MAC flood",
            Detector::SynFlood => "SYN flood",
            Detector::RstStorm => "RST storm",
            Detector::ForeignDns => "foreign DNS resolver",
            Detector::Return => "device returned",
            Detector::DnsTunnel => "possible DNS tunnel",
            Detector::CleartextLogin => "unencrypted login",
        }
    }

    /// The word (`w-<key>` in the .ftl files) a summary line starts with.
    pub fn word(self) -> &'static str {
        match self {
            Detector::NewDevice => "new-unknown-mac",
            Detector::Return => "back-after",
            Detector::DnsTunnel => "looks-like-dns-tunnel",
            Detector::CleartextLogin => "password-unencrypted",
            d => d.key(),
        }
    }
}

/// Every rule id a note can carry (`watch-rule-<id>` in the .ftl files).
pub const RULES: &[&str] = &[
    "port-scan",
    "new-device",
    "arp-gateway",
    "arp-conflict",
    "dhcp-rogue-server",
    "dhcp-options-changed",
    "ra-rogue-router",
    "ra-spoofed",
    "ra-lifetime-zero",
    "ra-prefix-changed",
    "ra-rdnss-changed",
    "name-owned-by-other",
    "name-not-own",
    "names-many",
    "mac-flood",
    "syn-flood",
    "rst-storm",
    "foreign-dns",
    "device-returned",
    "dns-tunnel",
    "cleartext-login",
];

/// Every evidence field id (`watch-field-<id>`).
pub const FIELD_IDS: &[&str] = &[
    "mac",
    "ip",
    "peak-rate",
    "baseline",
    "sample-mac",
    "claimed-ip",
    "claiming-mac",
    "owner-mac",
    "victim-mac",
    "arp-message",
    "server",
    "server-mac",
    "router-option",
    "dns-option",
    "learned-router",
    "learned-dns",
    "trusted-server",
    "offered-ip",
    "client-mac",
    "router",
    "router-mac",
    "router-lifetime",
    "prefix",
    "prefix-length",
    "rdnss",
    "trusted-mac",
    "responder",
    "responder-mac",
    "protocol",
    "asked-by",
    "name-owner",
    "own-name",
    "name",
    "target",
    "port",
    "sources",
    "device",
    "device-mac",
    "resolver",
    "expected-resolver",
    "scanner",
    "scanner-mac",
    "ports",
    "window-s",
    "away",
    "client",
    "domain",
    "unique-names",
    "bytes",
    "encoded-names",
    "data-questions",
];

/// Every word a summary or a value uses (`w-<id>`).
pub const WORDS: &[&str] = &[
    "port-scan",
    "ports",
    "new-unknown-mac",
    "arp-spoof",
    "rogue-dhcp",
    "rogue-ra",
    "llmnr-poison",
    "mac-flood",
    "syn-flood",
    "rst-storm",
    "foreign-dns",
    "gateway-is-now",
    "is-now",
    "answers",
    "arp-reply",
    "arp-unsolicited-reply",
    "arp-gratuitous",
    "arp-request",
    "back-after",
    "randomized-mac",
    "possibly",
    "looks-like-dns-tunnel",
    "password-unencrypted",
];

/// Detector settings (`[watch]` in the config).
#[derive(Clone, Debug, PartialEq)]
pub struct WatchConfig {
    /// Detectors switched off.
    pub disabled: Vec<Detector>,
    pub learn_ns: u64,
    /// Devices that are never new.
    pub known_macs: Vec<[u8; 6]>,
    /// Devices seen in earlier live runs (loaded from the state file, see
    /// [`known`]); never new either.
    pub remembered: Vec<[u8; 6]>,
    /// Live capture keeps the devices it sees in a state file per
    /// interface and loads them on the next start (`remember_devices`).
    pub remember_devices: bool,
    /// The IPv4 gateway (else learned: DHCP router option, or the MAC that
    /// brings in traffic from public addresses).
    pub gateway: Option<[u8; 4]>,
    pub dhcp_servers: Vec<[u8; 4]>,
    /// IPv6 routers by their link-local address.
    pub ipv6_routers: Vec<[u8; 16]>,
    /// DNS resolvers ((address, is IPv6)).
    pub resolvers: Vec<([u8; 16], bool)>,
    pub scan_ports: usize,
    pub scan_window_ns: u64,
    pub arp_quiet_ns: u64,
    /// New source MACs per second.
    pub mac_flood_rate: u32,
    /// Half-open SYNs per second and target.
    pub syn_flood_rate: u32,
    /// RSTs per second and target.
    pub rst_storm_rate: u32,
    /// A rate must also be this many times its learned baseline.
    pub flood_factor: f32,
    /// Distinct names one LLMNR / NBNS responder may answer in a minute.
    pub llmnr_names: usize,
    /// DnsTunnel: unique names under one domain in the window ...
    pub tunnel_names: u32,
    /// ... bytes carried in the window ...
    pub tunnel_bytes: u64,
    /// ... and the domains never looked at (lower case, no dots around).
    pub tunnel_ignore: Vec<String>,
    /// `[watch.return]`: a known device back after a long absence.
    pub ret: ReturnConfig,
    /// `[capture]` (rc7): capture mode, gateway overrides and the local
    /// networks. Travels with the Watcher's settings to every source; the
    /// Watcher itself uses the explicit local networks.
    pub capture: crate::netmodel::NetConfig,
}

/// Default absence before a returning device is reported.
pub const RETURN_ABSENT_NS: u64 = 2 * 3600 * S;

/// `[watch.return]`.
#[derive(Clone, Debug, PartialEq)]
pub struct ReturnConfig {
    /// On by default: a known MAC reappearing after a long absence is
    /// security relevant.
    pub enabled: bool,
    /// Absent (no frame from its MAC, while capturing) longer than this.
    pub absent_ns: u64,
    /// Only these devices (empty = every known device) ...
    pub watch_macs: Vec<[u8; 6]>,
    /// ... or these names (user names, announced host names).
    pub watch_names: Vec<String>,
    /// Never these devices (return alert switched off in the launcher's
    /// Devices page).
    pub quiet_macs: Vec<[u8; 6]>,
}

impl Default for ReturnConfig {
    fn default() -> Self {
        ReturnConfig {
            enabled: true,
            absent_ns: RETURN_ABSENT_NS,
            watch_macs: Vec::new(),
            watch_names: Vec::new(),
            quiet_macs: Vec::new(),
        }
    }
}

impl Default for WatchConfig {
    fn default() -> Self {
        WatchConfig {
            disabled: Vec::new(),
            learn_ns: LEARN_NS,
            known_macs: Vec::new(),
            remembered: Vec::new(),
            remember_devices: true,
            gateway: None,
            dhcp_servers: Vec::new(),
            ipv6_routers: Vec::new(),
            resolvers: Vec::new(),
            scan_ports: SCAN_PORTS,
            scan_window_ns: SCAN_WINDOW_NS,
            arp_quiet_ns: ARP_QUIET_NS,
            mac_flood_rate: 50,
            syn_flood_rate: 200,
            rst_storm_rate: 200,
            flood_factor: 10.0,
            llmnr_names: 3,
            tunnel_names: tunnel::NAMES,
            tunnel_bytes: tunnel::BYTES,
            tunnel_ignore: tunnel::IGNORE.iter().map(|s| s.to_string()).collect(),
            ret: ReturnConfig::default(),
            capture: crate::netmodel::NetConfig::default(),
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct WatchStats {
    /// Occurrences per detector ([`Detector::index`]).
    pub occurrences: [u64; Detector::COUNT],
    /// Packets marked as part of an anomaly.
    pub marked: u64,
    /// MAC table full: new addresses are no longer learned.
    pub mac_table_full: u64,
}

impl WatchStats {
    pub fn count(&self, d: Detector) -> u64 {
        self.occurrences[d.index()]
    }

    pub fn total(&self) -> u64 {
        self.occurrences.iter().sum()
    }
}

/// A detector's verdict on one packet.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Verdict {
    /// The packet is part of a warn / alert anomaly (`flags::ANOMALY`).
    pub mark: bool,
}

/// An incident report leaving the Watcher (one ticker / anomaly box line).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Note {
    pub det: Detector,
    pub sev: Severity,
    /// A new occurrence (false: an update of the counters / evidence).
    pub new: bool,
    /// Marked-up summary + machine-readable trailer (see [`decode`]).
    pub text: String,
}

// ---------------------------------------------------------------- evidence

/// A name as evidence (fixed size; longer names are cut).
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct Name {
    b: [u8; 48],
    len: u8,
}

impl std::fmt::Debug for Name {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{:?}", self.as_str())
    }
}

impl Name {
    const EMPTY: Name = Name { b: [0; 48], len: 0 };

    fn from_bytes(s: &[u8]) -> Name {
        let mut n = Name::EMPTY;
        for &c in s.iter().take(48) {
            let c = if c.is_ascii_graphic() { c } else { b'?' };
            n.b[n.len as usize] = c;
            n.len += 1;
        }
        n
    }

    pub fn as_str(&self) -> &str {
        std::str::from_utf8(&self.b[..self.len as usize]).unwrap_or("")
    }

    fn is_empty(&self) -> bool {
        self.len == 0
    }

    fn push(&mut self, c: u8) {
        if (self.len as usize) < self.b.len() {
            self.b[self.len as usize] = if c.is_ascii_graphic() { c } else { b'?' };
            self.len += 1;
        }
    }

    /// Canonical identity: the first label, lowercase (`NAS`, `nas.local`
    /// and `nas.home.arpa` are one name).
    fn hash(&self) -> u32 {
        let mut h: u32 = 0x811c_9dc5;
        for &c in &self.b[..self.len as usize] {
            if c == b'.' {
                break;
            }
            h ^= c.to_ascii_lowercase() as u32;
            h = h.wrapping_mul(0x0100_0193);
        }
        h | 1
    }
}

/// One evidence value.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Val {
    Ip([u8; 16], bool),
    Mac([u8; 6]),
    Num(u64),
    /// Per second.
    Rate(u64),
    Name(Name),
    /// Protocol vocabulary, shown as is ("LLMNR").
    Text(&'static str),
    /// A word the viewer translates (`w-<key>`).
    Word(&'static str),
    /// A duration in seconds ("2 h 14 min").
    Secs(u64),
    Percent(u32),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Field {
    /// `.ftl` id `watch-field-<key>`.
    key: &'static str,
    val: Val,
}

const NO_FIELD: Field = Field {
    key: "",
    val: Val::Num(0),
};

fn f(key: &'static str, val: Val) -> Field {
    Field { key, val }
}

fn fip(key: &'static str, ip: &[u8; 16], v6: bool) -> Field {
    f(key, Val::Ip(*ip, v6))
}

fn fip4(key: &'static str, ip: [u8; 4]) -> Field {
    f(key, Val::Ip(ip16(ip), false))
}

fn ip16(ip: [u8; 4]) -> [u8; 16] {
    let mut a = [0u8; 16];
    a[..4].copy_from_slice(&ip);
    a
}

fn ip_text(ip: &[u8; 16], v6: bool) -> String {
    if v6 {
        std::net::Ipv6Addr::from(*ip).to_string()
    } else {
        format!("{}.{}.{}.{}", ip[0], ip[1], ip[2], ip[3])
    }
}

pub fn mac_text(m: &[u8; 6]) -> String {
    format!(
        "{:02x}:{:02x}:{:02x}:{:02x}:{:02x}:{:02x}",
        m[0], m[1], m[2], m[3], m[4], m[5]
    )
}

/// MAC with the device's name and vendor:
/// `aa:bb:cc:dd:ee:ff (Living room TV · Vendor)`, marked up (the name as a
/// local-name span: promo fakes it, stealth hides it).
pub fn mac_vendor(m: &[u8; 6]) -> String {
    let name = crate::devnames::get(m);
    let vendor = vendor_markup(m);
    let mac = mk::mac(&mac_text(m));
    match (name, vendor) {
        (Some(n), Some(v)) => format!("{mac} ({} · {v})", mk::host(&n)),
        (Some(n), None) => format!("{mac} ({})", mk::host(&n)),
        (None, Some(v)) => format!("{mac} ({v})"),
        (None, None) => mac,
    }
}

/// The vendor of a MAC, marked up: a randomized (locally administered)
/// MAC says so, with a hint at a named device that announced the same
/// host name ("randomized MAC · possibly Kim's phone") – a hint only,
/// never merged.
pub fn vendor_markup(m: &[u8; 6]) -> Option<String> {
    if crate::oui::randomized(m) {
        return Some(randomized_note(m));
    }
    crate::oui::vendor(m).map(str::to_string)
}

/// "randomized MAC", plus "· possibly <name>" when a stable hint (DHCP
/// host name, mDNS name) matches a device the user named.
pub fn randomized_note(m: &[u8; 6]) -> String {
    let mut s = mk::word("randomized-mac");
    if let Some(n) = crate::devnames::possibly(m) {
        s.push_str(&format!(" · {} {}", mk::word("possibly"), mk::host(&n)));
    }
    s
}

/// "2 h 14 min", "45 min", "30 s".
pub fn duration_text(secs: u64) -> String {
    if secs >= 3600 {
        format!("{} h {} min", secs / 3600, secs / 60 % 60)
    } else if secs >= 60 {
        format!("{} min", secs / 60)
    } else {
        format!("{secs} s")
    }
}

fn val_markup(v: &Val) -> String {
    match v {
        Val::Ip(ip, v6) => mk::ip(&ip_text(ip, *v6)),
        Val::Mac(m) => mac_vendor(m),
        Val::Num(n) => n.to_string(),
        Val::Rate(n) => format!("{n}/s"),
        Val::Name(n) => mk::name(n.as_str()),
        Val::Text(t) => (*t).to_string(),
        Val::Word(w) => mk::word(w),
        Val::Secs(n) => duration_text(*n),
        Val::Percent(n) => format!("{n} %"),
    }
}

#[derive(Clone)]
struct Incident {
    used: bool,
    id: u32,
    det: Detector,
    sev: Severity,
    /// `.ftl` id `watch-rule-<rule>`: the matched rule in plain words.
    rule: &'static str,
    key: u64,
    summary: String,
    first_ns: u64,
    last_ns: u64,
    packets: u64,
    occurrences: u32,
    emitted_ns: u64,
    dirty: bool,
    fields: [Field; FIELDS],
}

impl Default for Incident {
    fn default() -> Self {
        Incident {
            used: false,
            id: 0,
            det: Detector::PortScan,
            sev: Severity::Info,
            rule: "",
            key: 0,
            summary: String::new(),
            first_ns: 0,
            last_ns: 0,
            packets: 0,
            occurrences: 0,
            emitted_ns: 0,
            dirty: false,
            fields: [NO_FIELD; FIELDS],
        }
    }
}

impl Incident {
    fn note(&self, new: bool) -> Note {
        let mut text = self.summary.clone();
        text.push_str(&mk::meta(&format!(
            "v1|{}|{}|{}|{}|{}|{}|{}|{}|{}",
            self.sev.letter(),
            if new { 'n' } else { 'u' },
            self.id,
            self.occurrences,
            self.packets,
            self.first_ns,
            self.last_ns,
            self.det.key(),
            self.rule
        )));
        for fl in self.fields.iter().filter(|x| !x.key.is_empty()) {
            text.push_str(&mk::meta(&format!("f|{}", fl.key)));
            text.push_str(&val_markup(&fl.val));
        }
        Note {
            det: self.det,
            sev: self.sev,
            new,
            text,
        }
    }
}

/// A decoded note (see [`decode`]).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NoteView<'a> {
    pub det: Detector,
    pub sev: Severity,
    pub new: bool,
    /// Incident id (stable for the life of the capture).
    pub id: u32,
    pub occurrences: u32,
    pub packets: u64,
    pub first_ns: u64,
    pub last_ns: u64,
    /// Rule id (`watch-rule-<rule>`).
    pub rule: &'a str,
    /// The marked-up summary line.
    pub summary: &'a str,
    /// Evidence: (field id `watch-field-<key>`, marked-up value).
    pub fields: Vec<(&'a str, &'a str)>,
}

/// Decode a note's text; None for a string without a Watcher trailer.
pub fn decode(text: &str) -> Option<NoteView<'_>> {
    let mut items = mk::trailer(text);
    let (head, _) = items.next()?;
    let h: Vec<&str> = head.split('|').collect();
    if h.len() != 10 || h[0] != "v1" {
        return None;
    }
    let mut v = NoteView {
        sev: Severity::from_letter(h[1])?,
        new: h[2] == "n",
        id: h[3].parse().ok()?,
        occurrences: h[4].parse().ok()?,
        packets: h[5].parse().ok()?,
        first_ns: h[6].parse().ok()?,
        last_ns: h[7].parse().ok()?,
        det: Detector::from_key(h[8])?,
        rule: h[9],
        summary: mk::display(text),
        fields: Vec::new(),
    };
    for (m, value) in items {
        if let Some(k) = m.strip_prefix("f|") {
            v.fields.push((k, value));
        }
    }
    Some(v)
}

/// Who caused an incident, read from its evidence (SCENES 0.1: a scene
/// highlights this device, never a bystander of the marked flow).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Culprit {
    pub ip: Option<([u8; 16], bool)>,
    pub mac: Option<[u8; 6]>,
    /// ArpSpoof: the IPv4 address the poisoner claims (the sender address
    /// of its marked ARP frames); the poisoner itself is known by its MAC.
    pub claimed: Option<[u8; 4]>,
}

impl Culprit {
    /// Does a marked packet sent from `sender` belong to this culprit?
    pub fn sent(&self, sender: &([u8; 16], bool)) -> bool {
        self.ip.as_ref() == Some(sender)
            || self
                .claimed
                .is_some_and(|c| !sender.1 && sender.0[..4] == c && sender.0[4..] == [0; 12])
    }
}

/// IPv4 / IPv6 address of a plain-text evidence value.
pub fn parse_ip(s: &str) -> Option<([u8; 16], bool)> {
    match s.trim().parse::<std::net::IpAddr>().ok()? {
        std::net::IpAddr::V4(a) => Some((ip16(a.octets()), false)),
        std::net::IpAddr::V6(a) => Some((a.octets(), true)),
    }
}

/// The MAC of an evidence value (`aa:bb:cc:dd:ee:ff (Vendor)`).
pub fn parse_mac(s: &str) -> Option<[u8; 6]> {
    let t = s.split_whitespace().next()?;
    let mut m = [0u8; 6];
    let mut parts = t.split(':');
    for b in &mut m {
        let p = parts.next()?;
        if p.len() != 2 {
            return None;
        }
        *b = u8::from_str_radix(p, 16).ok()?;
    }
    parts.next().is_none().then_some(m)
}

impl NoteView<'_> {
    /// A field's plain-text value.
    pub fn field(&self, key: &str) -> Option<String> {
        self.fields
            .iter()
            .find(|(k, _)| *k == key)
            .map(|(_, v)| mk::plain(v))
    }

    /// The device that caused the incident: the scanner, the new device,
    /// the ARP poisoner, the rogue DHCP server or router, the poisoning
    /// responder, the device asking a foreign resolver, the client of a
    /// DNS tunnel or of a login in plain text. None for the
    /// floods (many or spoofed sources: their marked packets' senders are
    /// all there is).
    pub fn culprit(&self) -> Option<Culprit> {
        let (ip, mac) = match self.det {
            Detector::PortScan => ("scanner", "scanner-mac"),
            Detector::NewDevice => ("ip", "mac"),
            Detector::ArpSpoof => ("", "claiming-mac"),
            Detector::RogueDhcp => ("server", "server-mac"),
            Detector::RogueRa => ("router", "router-mac"),
            Detector::LlmnrPoison => ("responder", "responder-mac"),
            Detector::ForeignDns => ("device", "device-mac"),
            Detector::DnsTunnel => ("client", "client-mac"),
            Detector::CleartextLogin => ("client", ""),
            // A returning device caused nothing: no scene blames it.
            Detector::MacFlood | Detector::SynFlood | Detector::RstStorm | Detector::Return => {
                return None;
            }
        };
        let c = Culprit {
            ip: self.field(ip).and_then(|s| parse_ip(&s)),
            mac: self.field(mac).and_then(|s| parse_mac(&s)),
            claimed: (self.det == Detector::ArpSpoof)
                .then(|| self.field("claimed-ip").and_then(|s| parse_ip(&s)))
                .flatten()
                .map(|(a, _)| [a[0], a[1], a[2], a[3]]),
        };
        (c.ip.is_some() || c.mac.is_some()).then_some(c)
    }
}

/// The sender of a packet: the device a marked packet belongs to (every
/// detector marks only packets its culprit sent). From the flow record and
/// the packet's direction; for ARP the sender protocol address.
pub fn sender(e: &crate::Event, rec: Option<&crate::FlowRecord>) -> Option<([u8; 16], bool)> {
    if e.kind == crate::event::kind::ARP {
        let s = &e.sample;
        return Some((ip16([s[0], s[1], s[2], s[3]]), false));
    }
    let r = rec?;
    Some(if e.is_outbound() {
        (r.local_ip, r.v6)
    } else {
        (r.remote_ip, r.v6)
    })
}

/// Severity and "new occurrence" of a note without decoding the rest.
pub fn peek(text: &str) -> Option<(Severity, bool)> {
    let (head, _) = mk::trailer(text).next()?;
    let mut h = head.split('|');
    if h.next()? != "v1" {
        return None;
    }
    let sev = Severity::from_letter(h.next()?)?;
    Some((sev, h.next()? == "n"))
}

// ---------------------------------------------------------------- tables

#[derive(Clone, Copy, Default)]
struct ScanSlot {
    used: bool,
    ip: [u8; 16],
    v6: bool,
    last_ns: u64,
    probes: [(u64, u16); PROBES],
    n: usize,
    pos: usize,
    /// Marking probes until this time (0 = not a scanner).
    alarm_until: u64,
}

#[derive(Clone, Copy, Default)]
struct MacSlot {
    mac: [u8; 6],
    last_ns: u64,
    /// Seen in this capture (else only listed or remembered).
    seen: bool,
    first_ns: u64,
    /// Source (interface) it was last seen on.
    source: u8,
    /// Last IPv4 address this MAC claimed in ARP (0 = none).
    ip: [u8; 4],
}

#[derive(Clone, Copy, Default)]
struct Candidate {
    mac: [u8; 6],
    first_ns: u64,
    ip: [u8; 16],
    v6: bool,
    has_ip: bool,
}

#[derive(Clone, Copy, Default)]
struct ArpSlot {
    ip: [u8; 4],
    mac: [u8; 6],
    used: bool,
    /// Spoof alarm: (claiming MAC, until).
    alarm: Option<([u8; 6], u64)>,
}

#[derive(Clone, Copy, Default)]
struct DhcpServer {
    ip: [u8; 4],
    router: Option<[u8; 4]>,
    dns: Option<[u8; 4]>,
}

#[derive(Clone, Copy, Default)]
struct Router6 {
    ip: [u8; 16],
    mac: [u8; 6],
    /// First /64 prefix it announced.
    prefix: Option<[u8; 8]>,
    rdnss: Option<[u8; 16]>,
}

#[derive(Clone, Copy, Default)]
struct NameOwner {
    hash: u32,
    ip: [u8; 16],
    v6: bool,
    /// The owner's MAC (a renumbered device keeps its names).
    mac: [u8; 6],
    name: Option<Name>,
}

impl NameOwner {
    fn is(&self, ip: &[u8; 16], v6: bool, mac: &[u8; 6]) -> bool {
        (&self.ip == ip && self.v6 == v6) || (self.mac != [0; 6] && &self.mac == mac)
    }
}

#[derive(Clone, Copy)]
struct Responder {
    used: bool,
    ip: [u8; 16],
    v6: bool,
    window_ns: u64,
    names: [u32; RESPONDER_NAMES],
    n: usize,
    last_ns: u64,
    alarm_until: u64,
}

impl Default for Responder {
    fn default() -> Self {
        Responder {
            used: false,
            ip: [0; 16],
            v6: false,
            window_ns: 0,
            names: [0; RESPONDER_NAMES],
            n: 0,
            last_ns: 0,
            alarm_until: 0,
        }
    }
}

/// Per-target rate (SYN flood, RST storm).
#[derive(Clone, Copy, Default)]
struct RateSlot {
    used: bool,
    ip: [u8; 16],
    v6: bool,
    last_ns: u64,
    second: u64,
    count: u32,
    done: u32,
    /// Baseline: average per second (updated while not alarmed).
    base: f32,
    peak: u32,
    alarm_until: u64,
    sources: u32,
    src_bits: [u64; 4],
}

#[derive(Clone, Copy, Default)]
struct DnsDevice {
    used: bool,
    ip: [u8; 16],
    v6: bool,
    last_ns: u64,
    alarm_until: u64,
    resolvers: [([u8; 16], bool); 3],
    n: usize,
}

/// A device seen in this capture, for the known-devices state file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SeenDevice {
    pub mac: [u8; 6],
    /// Source id of the interface it was last seen on.
    pub source: u8,
    pub first_ns: u64,
    pub last_ns: u64,
    /// OUI vendor, "randomized MAC", or empty.
    pub vendor: String,
    /// Names it announced (DHCP host name, mDNS, NetBIOS).
    pub names: Vec<String>,
}

pub struct Watch {
    cfg: WatchConfig,
    on: [bool; Detector::COUNT],
    /// Source id of the packet being checked.
    source: u8,
    /// The packet's source address is on the link (rc8).
    src_on_link: bool,
    /// The capture's on-link networks are known (rc9). Before (warm-up of
    /// a mirror port or a replay) no source address of an IP packet is
    /// judged: new devices, returns and foreign DNS wait.
    link_known: bool,
    first_ns: Option<u64>,
    pub stats: WatchStats,
    notes: Vec<Note>,
    incidents: Box<[Incident]>,
    next_id: u32,
    next_flush_ns: u64,
    // port scan
    scans: Box<[ScanSlot]>,
    // devices
    macs: Box<[MacSlot]>,
    mac_count: usize,
    candidates: Box<[Candidate]>,
    cand_pos: usize,
    // MAC flood
    flood_second: u64,
    flood_count: u32,
    flood_base: f32,
    flood_until: u64,
    flood_peak: u32,
    flood_samples: [[u8; 6]; 3],
    // ARP
    arp: Box<[ArpSlot]>,
    arp_count: usize,
    gw_mac: Option<[u8; 6]>,
    gw_vote: ([u8; 6], u32),
    /// Recent requests: (asked address, asker MAC, time).
    arp_asks: [([u8; 4], [u8; 6], u64); ARP_ASKS],
    arp_ask_pos: usize,
    // DHCP
    servers: [Option<DhcpServer>; SERVERS],
    // IPv6 RA
    routers: [Option<Router6>; ROUTERS],
    // names
    owners: Box<[NameOwner]>,
    responders: Box<[Responder]>,
    // floods
    syn: Box<[RateSlot]>,
    rst: Box<[RateSlot]>,
    pending: Box<[u64]>,
    // DNS
    resolvers: [Option<([u8; 16], bool)>; RESOLVERS],
    dns_devices: Box<[DnsDevice]>,
    tunnels: tunnel::Tunnels,
    // logins in plain text
    logins: login::Logins,
    /// The current packet, already read by [`Watch::inspect_login`].
    login_seen: Option<login::Seen>,
    /// Logins reported so far (key, last time): each only once.
    login_known: Box<[(u64, u64)]>,
}

fn fnv(bytes: &[u8]) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for &b in bytes {
        h ^= b as u64;
        h = h.wrapping_mul(0x0100_0000_01b3);
    }
    h
}

fn key_of(tag: u8, a: &[u8], b: &[u8]) -> u64 {
    let mut buf = [0u8; 40];
    buf[0] = tag;
    let la = a.len().min(19);
    buf[1..1 + la].copy_from_slice(&a[..la]);
    let lb = b.len().min(20);
    buf[20..20 + lb].copy_from_slice(&b[..lb]);
    fnv(&buf)
}

/// VRRP (IPv4 / IPv6, also used by CARP), HSRP v1 / v2 virtual MACs.
pub fn virtual_router_mac(m: &[u8; 6]) -> bool {
    matches!(m, [0x00, 0x00, 0x5e, 0x00, 0x01 | 0x02, _])
        || matches!(m, [0x00, 0x00, 0x0c, 0x07, 0xac, _])
        || (m[..4] == [0x00, 0x00, 0x0c, 0x9f] && m[4] & 0xf0 == 0xf0)
}

fn private4(ip: &[u8]) -> bool {
    ip[0] == 10
        || (ip[0] == 172 && (16..32).contains(&ip[1]))
        || (ip[0] == 192 && ip[1] == 168)
        || (ip[0] == 169 && ip[1] == 254)
        || (ip[0] == 100 && (64..128).contains(&ip[1]))
}

/// A local device address (private IPv4, IPv6 ULA or link-local).
fn local_addr(ip: &[u8; 16], v6: bool) -> bool {
    if v6 {
        (ip[0] & 0xfe) == 0xfc || (ip[0] == 0xfe && ip[1] & 0xc0 == 0x80)
    } else {
        private4(&ip[..4])
    }
}

impl Default for Watch {
    fn default() -> Self {
        Watch::new(WatchConfig::default())
    }
}

impl Watch {
    /// A LAN address: inside `[capture] local_nets` when they are given,
    /// else private / ULA / link-local.
    fn lan(&self, ip: &[u8; 16], v6: bool) -> bool {
        let nets = &self.cfg.capture.local_nets;
        if nets.is_empty() {
            return local_addr(ip, v6);
        }
        let link = if v6 {
            ip[0] == 0xfe && ip[1] & 0xc0 == 0x80
        } else {
            ip[0] == 169 && ip[1] == 254
        };
        link || nets.iter().any(|c| c.contains(ip, v6))
    }

    pub fn new(mut cfg: WatchConfig) -> Watch {
        // `--gateway` with an IPv4 address is the Watcher's gateway too.
        if cfg.gateway.is_none() {
            cfg.gateway = cfg.capture.gateways.iter().find_map(|g| match g {
                crate::netmodel::GatewaySpec::Ip(std::net::IpAddr::V4(a)) => Some(a.octets()),
                _ => None,
            });
        }
        let mut on = [true; Detector::COUNT];
        for d in Detector::ALL {
            on[d.index()] = !cfg.disabled.contains(&d);
        }
        on[Detector::Return.index()] &= cfg.ret.enabled;
        let mut w = Watch {
            on,
            source: 0,
            src_on_link: true,
            link_known: true,
            first_ns: None,
            stats: WatchStats::default(),
            notes: Vec::with_capacity(16),
            incidents: vec![Incident::default(); INCIDENTS].into_boxed_slice(),
            next_id: 1,
            next_flush_ns: 0,
            scans: vec![ScanSlot::default(); SCAN_SLOTS].into_boxed_slice(),
            macs: vec![MacSlot::default(); MAC_SLOTS].into_boxed_slice(),
            mac_count: 0,
            candidates: vec![Candidate::default(); CANDIDATES].into_boxed_slice(),
            cand_pos: 0,
            flood_second: 0,
            flood_count: 0,
            flood_base: 0.0,
            flood_until: 0,
            flood_peak: 0,
            flood_samples: [[0; 6]; 3],
            arp: vec![ArpSlot::default(); ARP_SLOTS].into_boxed_slice(),
            arp_count: 0,
            gw_mac: None,
            gw_vote: ([0; 6], 0),
            arp_asks: [([0; 4], [0; 6], 0); ARP_ASKS],
            arp_ask_pos: 0,
            servers: [None; SERVERS],
            routers: [None; ROUTERS],
            owners: vec![NameOwner::default(); NAME_SLOTS].into_boxed_slice(),
            responders: vec![Responder::default(); RESPONDERS].into_boxed_slice(),
            syn: vec![RateSlot::default(); RATE_SLOTS].into_boxed_slice(),
            rst: vec![RateSlot::default(); RATE_SLOTS].into_boxed_slice(),
            pending: vec![0u64; PENDING].into_boxed_slice(),
            resolvers: [None; RESOLVERS],
            dns_devices: vec![DnsDevice::default(); DNS_DEVICES].into_boxed_slice(),
            tunnels: tunnel::Tunnels::default(),
            logins: login::Logins::default(),
            login_seen: None,
            login_known: vec![(0, 0); LOGINS].into_boxed_slice(),
            cfg,
        };
        let listed: Vec<[u8; 6]> = w
            .cfg
            .known_macs
            .iter()
            .chain(&w.cfg.remembered)
            .copied()
            .collect();
        for m in listed {
            w.remember_mac(&m);
        }
        for s in w.cfg.dhcp_servers.clone() {
            w.trust_server(s);
        }
        for r in w.cfg.ipv6_routers.clone() {
            w.trust_router(r, [0; 6]);
        }
        for (ip, v6) in w.cfg.resolvers.clone() {
            w.trust_resolver(ip, v6);
        }
        w
    }

    pub fn config(&self) -> &WatchConfig {
        &self.cfg
    }

    /// Notes produced since the last call (new occurrences and updates).
    pub fn drain_notes(&mut self) -> std::vec::Drain<'_, Note> {
        self.notes.drain(..)
    }

    fn on(&self, d: Detector) -> bool {
        self.on[d.index()] && !switches::is_off(d)
    }

    fn learning(&self, ts: u64) -> bool {
        ts.saturating_sub(self.first_ns.unwrap_or(ts)) < self.cfg.learn_ns
    }

    /// Look at one parsed packet that came from source `source`.
    /// The next packet's source address is on the capture's link (rc8);
    /// otherwise it came through a router and is not bound to the source
    /// MAC (new devices, returns, foreign DNS). Default: on the link.
    pub fn set_src_on_link(&mut self, on: bool) {
        self.src_on_link = on;
    }

    /// Whether the on-link networks are known yet (rc9; default: known).
    /// While they are not, IP packets are not judged by address: the
    /// device detectors skip them (MACs are still learned in the learning
    /// period and a known device's return waits for a judged packet).
    pub fn set_link_known(&mut self, known: bool) {
        self.link_known = known;
    }

    /// The source address of this packet cannot be judged yet (warm-up).
    fn warming(&self, p: &Packet<'_>) -> bool {
        !self.link_known && p.l3 != L3::Arp
    }

    pub fn check_from(&mut self, p: &Packet<'_>, ts: u64, source: u8) -> Verdict {
        self.source = source;
        self.check(p, ts)
    }

    /// Devices seen in this capture (for the known-devices state file;
    /// linear over the tables, call it rarely).
    pub fn seen_devices(&self) -> Vec<SeenDevice> {
        let mut out: Vec<SeenDevice> = self
            .macs
            .iter()
            .filter(|s| s.seen && s.mac != [0; 6])
            .map(|s| SeenDevice {
                mac: s.mac,
                source: s.source,
                first_ns: s.first_ns,
                last_ns: s.last_ns,
                vendor: crate::oui::describe(&s.mac).unwrap_or("").to_string(),
                names: Vec::new(),
            })
            .collect();
        out.sort_by_key(|d| d.mac);
        for o in self.owners.iter() {
            let Some(name) = o.name.filter(|_| o.hash != 0 && o.mac != [0; 6]) else {
                continue;
            };
            if let Ok(i) = out.binary_search_by_key(&o.mac, |d| d.mac) {
                let n = name.as_str().to_string();
                if !out[i].names.contains(&n) {
                    out[i].names.push(n);
                }
            }
        }
        for d in &mut out {
            d.names.sort();
        }
        out
    }

    /// Reads the packet for a login in plain text, before anything else
    /// may show its bytes; [`Watch::check`] of the same packet uses the
    /// result (and does this itself when it was not done).
    #[inline]
    pub fn inspect_login(&mut self, p: &Packet<'_>, ts: u64) -> login::Seen {
        let s = self.logins.inspect(p, ts);
        self.login_seen = Some(s);
        s
    }

    /// Look at one parsed packet.
    pub fn check(&mut self, p: &Packet<'_>, ts: u64) -> Verdict {
        self.first_ns.get_or_insert(ts);
        let mut v = Verdict::default();
        let seen = match self.login_seen.take() {
            Some(s) => s,
            None => self.logins.inspect(p, ts),
        };
        if let Some(proto) = seen.login
            && self.on(Detector::CleartextLogin)
        {
            self.cleartext_login(p, ts, proto);
            v.mark = true;
        }
        if p.has_eth {
            self.devices(p, ts, &mut v);
        }
        match p.l3 {
            L3::Arp => {
                if self.on(Detector::ArpSpoof) {
                    self.arp_spoof(p, ts, &mut v);
                }
            }
            L3::Ipv4 | L3::Ipv6 => self.ip(p, ts, &mut v),
            _ => {}
        }
        if v.mark {
            self.stats.marked += 1;
        }
        if ts >= self.next_flush_ns {
            self.flush(ts);
        }
        v
    }

    fn ip(&mut self, p: &Packet<'_>, ts: u64, v: &mut Verdict) {
        let v6 = p.l3 == L3::Ipv6;
        if !v6 && p.has_eth && self.cfg.gateway.is_none() {
            self.vote_gateway(p);
        }
        match p.l4 {
            L4::Tcp => {
                // A probe of a running scan belongs to the scan, not to a
                // flood.
                let scanning = self.on(Detector::PortScan) && self.port_scan(p, ts, v);
                if self.on(Detector::SynFlood) && !scanning {
                    self.syn_flood(p, ts, v);
                }
                if self.on(Detector::RstStorm) && p.tcp_flags & tcpflag::RST != 0 {
                    self.rst_storm(p, ts, v);
                }
                if p.dport == 53 && self.on(Detector::ForeignDns) {
                    self.foreign_dns(p, ts, v6);
                }
                if (p.dport == 53 || p.sport == 53) && p.payload.len() > 2 {
                    self.dns_tunnel(p, &p.payload[2..], ts, v);
                }
            }
            L4::Udp => {
                match (p.sport, p.dport) {
                    (67, 68) if !v6 => self.dhcp_server(p, ts, v),
                    (68, 67) if !v6 => self.dhcp_client(p),
                    (5355, _) | (5353, _) => self.names(p, ts, v),
                    (137, _) | (_, 137) => {
                        if p.payload.get(2).is_some_and(|b| b & 0x80 != 0) {
                            self.names(p, ts, v)
                        } else {
                            self.nbns_register(p)
                        }
                    }
                    _ => {}
                }
                if p.dport == 53 && !p.ip_mcast && self.on(Detector::ForeignDns) {
                    self.foreign_dns(p, ts, v6);
                }
                if (p.dport == 53 || p.sport == 53) && !p.ip_mcast {
                    self.dns_tunnel(p, p.payload, ts, v);
                }
            }
            L4::Icmpv6 if p.icmp_type == 134 && p.icmp_code == 0 => self.router_adv(p, ts, v),
            _ => {}
        }
    }

    // ------------------------------------------------------------ incidents

    fn find(&self, det: Detector, key: u64) -> Option<usize> {
        self.incidents
            .iter()
            .position(|i| i.used && i.det == det && i.key == key)
    }

    /// A new occurrence of an incident starts (or the first one).
    #[allow(clippy::too_many_arguments)]
    fn start(
        &mut self,
        det: Detector,
        key: u64,
        ts: u64,
        sev: Severity,
        rule: &'static str,
        summary: String,
        fields: &[Field],
    ) {
        let i = match self.find(det, key) {
            Some(i) => i,
            None => {
                // An unused slot, else the one quiet the longest.
                let i = self
                    .incidents
                    .iter()
                    .enumerate()
                    .min_by_key(|(_, x)| {
                        if x.used {
                            x.last_ns.saturating_add(1)
                        } else {
                            0
                        }
                    })
                    .map_or(0, |(i, _)| i);
                self.incidents[i] = Incident {
                    used: true,
                    id: self.next_id,
                    det,
                    key,
                    first_ns: ts,
                    ..Incident::default()
                };
                self.next_id += 1;
                i
            }
        };
        let inc = &mut self.incidents[i];
        inc.sev = sev;
        inc.rule = rule;
        inc.summary = summary;
        inc.occurrences += 1;
        inc.packets += 1;
        inc.last_ns = ts;
        inc.fields = [NO_FIELD; FIELDS];
        for (slot, fl) in inc.fields.iter_mut().zip(fields) {
            *slot = *fl;
        }
        inc.emitted_ns = ts;
        inc.dirty = false;
        self.stats.occurrences[det.index()] += 1;
        let note = inc.note(true);
        self.notes.push(note);
    }

    /// One more packet of a running occurrence.
    fn bump(&mut self, det: Detector, key: u64, ts: u64) {
        if let Some(i) = self.find(det, key) {
            let inc = &mut self.incidents[i];
            inc.packets += 1;
            inc.last_ns = ts;
            inc.dirty = true;
        }
    }

    /// Replace one evidence value of a running incident.
    fn set_field(&mut self, det: Detector, key: u64, fl: Field) {
        if let Some(i) = self.find(det, key) {
            let inc = &mut self.incidents[i];
            if let Some(s) = inc.fields.iter_mut().find(|x| x.key == fl.key) {
                if s.val != fl.val {
                    s.val = fl.val;
                    inc.dirty = true;
                }
            } else if let Some(s) = inc.fields.iter_mut().find(|x| x.key.is_empty()) {
                *s = fl;
                inc.dirty = true;
            }
        }
    }

    /// Add a value to a list-like field (several fields with one key).
    fn add_field(&mut self, det: Detector, key: u64, fl: Field) {
        if let Some(i) = self.find(det, key) {
            let inc = &mut self.incidents[i];
            if inc.fields.contains(&fl) {
                return;
            }
            if let Some(s) = inc.fields.iter_mut().find(|x| x.key.is_empty()) {
                *s = fl;
                inc.dirty = true;
            }
        }
    }

    /// Updates of changed incidents, at most every [`UPDATE_NS`] each.
    pub fn flush(&mut self, ts: u64) {
        self.next_flush_ns = ts.saturating_add(S);
        for i in 0..INCIDENTS {
            let inc = &mut self.incidents[i];
            if inc.used && inc.dirty && ts.saturating_sub(inc.emitted_ns) >= UPDATE_NS {
                inc.dirty = false;
                inc.emitted_ns = ts;
                let n = inc.note(false);
                self.notes.push(n);
            }
        }
    }

    /// The source ended: the last counters of every changed incident.
    pub fn finish(&mut self) {
        for inc in self.incidents.iter_mut().filter(|i| i.used && i.dirty) {
            inc.dirty = false;
            self.notes.push(inc.note(false));
        }
    }

    // ------------------------------------------------------------ devices

    fn mac_slot(&self, mac: &[u8; 6]) -> Result<usize, Option<usize>> {
        let mask = MAC_SLOTS - 1;
        let mut i = fnv(mac) as usize & mask;
        for _ in 0..MAC_SLOTS {
            let s = &self.macs[i];
            if &s.mac == mac {
                return Ok(i);
            }
            if s.mac == [0; 6] {
                return Err(Some(i));
            }
            i = (i + 1) & mask;
        }
        Err(None)
    }

    /// A known device that was seen now.
    fn touch(&mut self, i: usize, ts: u64) {
        let s = &mut self.macs[i];
        if !s.seen {
            s.seen = true;
            s.first_ns = ts;
        }
        s.last_ns = ts;
        s.source = self.source;
    }

    /// A listed or remembered device: known, but not seen yet.
    fn remember_mac(&mut self, mac: &[u8; 6]) {
        if self.mac_slot(mac).is_err() {
            self.insert_mac(mac, 0, false);
        }
    }

    fn learn_mac(&mut self, mac: &[u8; 6], ts: u64) -> bool {
        match self.mac_slot(mac) {
            Ok(i) => {
                self.touch(i, ts);
                true
            }
            Err(_) => self.insert_mac(mac, ts, true),
        }
    }

    fn insert_mac(&mut self, mac: &[u8; 6], ts: u64, seen: bool) -> bool {
        match self.mac_slot(mac) {
            Ok(_) => true,
            // Keep a quarter free so probing stays short.
            Err(Some(i)) if self.mac_count < MAC_SLOTS * 3 / 4 => {
                self.macs[i] = MacSlot {
                    mac: *mac,
                    last_ns: ts,
                    seen,
                    first_ns: ts,
                    source: self.source,
                    ip: [0; 4],
                };
                self.mac_count += 1;
                true
            }
            Err(_) => {
                self.stats.mac_table_full += 1;
                false
            }
        }
    }

    fn mac_last_seen(&self, mac: &[u8; 6]) -> Option<&MacSlot> {
        self.mac_slot(mac).ok().map(|i| &self.macs[i])
    }

    /// The source address of a frame when it belongs to the source MAC:
    /// ARP, or an IP packet from an on-link address (rc8).
    fn src_ip(&self, p: &Packet<'_>) -> Option<([u8; 16], bool)> {
        if p.l3 != L3::Arp && !self.src_on_link {
            return None;
        }
        match p.l3 {
            L3::Arp if p.arp.sender_ip != [0; 4] => Some((ip16(p.arp.sender_ip), false)),
            L3::Ipv4 if p.src_ip[..4] != [0; 4] => Some((p.src_ip, false)),
            L3::Ipv6 if p.src_ip != [0; 16] => Some((p.src_ip, true)),
            _ => None,
        }
    }

    /// New devices and MAC floods: every frame's source MAC.
    fn devices(&mut self, p: &Packet<'_>, ts: u64, v: &mut Verdict) {
        let mac = p.src_mac;
        if mac == [0; 6] || crate::oui::group(&mac) {
            return;
        }
        let warming = self.warming(p);
        if let Ok(i) = self.mac_slot(&mac) {
            // Warm-up: a return is decided by the first judged packet, so
            // a device due to return is not marked as seen before it.
            if warming && self.on(Detector::Return) && self.due_return(i, ts) {
                return;
            }
            if self.on(Detector::Return) && !warming {
                self.returned(i, p, ts);
            }
            self.touch(i, ts);
            return;
        }
        if self.learning(ts) {
            self.learn_mac(&mac, ts);
            return;
        }
        if warming {
            // No candidate from a packet whose address cannot be judged.
            return;
        }
        // A candidate seen before: now a device.
        if let Some(c) = self.candidates.iter().position(|c| c.mac == mac) {
            let c = std::mem::take(&mut self.candidates[c]);
            if !self.learn_mac(&mac, ts) || !self.on(Detector::NewDevice) {
                return;
            }
            let ip = self.src_ip(p).or(c.has_ip.then_some((c.ip, c.v6)));
            let mut fields = vec![f("mac", Val::Mac(mac))];
            let mut summary = format!("{} {}", mk::word("new-unknown-mac"), mac_vendor(&mac));
            if let Some((ip, v6)) = ip {
                fields.push(fip("ip", &ip, v6));
                summary.push_str(&format!(" · {}", mk::ip(&ip_text(&ip, v6))));
            }
            self.start(
                Detector::NewDevice,
                fnv(&mac),
                c.first_ns,
                Severity::Warn,
                "new-device",
                summary,
                &fields,
            );
            // Both frames belong to it.
            self.bump(Detector::NewDevice, fnv(&mac), ts);
            v.mark = true;
            return;
        }
        // First sighting: a candidate, and one more new MAC this second.
        let (ip, v6, has_ip) = match self.src_ip(p) {
            Some((ip, v6)) => (ip, v6, true),
            None => ([0; 16], false, false),
        };
        self.candidates[self.cand_pos] = Candidate {
            mac,
            first_ns: ts,
            ip,
            v6,
            has_ip,
        };
        self.cand_pos = (self.cand_pos + 1) % CANDIDATES;
        if self.on(Detector::MacFlood) {
            self.mac_flood(mac, ts, v);
        }
    }

    /// A known device sends again: absent (no frame from its MAC while
    /// capturing) longer than `[watch.return] absent_after`? A device not
    /// seen yet in this capture counts as absent since the capture began.
    /// The device in slot `i` would count as returning now.
    fn due_return(&self, i: usize, ts: u64) -> bool {
        let s = self.macs[i];
        let since = if s.seen {
            s.last_ns
        } else {
            self.first_ns.unwrap_or(ts)
        };
        ts.saturating_sub(since) > self.cfg.ret.absent_ns && self.return_watched(&s.mac)
    }

    fn returned(&mut self, i: usize, p: &Packet<'_>, ts: u64) {
        let s = self.macs[i];
        let since = if s.seen {
            s.last_ns
        } else {
            self.first_ns.unwrap_or(ts)
        };
        let away = ts.saturating_sub(since);
        if !self.due_return(i, ts) {
            return;
        }
        let mac = s.mac;
        let announced = self.announced_name(&mac);
        let dev = if let Some(n) = crate::devnames::get(&mac) {
            mk::host(&n)
        } else if let Some(n) = announced {
            mk::name(n.as_str())
        } else if let Some(v) = vendor_markup(&mac) {
            v
        } else {
            mk::mac(&mac_text(&mac))
        };
        let away_s = away / S;
        let summary = format!("{dev} {} {}", mk::word("back-after"), duration_text(away_s));
        let mut fields = vec![f("device-mac", Val::Mac(mac))];
        if let Some((ip, v6)) = self.src_ip(p) {
            fields.push(fip("ip", &ip, v6));
        }
        if let Some(n) = announced {
            fields.push(f("name", Val::Name(n)));
        }
        fields.push(f("away", Val::Secs(away_s)));
        self.start(
            Detector::Return,
            key_of(b'R', &mac, &[]),
            ts,
            Severity::Notice,
            "device-returned",
            summary,
            &fields,
        );
    }

    /// A name the device announced (DHCP host name, mDNS, NetBIOS).
    fn announced_name(&self, mac: &[u8; 6]) -> Option<Name> {
        self.owners
            .iter()
            .filter(|o| o.hash != 0 && &o.mac == mac)
            .find_map(|o| o.name)
    }

    /// `[watch.return] watch`: empty = every known device; else the MAC or
    /// one of its names (user name, announced names) must be listed.
    fn return_watched(&self, mac: &[u8; 6]) -> bool {
        let r = &self.cfg.ret;
        if r.quiet_macs.contains(mac) {
            return false;
        }
        if r.watch_macs.is_empty() && r.watch_names.is_empty() {
            return true;
        }
        if r.watch_macs.contains(mac) {
            return true;
        }
        let user = crate::devnames::get(mac);
        let mut names = self
            .owners
            .iter()
            .filter(|o| o.hash != 0 && &o.mac == mac)
            .filter_map(|o| o.name.map(|n| n.as_str().to_string()))
            .chain(user);
        names.any(|n| {
            r.watch_names
                .iter()
                .any(|w| crate::devnames::same_name(w, &n))
        })
    }

    fn mac_flood(&mut self, mac: [u8; 6], ts: u64, v: &mut Verdict) {
        let first = self.first_ns.unwrap_or(ts);
        if ts.saturating_sub(first) < WARMUP_NS {
            return;
        }
        let sec = ts / S;
        if sec != self.flood_second {
            if ts >= self.flood_until {
                // Seconds without a new MAC count as zero.
                let gap = sec.saturating_sub(self.flood_second).min(600) as i32;
                self.flood_base *= 0.95f32.powi(gap - 1);
                self.flood_base = self.flood_base * 0.95 + self.flood_count as f32 * 0.05;
            }
            self.flood_second = sec;
            self.flood_count = 0;
        }
        self.flood_count += 1;
        let key = 0x4d46;
        if ts < self.flood_until {
            self.flood_until = ts.saturating_add(FLOOD_HOLD_NS);
            if self.flood_count > self.flood_peak {
                self.flood_peak = self.flood_count;
                self.set_field(
                    Detector::MacFlood,
                    key,
                    f("peak-rate", Val::Rate(self.flood_peak as u64)),
                );
            }
            self.bump(Detector::MacFlood, key, ts);
            v.mark = true;
            return;
        }
        let k = (self.flood_count as usize).min(3);
        if k > 0 {
            self.flood_samples[k - 1] = mac;
        }
        let limit = (self.cfg.mac_flood_rate as f32).max(self.flood_base * self.cfg.flood_factor);
        if self.flood_count as f32 >= limit {
            self.flood_until = ts.saturating_add(FLOOD_HOLD_NS);
            self.flood_peak = self.flood_count;
            let mut fields = vec![
                f("peak-rate", Val::Rate(self.flood_count as u64)),
                f("baseline", Val::Rate(self.flood_base.round() as u64)),
            ];
            for m in self.flood_samples {
                if m != [0; 6] {
                    fields.push(f("sample-mac", Val::Mac(m)));
                }
            }
            let summary = format!(
                "{} · {}/s",
                mk::word(Detector::MacFlood.word()),
                self.flood_count
            );
            self.start(
                Detector::MacFlood,
                key,
                ts,
                Severity::Alert,
                "mac-flood",
                summary,
                &fields,
            );
            v.mark = true;
        }
    }

    // ------------------------------------------------------------ ARP

    /// Gateway learning: the MAC that brings in traffic from public
    /// addresses to private ones (the router), once it is stable.
    fn vote_gateway(&mut self, p: &Packet<'_>) {
        let (src, dst) = (p.src_ip, p.dst_ip);
        if self.gw_mac.is_some() || self.lan(&src, false) || !self.lan(&dst, false) {
            return;
        }
        if p.src_ip[0] >= 224 || crate::oui::group(&p.src_mac) {
            return;
        }
        if self.gw_vote.0 == p.src_mac {
            self.gw_vote.1 += 1;
            if self.gw_vote.1 >= 20 {
                self.gw_mac = Some(p.src_mac);
            }
        } else {
            self.gw_vote = (p.src_mac, 1);
        }
    }

    fn is_gateway(&self, ip: [u8; 4], bound: &[u8; 6]) -> bool {
        if let Some(g) = self.cfg.gateway {
            return g == ip;
        }
        if self.servers.iter().flatten().any(|s| s.router == Some(ip)) {
            return true;
        }
        self.gw_mac == Some(*bound)
    }

    fn arp_slot(&self, ip: [u8; 4]) -> Result<usize, Option<usize>> {
        let mask = ARP_SLOTS - 1;
        let mut i = fnv(&ip) as usize & mask;
        for _ in 0..ARP_SLOTS {
            let s = &self.arp[i];
            if s.used && s.ip == ip {
                return Ok(i);
            }
            if !s.used {
                return Err(Some(i));
            }
            i = (i + 1) & mask;
        }
        Err(None)
    }

    fn arp_spoof(&mut self, p: &Packet<'_>, ts: u64, v: &mut Verdict) {
        let a = p.arp;
        let mac = a.sender_mac;
        // An ARP probe (RFC 5227) claims nothing.
        if a.sender_ip == [0; 4] || mac == [0; 6] || crate::oui::group(&mac) {
            return;
        }
        let ip = a.sender_ip;
        let gratuitous = a.sender_ip == a.target_ip;
        let solicited = a.op == 2
            && self.arp_asks.iter().any(|&(q, asker, t)| {
                q == ip && asker == a.target_mac && ts.saturating_sub(t) < ARP_ASK_NS
            });
        if a.op == 1 && !gratuitous {
            self.arp_asks[self.arp_ask_pos] = (a.target_ip, mac, ts);
            self.arp_ask_pos = (self.arp_ask_pos + 1) % ARP_ASKS;
        }
        if let Ok(m) = self.mac_slot(&mac) {
            self.macs[m].ip = ip;
        }
        let i = match self.arp_slot(ip) {
            Ok(i) => i,
            Err(Some(i)) if self.arp_count < ARP_SLOTS * 3 / 4 => {
                self.arp[i] = ArpSlot {
                    ip,
                    mac,
                    used: true,
                    alarm: None,
                };
                self.arp_count += 1;
                return;
            }
            Err(_) => return,
        };
        let bound = self.arp[i].mac;
        if bound == mac {
            return;
        }
        let key = key_of(1, &ip, &mac);
        if let Some((m, until)) = self.arp[i].alarm
            && m == mac
            && ts < until
        {
            self.arp[i].alarm = Some((mac, ts.saturating_add(ARP_HOLD_NS)));
            self.bump(Detector::ArpSpoof, key, ts);
            v.mark = true;
            return;
        }
        // Benign hand-overs: virtual router MACs, the old MAC quiet for
        // long (boot announcement, a lease that moved) or moved on to
        // another address.
        let old = self.mac_last_seen(&bound).copied();
        let quiet = old.is_none_or(|o| ts.saturating_sub(o.last_ns) > self.cfg.arp_quiet_ns);
        let moved = old.is_some_and(|o| o.ip != [0; 4] && o.ip != ip);
        if virtual_router_mac(&bound) || virtual_router_mac(&mac) || quiet || moved {
            self.arp[i].mac = mac;
            self.arp[i].alarm = None;
            return;
        }
        let gateway = self.is_gateway(ip, &bound);
        self.arp[i].alarm = Some((mac, ts.saturating_add(ARP_HOLD_NS)));
        let (sev, rule) = if gateway {
            (Severity::Alert, "arp-gateway")
        } else {
            (Severity::Warn, "arp-conflict")
        };
        let mut fields = vec![
            fip4("claimed-ip", ip),
            f("claiming-mac", Val::Mac(mac)),
            f("owner-mac", Val::Mac(bound)),
        ];
        if a.target_mac != [0; 6] && a.target_mac != [0xff; 6] {
            fields.push(f("victim-mac", Val::Mac(a.target_mac)));
        }
        fields.push(f(
            "arp-message",
            Val::Word(match (a.op, solicited, gratuitous) {
                (2, true, _) => "arp-reply",
                (2, false, _) => "arp-unsolicited-reply",
                (_, _, true) => "arp-gratuitous",
                _ => "arp-request",
            }),
        ));
        let summary = format!(
            "{} {} {} {}",
            mk::word(Detector::ArpSpoof.word()),
            mk::ip(&ip_text(&ip16(ip), false)),
            mk::word(if gateway { "gateway-is-now" } else { "is-now" }),
            mac_vendor(&mac)
        );
        self.start(Detector::ArpSpoof, key, ts, sev, rule, summary, &fields);
        v.mark = true;
    }

    // ------------------------------------------------------------ DHCP

    fn trust_server(&mut self, ip: [u8; 4]) -> usize {
        if let Some(i) = self
            .servers
            .iter()
            .position(|s| s.is_some_and(|s| s.ip == ip))
        {
            return i;
        }
        let i = self
            .servers
            .iter()
            .position(|s| s.is_none())
            .unwrap_or(SERVERS - 1);
        self.servers[i] = Some(DhcpServer {
            ip,
            router: None,
            dns: None,
        });
        i
    }

    fn dhcp_options(d: &[u8]) -> Option<DhcpMsg> {
        if d.len() < 240 || d[236..240] != [0x63, 0x82, 0x53, 0x63] {
            return None;
        }
        let mut m = DhcpMsg {
            op: d[0],
            yiaddr: [d[16], d[17], d[18], d[19]],
            chaddr: [d[28], d[29], d[30], d[31], d[32], d[33]],
            ..DhcpMsg::default()
        };
        let mut o = 240;
        while o < d.len() {
            let t = d[o];
            if t == 255 {
                break;
            }
            if t == 0 {
                o += 1;
                continue;
            }
            let l = *d.get(o + 1)? as usize;
            let v = d.get(o + 2..o + 2 + l)?;
            match t {
                53 if l >= 1 => m.msg_type = v[0],
                54 if l >= 4 => m.server = Some([v[0], v[1], v[2], v[3]]),
                3 if l >= 4 => m.router = Some([v[0], v[1], v[2], v[3]]),
                6 if l >= 4 => m.dns = Some([v[0], v[1], v[2], v[3]]),
                12 if l >= 1 => m.hostname = Some(Name::from_bytes(v)),
                50 if l >= 4 => m.requested = Some([v[0], v[1], v[2], v[3]]),
                _ => {}
            }
            o += 2 + l;
        }
        Some(m)
    }

    fn dhcp_server(&mut self, p: &Packet<'_>, ts: u64, v: &mut Verdict) {
        let Some(m) = Self::dhcp_options(p.payload) else {
            return;
        };
        if m.op != 2 || !matches!(m.msg_type, 2 | 5) {
            return;
        }
        let mut src = [0u8; 4];
        src.copy_from_slice(&p.src_ip[..4]);
        let server = m.server.unwrap_or(src);
        let learning = self.learning(ts);
        let known = self.servers.iter().flatten().any(|s| s.ip == server);
        let none_known = self.servers.iter().all(|s| s.is_none());
        if !known && (learning || none_known) {
            self.trust_server(server);
        }
        let i = self
            .servers
            .iter()
            .position(|s| s.is_some_and(|s| s.ip == server));
        // A trusted server: learn its options, else compare.
        let mut changed: Option<&'static str> = None;
        if let Some(i) = i {
            let s = self.servers[i].as_mut().expect("trusted");
            match (s.router, m.router) {
                (None, Some(r)) => s.router = Some(r),
                (Some(a), Some(b)) if a != b && !learning => changed = Some("router"),
                _ => {}
            }
            match (s.dns, m.dns) {
                (None, Some(d)) => s.dns = Some(d),
                (Some(a), Some(b)) if a != b && !learning => changed = changed.or(Some("dns")),
                _ => {}
            }
            if changed.is_none() {
                if let Some(d) = m.dns {
                    self.trust_resolver(ip16(d), false);
                }
                return;
            }
        }
        if !self.on(Detector::RogueDhcp) {
            return;
        }
        let key = key_of(2, &server, &[]);
        v.mark = true;
        let running = self
            .find(Detector::RogueDhcp, key)
            .is_some_and(|x| ts.saturating_sub(self.incidents[x].last_ns) < DHCP_HOLD_NS);
        if running {
            self.bump(Detector::RogueDhcp, key, ts);
            self.add_field(
                Detector::RogueDhcp,
                key,
                f("client-mac", Val::Mac(m.chaddr)),
            );
            return;
        }
        let rule = match changed {
            None => "dhcp-rogue-server",
            Some(_) => "dhcp-options-changed",
        };
        let mut fields = vec![fip4("server", server), f("server-mac", Val::Mac(p.src_mac))];
        if let Some(r) = m.router {
            fields.push(fip4("router-option", r));
        }
        if let Some(d) = m.dns {
            fields.push(fip4("dns-option", d));
        }
        if let Some(i) = i
            && let Some(s) = self.servers[i]
        {
            if let Some(r) = s.router {
                fields.push(fip4("learned-router", r));
            }
            if let Some(d) = s.dns {
                fields.push(fip4("learned-dns", d));
            }
        } else if let Some(t) = self.servers.iter().flatten().next() {
            fields.push(fip4("trusted-server", t.ip));
        }
        fields.push(fip4("offered-ip", m.yiaddr));
        fields.push(f("client-mac", Val::Mac(m.chaddr)));
        let summary = format!(
            "{} {} {}",
            mk::word(Detector::RogueDhcp.word()),
            mk::ip(&ip_text(&ip16(server), false)),
            mac_vendor(&p.src_mac)
        );
        self.start(
            Detector::RogueDhcp,
            key,
            ts,
            Severity::Alert,
            rule,
            summary,
            &fields,
        );
    }

    /// A client's own host name (DHCP option 12) is a name it owns.
    fn dhcp_client(&mut self, p: &Packet<'_>) {
        let Some(m) = Self::dhcp_options(p.payload) else {
            return;
        };
        let Some(name) = m.hostname else { return };
        let ip = if p.src_ip[..4] != [0; 4] {
            Some([p.src_ip[0], p.src_ip[1], p.src_ip[2], p.src_ip[3]])
        } else {
            m.requested
        };
        if let Some(ip) = ip {
            self.own_name(&name, ip16(ip), false, m.chaddr, true);
        }
    }

    // ------------------------------------------------------------ IPv6 RA

    fn trust_router(&mut self, ip: [u8; 16], mac: [u8; 6]) -> usize {
        if let Some(i) = self
            .routers
            .iter()
            .position(|r| r.is_some_and(|r| r.ip == ip))
        {
            return i;
        }
        let i = self
            .routers
            .iter()
            .position(|r| r.is_none())
            .unwrap_or(ROUTERS - 1);
        self.routers[i] = Some(Router6 {
            ip,
            mac,
            prefix: None,
            rdnss: None,
        });
        i
    }

    fn router_adv(&mut self, p: &Packet<'_>, ts: u64, v: &mut Verdict) {
        let lifetime = (p.icmp_rest & 0xffff) as u16;
        // Options after reachable time and retrans timer.
        let opts = p.payload.get(8..).unwrap_or(&[]);
        let mut mac = p.src_mac;
        let mut prefix: Option<([u8; 8], u8)> = None;
        let mut rdnss: Option<[u8; 16]> = None;
        let mut o = 0;
        while o + 2 <= opts.len() {
            let t = opts[o];
            let l = opts[o + 1] as usize * 8;
            if l == 0 || o + l > opts.len() {
                break;
            }
            let b = &opts[o..o + l];
            match t {
                1 if l >= 8 => mac.copy_from_slice(&b[2..8]),
                3 if l >= 32 && prefix.is_none() => {
                    let mut pf = [0u8; 8];
                    pf.copy_from_slice(&b[16..24]);
                    prefix = Some((pf, b[2]));
                }
                25 if l >= 24 && rdnss.is_none() => {
                    let mut a = [0u8; 16];
                    a.copy_from_slice(&b[8..24]);
                    rdnss = Some(a);
                }
                _ => {}
            }
            o += l;
        }
        let src = p.src_ip;
        let learning = self.learning(ts);
        let known = self.routers.iter().flatten().any(|r| r.ip == src);
        let none_known = self.routers.iter().all(|r| r.is_none());
        if !known && lifetime > 0 && (learning || none_known) {
            self.trust_router(src, mac);
        }
        let i = self
            .routers
            .iter()
            .position(|r| r.is_some_and(|r| r.ip == src));
        let mut rule = None;
        if let Some(i) = i {
            let r = self.routers[i].as_mut().expect("known router");
            if r.mac == [0; 6] {
                r.mac = mac;
            }
            if r.mac != mac {
                rule = Some(("ra-spoofed", Severity::Alert));
            } else {
                // Learn the first prefix / RDNSS; a different one later is
                // a change (during learning it is simply learned).
                if let Some((pf, _)) = prefix {
                    match r.prefix {
                        Some(a) if a != pf && !learning => {
                            rule = Some(("ra-prefix-changed", Severity::Warn))
                        }
                        _ if r.prefix.is_none() || learning => r.prefix = Some(pf),
                        _ => {}
                    }
                }
                if let Some(d) = rdnss {
                    match r.rdnss {
                        Some(a) if a != d && !learning => {
                            rule = rule.or(Some(("ra-rdnss-changed", Severity::Warn)))
                        }
                        _ if r.rdnss.is_none() || learning => r.rdnss = Some(d),
                        _ => {}
                    }
                }
                if rule.is_none() {
                    if let Some(d) = rdnss {
                        self.trust_resolver(d, true);
                    }
                    return;
                }
            }
        } else if lifetime > 0 {
            rule = Some(("ra-rogue-router", Severity::Alert));
        } else if prefix.is_some() || rdnss.is_some() {
            rule = Some(("ra-lifetime-zero", Severity::Alert));
        }
        let Some((rule, sev)) = rule else { return };
        if !self.on(Detector::RogueRa) {
            return;
        }
        let key = key_of(3, &src, &mac);
        v.mark = true;
        let running = self
            .find(Detector::RogueRa, key)
            .is_some_and(|x| ts.saturating_sub(self.incidents[x].last_ns) < RA_HOLD_NS);
        if running {
            self.bump(Detector::RogueRa, key, ts);
            return;
        }
        let mut fields = vec![
            fip("router", &src, true),
            f("router-mac", Val::Mac(mac)),
            f("router-lifetime", Val::Num(lifetime as u64)),
        ];
        if let Some((pf, len)) = prefix {
            let mut a = [0u8; 16];
            a[..8].copy_from_slice(&pf);
            fields.push(fip("prefix", &a, true));
            fields.push(f("prefix-length", Val::Num(len as u64)));
        }
        if let Some(d) = rdnss {
            fields.push(fip("rdnss", &d, true));
        }
        if let Some(r) = i.and_then(|i| self.routers[i]) {
            fields.push(f("trusted-mac", Val::Mac(r.mac)));
        }
        let summary = format!(
            "{} {} {}",
            mk::word(Detector::RogueRa.word()),
            mk::ip(&ip_text(&src, true)),
            mac_vendor(&mac)
        );
        self.start(Detector::RogueRa, key, ts, sev, rule, summary, &fields);
    }

    // ------------------------------------------------------------ names

    fn owner_slot(&self, h: u32) -> Result<usize, Option<usize>> {
        let mask = NAME_SLOTS - 1;
        let mut i = h as usize & mask;
        for _ in 0..NAME_SLOTS {
            let s = &self.owners[i];
            if s.hash == h {
                return Ok(i);
            }
            if s.hash == 0 {
                return Err(Some(i));
            }
            i = (i + 1) & mask;
        }
        Err(None)
    }

    /// `ip` / `mac` announced `name` (first come; the same device may move
    /// to another address; `replace` for authoritative sources such as the
    /// device's own DHCP request).
    fn own_name(&mut self, name: &Name, ip: [u8; 16], v6: bool, mac: [u8; 6], replace: bool) {
        if name.is_empty() {
            return;
        }
        // A stable hint across MAC rotation ("possibly <name>").
        crate::devnames::announce(mac, name.as_str());
        let h = name.hash();
        match self.owner_slot(h) {
            Ok(i) if replace || self.owners[i].is(&ip, v6, &mac) => {
                let o = &mut self.owners[i];
                o.ip = ip;
                o.v6 = v6;
                o.mac = mac;
            }
            Ok(_) => {}
            Err(Some(i)) => {
                self.owners[i] = NameOwner {
                    hash: h,
                    ip,
                    v6,
                    mac,
                    name: Some(*name),
                }
            }
            Err(None) => {}
        }
    }

    fn owner(&self, h: u32) -> Option<NameOwner> {
        self.owner_slot(h).ok().map(|i| self.owners[i])
    }

    /// Some name owned by `ip` (linear: only for rare answers).
    fn name_of(&self, ip: &[u8; 16], v6: bool) -> Option<Name> {
        self.owners
            .iter()
            .find(|o| o.hash != 0 && &o.ip == ip && o.v6 == v6)
            .and_then(|o| o.name)
    }

    /// NetBIOS name registration (a host claims its name).
    fn nbns_register(&mut self, p: &Packet<'_>) {
        let d = p.payload;
        if d.len() < 12 || d[2] & 0x80 != 0 || (d[2] >> 3) & 0xf != 5 {
            return;
        }
        let mut name = Name::EMPTY;
        if dns_name(d, 12, &mut name, true).is_some() && !p.is_v6() {
            self.own_name(&name, p.src_ip, false, p.src_mac, false);
        }
    }

    /// LLMNR (5355), NBNS (137) and mDNS (5353) answers.
    fn names(&mut self, p: &Packet<'_>, ts: u64, v: &mut Verdict) {
        let d = p.payload;
        if d.len() < 12 || d[2] & 0x80 == 0 {
            return;
        }
        let proto = match p.sport {
            5355 => "LLMNR",
            137 => "NBNS",
            _ => "mDNS",
        };
        let nb = p.sport == 137;
        let v6 = p.is_v6();
        let me = p.src_ip;
        let qd = u16::from_be_bytes([d[4], d[5]]) as usize;
        let an = u16::from_be_bytes([d[6], d[7]]) as usize;
        let mut o = 12;
        let mut scratch = Name::EMPTY;
        for _ in 0..qd.min(8) {
            let Some(e) = dns_name(d, o, &mut scratch, nb) else {
                return;
            };
            o = e + 4;
        }
        for _ in 0..an.min(16) {
            let mut name = Name::EMPTY;
            let Some(e) = dns_name(d, o, &mut name, nb) else {
                return;
            };
            let Some(h) = d.get(e..e + 10) else { return };
            let ty = u16::from_be_bytes([h[0], h[1]]);
            let rdlen = u16::from_be_bytes([h[8], h[9]]) as usize;
            let rd = e + 10;
            let Some(rdata) = d.get(rd..rd + rdlen) else {
                return;
            };
            o = rd + rdlen;
            let addr = match (ty, rdlen) {
                (1, 4) => Some((ip16([rdata[0], rdata[1], rdata[2], rdata[3]]), false)),
                (28, 16) => {
                    let mut a = [0u8; 16];
                    a.copy_from_slice(rdata);
                    Some((a, true))
                }
                (0x20, n) if nb && n >= 6 => {
                    Some((ip16([rdata[2], rdata[3], rdata[4], rdata[5]]), false))
                }
                _ => None,
            };
            let Some((addr, av6)) = addr else { continue };
            // Pointing at another host (a sleep proxy) is not poisoning.
            if av6 != v6 || addr != me {
                continue;
            }
            if proto == "mDNS" {
                // Announcements teach who owns which name.
                match self.owner(name.hash()) {
                    Some(o) if !o.is(&me, v6, &p.src_mac) => {
                        self.poison(p, ts, v, &name, Some(o), proto)
                    }
                    _ => self.own_name(&name, me, v6, p.src_mac, false),
                }
            } else {
                self.answer(p, ts, v, &name, proto);
            }
        }
    }

    /// An LLMNR / NBNS answer from `p.src_ip` for `name` with its own address.
    fn answer(
        &mut self,
        p: &Packet<'_>,
        ts: u64,
        v: &mut Verdict,
        name: &Name,
        proto: &'static str,
    ) {
        let me = p.src_ip;
        let v6 = p.is_v6();
        let h = name.hash();
        let owner = self.owner(h);
        if let Some(o) = owner {
            if o.is(&me, v6, &p.src_mac) {
                return;
            }
            return self.poison(p, ts, v, name, Some(o), proto);
        }
        // Count the distinct names this responder answers in the window.
        let r = self.responder(&me, v6, ts);
        let s = &mut self.responders[r];
        if ts.saturating_sub(s.window_ns) > NAME_WINDOW_NS {
            s.window_ns = ts;
            s.n = 0;
        }
        if !s.names[..s.n].contains(&h) && s.n < RESPONDER_NAMES {
            s.names[s.n] = h;
            s.n += 1;
        }
        let many = s.n >= self.cfg.llmnr_names;
        let own = self.name_of(&me, v6);
        if many || own.is_some() {
            self.poison(p, ts, v, name, None, proto);
        }
    }

    fn responder(&mut self, ip: &[u8; 16], v6: bool, ts: u64) -> usize {
        let mut victim = 0;
        let mut oldest = u64::MAX;
        for (i, s) in self.responders.iter().enumerate() {
            if s.used && &s.ip == ip && s.v6 == v6 {
                self.responders[i].last_ns = ts;
                return i;
            }
            let age = if s.used { s.last_ns } else { 0 };
            if age < oldest {
                oldest = age;
                victim = i;
            }
        }
        self.responders[victim] = Responder {
            used: true,
            ip: *ip,
            v6,
            last_ns: ts,
            window_ns: ts,
            ..Responder::default()
        };
        victim
    }

    fn poison(
        &mut self,
        p: &Packet<'_>,
        ts: u64,
        v: &mut Verdict,
        name: &Name,
        owner: Option<NameOwner>,
        proto: &'static str,
    ) {
        if !self.on(Detector::LlmnrPoison) {
            return;
        }
        let me = p.src_ip;
        let v6 = p.is_v6();
        let r = self.responder(&me, v6, ts);
        let key = key_of(4, &me, &[]);
        v.mark = true;
        let running = self.responders[r].alarm_until > ts;
        self.responders[r].alarm_until = ts.saturating_add(NAME_HOLD_NS);
        if running {
            self.bump(Detector::LlmnrPoison, key, ts);
            self.add_field(Detector::LlmnrPoison, key, f("name", Val::Name(*name)));
            return;
        }
        let sev = if proto == "mDNS" {
            Severity::Warn
        } else {
            Severity::Alert
        };
        let own = self.name_of(&me, v6);
        let rule = match (owner, own) {
            (Some(_), _) => "name-owned-by-other",
            (None, Some(_)) => "name-not-own",
            (None, None) => "names-many",
        };
        let mut fields = vec![
            fip("responder", &me, v6),
            f("responder-mac", Val::Mac(p.src_mac)),
            f("protocol", Val::Text(proto)),
        ];
        if !p.ip_mcast && p.dst_ip != [0; 16] {
            fields.push(fip("asked-by", &p.dst_ip, v6));
        }
        if let Some(o) = owner {
            fields.push(fip("name-owner", &o.ip, o.v6));
        }
        if let Some(n) = own {
            fields.push(f("own-name", Val::Name(n)));
        }
        fields.push(f("name", Val::Name(*name)));
        let summary = format!(
            "{} {} {} {}",
            mk::word(Detector::LlmnrPoison.word()),
            mk::ip(&ip_text(&me, v6)),
            mk::word("answers"),
            mk::name(name.as_str())
        );
        self.start(Detector::LlmnrPoison, key, ts, sev, rule, summary, &fields);
    }

    // ------------------------------------------------------------ floods

    fn rate_slot(table: &mut [RateSlot], ip: &[u8; 16], v6: bool, ts: u64) -> usize {
        let mut victim = 0;
        let mut oldest = u64::MAX;
        for (i, s) in table.iter().enumerate() {
            if s.used && &s.ip == ip && s.v6 == v6 {
                return i;
            }
            // Never evict a target under attack while others are calm.
            let age = if !s.used {
                0
            } else if s.alarm_until > ts {
                u64::MAX - 1
            } else {
                s.last_ns
            };
            if age < oldest {
                oldest = age;
                victim = i;
            }
        }
        table[victim] = RateSlot {
            used: true,
            ip: *ip,
            v6,
            second: ts / S,
            ..RateSlot::default()
        };
        victim
    }

    /// Count one packet for a target; true when the rate is (still) too high.
    fn rate_hit(s: &mut RateSlot, ts: u64, src: &[u8; 16], abs: u32, factor: f32) -> (bool, bool) {
        let sec = ts / S;
        if sec != s.second {
            if ts >= s.alarm_until {
                let half = s.count.saturating_sub(s.done) as f32;
                let gap = sec.saturating_sub(s.second).min(600) as i32;
                s.base = s.base * 0.9f32.powi(gap - 1) * 0.9 + half * 0.1;
            }
            s.second = sec;
            s.count = 0;
            s.done = 0;
        }
        s.last_ns = ts;
        s.count += 1;
        let bit = (fnv(src) & 255) as usize;
        if s.src_bits[bit / 64] & (1 << (bit % 64)) == 0 {
            s.src_bits[bit / 64] |= 1 << (bit % 64);
            s.sources += 1;
        }
        let rate = s.count.saturating_sub(s.done);
        s.peak = s.peak.max(rate);
        if ts < s.alarm_until {
            s.alarm_until = ts.saturating_add(FLOOD_HOLD_NS);
            return (true, false);
        }
        let limit = (abs as f32).max(s.base * factor);
        if rate as f32 >= limit {
            s.alarm_until = ts.saturating_add(FLOOD_HOLD_NS);
            return (true, true);
        }
        (false, false)
    }

    fn pending_key(p: &Packet<'_>) -> (usize, u64) {
        let mut b = [0u8; 36];
        b[..16].copy_from_slice(&p.src_ip);
        b[16..32].copy_from_slice(&p.dst_ip);
        b[32..34].copy_from_slice(&p.sport.to_be_bytes());
        b[34..36].copy_from_slice(&p.dport.to_be_bytes());
        let h = fnv(&b) | 1;
        (h as usize & (PENDING - 1), h)
    }

    fn syn_flood(&mut self, p: &Packet<'_>, ts: u64, v: &mut Verdict) {
        let fl = p.tcp_flags;
        let v6 = p.is_v6();
        if fl & (tcpflag::SYN | tcpflag::ACK | tcpflag::RST) == tcpflag::SYN {
            let (i, h) = Self::pending_key(p);
            self.pending[i] = h;
            if p.ip_mcast || p.ip_bcast {
                return;
            }
            let t = Self::rate_slot(&mut self.syn, &p.dst_ip, v6, ts);
            let (abs, factor) = (self.cfg.syn_flood_rate, self.cfg.flood_factor);
            let (mark, start) = Self::rate_hit(&mut self.syn[t], ts, &p.src_ip, abs, factor);
            let key = key_of(5, &p.dst_ip, &[]);
            if start {
                let s = self.syn[t];
                self.flood_start(Detector::SynFlood, key, ts, &s, Severity::Alert, p.dport);
            } else if mark {
                self.bump(Detector::SynFlood, key, ts);
                let s = self.syn[t];
                self.set_field(
                    Detector::SynFlood,
                    key,
                    f("peak-rate", Val::Rate(s.peak as u64)),
                );
                self.set_field(
                    Detector::SynFlood,
                    key,
                    f("sources", Val::Num(s.sources as u64)),
                );
            }
            v.mark |= mark;
        } else if fl & (tcpflag::SYN | tcpflag::ACK | tcpflag::RST) == tcpflag::ACK {
            // The client's ACK completes a handshake.
            let (i, h) = Self::pending_key(p);
            if self.pending[i] == h {
                self.pending[i] = 0;
                if let Some(t) = self
                    .syn
                    .iter()
                    .position(|s| s.used && s.ip == p.dst_ip && s.v6 == v6)
                {
                    self.syn[t].done += 1;
                }
            }
        }
    }

    fn rst_storm(&mut self, p: &Packet<'_>, ts: u64, v: &mut Verdict) {
        let v6 = p.is_v6();
        let t = Self::rate_slot(&mut self.rst, &p.dst_ip, v6, ts);
        let (abs, factor) = (self.cfg.rst_storm_rate, self.cfg.flood_factor);
        let (mark, start) = Self::rate_hit(&mut self.rst[t], ts, &p.src_ip, abs, factor);
        let key = key_of(6, &p.dst_ip, &[]);
        if start {
            let s = self.rst[t];
            self.flood_start(Detector::RstStorm, key, ts, &s, Severity::Warn, p.dport);
        } else if mark {
            self.bump(Detector::RstStorm, key, ts);
            let s = self.rst[t];
            self.set_field(
                Detector::RstStorm,
                key,
                f("peak-rate", Val::Rate(s.peak as u64)),
            );
            self.set_field(
                Detector::RstStorm,
                key,
                f("sources", Val::Num(s.sources as u64)),
            );
        }
        v.mark |= mark;
    }

    fn flood_start(
        &mut self,
        det: Detector,
        key: u64,
        ts: u64,
        s: &RateSlot,
        sev: Severity,
        port: u16,
    ) {
        let rate = s.count.saturating_sub(s.done) as u64;
        let fields = [
            fip("target", &s.ip, s.v6),
            f("port", Val::Num(port as u64)),
            f("peak-rate", Val::Rate(rate)),
            f("baseline", Val::Rate(s.base.round() as u64)),
            f("sources", Val::Num(s.sources as u64)),
        ];
        let summary = format!(
            "{} → {} · {rate}/s",
            mk::word(det.word()),
            mk::ip(&ip_text(&s.ip, s.v6))
        );
        let rule = if det == Detector::SynFlood {
            "syn-flood"
        } else {
            "rst-storm"
        };
        self.start(det, key, ts, sev, rule, summary, &fields);
    }

    // ------------------------------------------------------------ DNS

    fn trust_resolver(&mut self, ip: [u8; 16], v6: bool) {
        if self.resolvers.iter().flatten().any(|r| *r == (ip, v6)) {
            return;
        }
        if let Some(s) = self.resolvers.iter_mut().find(|r| r.is_none()) {
            *s = Some((ip, v6));
        }
    }

    fn foreign_dns(&mut self, p: &Packet<'_>, ts: u64, v6: bool) {
        let d = p.payload;
        // A query (TCP: length prefix first).
        let hdr = if p.l4 == L4::Tcp { d.get(2..) } else { Some(d) };
        let Some(h) = hdr else { return };
        if h.len() < 12 || h[2] & 0x80 != 0 {
            return;
        }
        let (src, dst) = (p.src_ip, p.dst_ip);
        if !self.lan(&src, v6) {
            return;
        }
        let known =
            |w: &Watch, ip: &[u8; 16]| w.resolvers.iter().flatten().any(|r| *r == (*ip, v6));
        if known(self, &dst) || known(self, &src) {
            return;
        }
        let none_known = self.resolvers.iter().all(|r| r.is_none());
        if self.learning(ts) || none_known {
            self.trust_resolver(dst, v6);
            return;
        }
        // Warm-up (rc9): the device's address cannot be judged yet.
        if self.warming(p) {
            return;
        }
        // One incident per device; its resolvers as evidence.
        let mut idx = None;
        let mut victim = 0;
        let mut oldest = u64::MAX;
        for (i, s) in self.dns_devices.iter().enumerate() {
            if s.used && s.ip == src && s.v6 == v6 {
                idx = Some(i);
                break;
            }
            let age = if s.used { s.last_ns } else { 0 };
            if age < oldest {
                oldest = age;
                victim = i;
            }
        }
        let i = idx.unwrap_or_else(|| {
            self.dns_devices[victim] = DnsDevice {
                used: true,
                ip: src,
                v6,
                ..DnsDevice::default()
            };
            victim
        });
        let s = &mut self.dns_devices[i];
        s.last_ns = ts;
        let new_resolver = !s.resolvers[..s.n].contains(&(dst, v6));
        if new_resolver && s.n < s.resolvers.len() {
            s.resolvers[s.n] = (dst, v6);
            s.n += 1;
        }
        let key = key_of(7, &src, &[]);
        if s.alarm_until > ts {
            s.alarm_until = ts.saturating_add(DNS_HOLD_NS);
            self.bump(Detector::ForeignDns, key, ts);
            if new_resolver {
                self.add_field(Detector::ForeignDns, key, fip("resolver", &dst, v6));
            }
            return;
        }
        s.alarm_until = ts.saturating_add(DNS_HOLD_NS);
        let (list, n) = (s.resolvers, s.n);
        let mut fields = vec![fip("device", &src, v6)];
        // Through a router the source MAC is the router's.
        if self.src_on_link {
            fields.push(f("device-mac", Val::Mac(p.src_mac)));
        }
        for (r, rv6) in &list[..n] {
            fields.push(fip("resolver", r, *rv6));
        }
        if let Some((r, rv6)) = self.resolvers.iter().flatten().next().copied() {
            fields.push(fip("expected-resolver", &r, rv6));
        }
        let summary = format!(
            "{} {} → {}",
            mk::word(Detector::ForeignDns.word()),
            mk::ip(&ip_text(&src, v6)),
            mk::ip(&ip_text(&dst, v6))
        );
        self.start(
            Detector::ForeignDns,
            key,
            ts,
            Severity::Info,
            "foreign-dns",
            summary,
            &fields,
        );
    }

    /// One DNS message on port 53 (TCP: after the length prefix).
    fn dns_tunnel(&mut self, p: &Packet<'_>, d: &[u8], ts: u64, v: &mut Verdict) {
        const DET: Detector = Detector::DnsTunnel;
        if !self.on(DET) {
            return;
        }
        let Some(q) = tunnel::question(d, &self.cfg.tunnel_ignore) else {
            return;
        };
        let v6 = p.is_v6();
        if d[2] & 0x80 != 0 {
            if p.sport == 53 {
                self.tunnels.answered(&p.dst_ip, v6, &q, d, ts);
            }
            return;
        }
        if p.dport != 53 {
            return;
        }
        let (client, server) = (p.src_ip, p.dst_ip);
        let i = self.tunnels.asked(&client, &server, v6, &q, ts);
        let m = self
            .tunnels
            .measure(i, ts, self.cfg.tunnel_names, self.cfg.tunnel_bytes);
        let key = key_of(9, &client, &fnv(q.domain.as_str().as_bytes()).to_be_bytes());
        let running = self.tunnels.alarm(i, ts);
        if !running && (m.signals < tunnel::SIGNALS_NEEDED || self.tunnels.forwards(i, ts)) {
            return;
        }
        // While it goes on, each question belongs to it; the hold ends when
        // the pattern has been gone for a while.
        if m.signals >= tunnel::SIGNALS_NEEDED {
            self.tunnels.set_alarm(i, ts.saturating_add(TUNNEL_HOLD_NS));
        }
        v.mark = true;
        let measured = [
            f("unique-names", Val::Num(m.names as u64)),
            f("bytes", Val::Num(m.bytes)),
            f("window-s", Val::Num(m.seconds)),
            f("encoded-names", Val::Percent(m.encoded_pct)),
            f("data-questions", Val::Percent(m.data_pct)),
        ];
        if running {
            self.bump(DET, key, ts);
            for x in measured {
                self.set_field(DET, key, x);
            }
            return;
        }
        let mut fields = vec![fip("client", &client, v6)];
        if self.src_on_link && p.has_eth {
            fields.push(f("client-mac", Val::Mac(p.src_mac)));
        }
        fields.push(f("domain", Val::Name(q.domain)));
        fields.extend(measured);
        let summary = format!(
            "{} {} → {}",
            mk::word(DET.word()),
            mk::ip(&ip_text(&client, v6)),
            mk::name(q.domain.as_str())
        );
        self.start(DET, key, ts, Severity::Warn, "dns-tunnel", summary, &fields);
    }

    // ------------------------------------------------------------ logins

    /// A login in plain text: one alert per client, server and protocol,
    /// then only its counter goes up.
    fn cleartext_login(&mut self, p: &Packet<'_>, ts: u64, proto: login::Proto) {
        const DET: Detector = Detector::CleartextLogin;
        let v6 = p.is_v6();
        let mut b = [0u8; 18];
        b[..16].copy_from_slice(&p.dst_ip);
        b[16] = proto as u8;
        b[17] = v6 as u8;
        let key = key_of(10, &p.src_ip, &b);
        let k = match self.login_known.iter().position(|x| x.0 == key) {
            Some(k) => {
                self.login_known[k].1 = ts;
                if let Some(i) = self.find(DET, key) {
                    self.incidents[i].occurrences += 1;
                }
                self.bump(DET, key, ts);
                return;
            }
            None => (0..LOGINS)
                .min_by_key(|&k| self.login_known[k].1)
                .unwrap_or(0),
        };
        self.login_known[k] = (key, ts.max(1));
        let (client, server) = (ip_text(&p.src_ip, v6), ip_text(&p.dst_ip, v6));
        let summary = format!(
            "{} · {} · {} → {}",
            mk::word(DET.word()),
            proto.name(),
            mk::ip(&client),
            mk::ip(&server)
        );
        self.start(
            DET,
            key,
            ts,
            Severity::Warn,
            "cleartext-login",
            summary,
            &[
                f("protocol", Val::Text(proto.name())),
                fip("client", &p.src_ip, v6),
                fip("server", &p.dst_ip, v6),
                f("port", Val::Num(p.dport as u64)),
            ],
        );
    }

    // ------------------------------------------------------------ port scan

    /// True when the packet is a probe of a running scan.
    fn port_scan(&mut self, p: &Packet<'_>, ts: u64, v: &mut Verdict) -> bool {
        if p.tcp_flags & (tcpflag::SYN | tcpflag::ACK) != tcpflag::SYN {
            return false;
        }
        let v6 = p.l3 == L3::Ipv6;
        let ip = p.src_ip;
        // The slot of this source, else an unused one, else the stalest.
        let mut idx = None;
        let mut victim = 0;
        let mut oldest = u64::MAX;
        for (i, s) in self.scans.iter().enumerate() {
            if s.used && s.ip == ip && s.v6 == v6 {
                idx = Some(i);
                break;
            }
            let age_key = if s.used { s.last_ns } else { 0 };
            if age_key < oldest {
                oldest = age_key;
                victim = i;
            }
        }
        let i = idx.unwrap_or_else(|| {
            self.scans[victim] = ScanSlot {
                used: true,
                ip,
                v6,
                ..Default::default()
            };
            victim
        });
        let window = self.cfg.scan_window_ns;
        let s = &mut self.scans[i];
        s.last_ns = ts;
        s.probes[s.pos] = (ts, p.dport);
        s.pos = (s.pos + 1) % PROBES;
        s.n = (s.n + 1).min(PROBES);
        let key = key_of(8, &ip, &[]);
        if s.alarm_until > ts {
            s.alarm_until = ts.saturating_add(SCAN_HOLD_NS);
            v.mark = true;
            self.bump(Detector::PortScan, key, ts);
            return true;
        }
        // Distinct ports among the probes inside the window.
        let mut ports = [0u16; PROBES];
        let mut k = 0;
        for &(t, port) in &s.probes[..s.n] {
            if ts.saturating_sub(t) <= window && !ports[..k].contains(&port) {
                ports[k] = port;
                k += 1;
            }
        }
        if k >= self.cfg.scan_ports.clamp(2, PROBES) {
            s.alarm_until = ts.saturating_add(SCAN_HOLD_NS);
            v.mark = true;
            let secs = (window / S).max(1);
            let summary = format!(
                "{} {} → {} · {k} {} / {secs} s",
                mk::word("port-scan"),
                mk::ip(&ip_text(&ip, v6)),
                mk::ip(&ip_text(&p.dst_ip, v6)),
                mk::word("ports"),
            );
            let fields = [
                fip("scanner", &ip, v6),
                f("scanner-mac", Val::Mac(p.src_mac)),
                fip("target", &p.dst_ip, v6),
                f("ports", Val::Num(k as u64)),
                f("window-s", Val::Num(secs)),
            ];
            self.start(
                Detector::PortScan,
                key,
                ts,
                Severity::Warn,
                "port-scan",
                summary,
                &fields,
            );
            return true;
        }
        false
    }
}

#[derive(Clone, Copy, Default)]
struct DhcpMsg {
    op: u8,
    msg_type: u8,
    yiaddr: [u8; 4],
    chaddr: [u8; 6],
    server: Option<[u8; 4]>,
    router: Option<[u8; 4]>,
    dns: Option<[u8; 4]>,
    hostname: Option<Name>,
    requested: Option<[u8; 4]>,
}

/// Decode a DNS (or, `nb`, a NetBIOS first-level encoded) name at `o` into
/// `out`; returns the offset after it. Follows compression pointers (a few
/// hops). No allocation.
fn dns_name(d: &[u8], mut o: usize, out: &mut Name, nb: bool) -> Option<usize> {
    let mut end = None;
    let mut hops = 0;
    out.len = 0;
    loop {
        let l = *d.get(o)? as usize;
        if l == 0 {
            return Some(end.unwrap_or(o + 1));
        }
        if l & 0xc0 == 0xc0 {
            let ptr = ((l & 0x3f) << 8) | *d.get(o + 1)? as usize;
            end.get_or_insert(o + 2);
            hops += 1;
            if hops > 8 {
                return None;
            }
            o = ptr;
            continue;
        }
        let label = d.get(o + 1..o + 1 + l)?;
        if nb && l == 32 && out.len == 0 {
            // NetBIOS: 16 bytes as pairs of 'A'+nibble; 15 name chars,
            // padded with spaces, and a suffix byte.
            for k in 0..15 {
                let hi = label[2 * k].wrapping_sub(b'A');
                let lo = label[2 * k + 1].wrapping_sub(b'A');
                let c = (hi << 4) | (lo & 0xf);
                if c != b' ' && (out.len as usize) < out.b.len() {
                    out.b[out.len as usize] = if c.is_ascii_graphic() { c } else { b'?' };
                    out.len += 1;
                }
            }
        } else {
            if out.len > 0 && (out.len as usize) < out.b.len() {
                out.b[out.len as usize] = b'.';
                out.len += 1;
            }
            for &c in label {
                if (out.len as usize) < out.b.len() {
                    out.b[out.len as usize] = if c.is_ascii_graphic() { c } else { b'?' };
                    out.len += 1;
                }
            }
        }
        o += 1 + l;
    }
}

pub mod known;
pub mod login;
pub mod switches;
pub mod tunnel;

#[cfg(test)]
mod tests;
