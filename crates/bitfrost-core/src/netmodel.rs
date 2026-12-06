//! Capture mode and the observed network (rc7).
//!
//! A capture interface either belongs to a host whose own traffic it sees
//! (**host** mode, rc6: "this host" comes from the system), or it hangs on a
//! switch mirror / SPAN port and sees only the traffic of other hosts
//! (**mirror** mode). In mirror mode there is no "this host": the centre of
//! the scenes is the gateway inferred from the traffic.
//!
//! [`NetModel`] runs in the classifier (it needs every packet) and decides:
//!
//! - The active mode. `auto` (default) switches to mirror when the interface
//!   has no address, or when less than `mirror_share` (2 %) of the packets
//!   of a 30-second window involve the interface's own addresses. The
//!   decision is evaluated as soon as a window holds [`MIN_PACKETS`] and
//!   again in every following window, so it follows changing traffic. A
//!   replay has no interface: there one address on at least
//!   [`HOST_DOMINANCE`] of the unicast packets means the capture was taken
//!   on that host, otherwise it is treated as a mirror capture.
//! - The local networks: private ranges, every address an ARP packet names
//!   (ARP only travels on the link) and the subnet of a DHCP lease (address
//!   and mask option) – or exactly the networks given with `--local-net`.
//!   Everything inside is LAN, everything else Internet.
//! - The gateways: the MAC behind which the most distinct off-subnet
//!   addresses are reached, confirmed by a DHCP router option and the ARP
//!   binding of that router address where they are seen. Several gateways
//!   are allowed; `--gateway` replaces the inference. In host mode on a
//!   live interface the routing table's gateways come first (rc8).
//! - The on-link networks (rc8): the subnets the capture interface sits on.
//!   Only an on-link address is paired with the source MAC of its packets;
//!   everything reached through a router (another private subnet, the
//!   Internet) arrives with the router's MAC and is identified by its
//!   address alone. They are the interface's own prefixes; without them
//!   (mirror mode, a replay) `--local-net` in mirror mode, else every
//!   address named by ARP, the subnet of a DHCP lease and the /24 (IPv6:
//!   /64) of every address that is the only one its MAC sends from, unless
//!   that MAC is a router (it carries off-subnet traffic or is ARP-bound to
//!   another address).
//!
//! The model publishes a [`NetSnapshot`] through a [`Shared`] handle (at most
//! once a second of source time, and at once when the mode changes); the
//! viewer reads it. Fixed memory: every table is bounded.

use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::net::IpAddr;
use std::sync::{Arc, Mutex};

use crate::parse::{L3, L4, Packet};

const S: u64 = 1_000_000_000;

/// Default share of packets with the interface's own addresses below which
/// `auto` switches to mirror mode.
pub const MIRROR_SHARE: f32 = 0.02;
/// Length of one evaluation window.
pub const WINDOW_NS: u64 = 30 * S;
/// Packets a window needs before it decides anything.
pub const MIN_PACKETS: u64 = 200;
/// Replay without an interface: one address on this share of the unicast
/// packets makes it a host capture.
pub const HOST_DOMINANCE: f32 = 0.8;
/// Distinct off-subnet addresses a MAC needs to count as a gateway.
pub const GW_MIN_DESTS: u32 = 3;
/// A further gateway needs at least this share of the busiest one's
/// off-subnet addresses (keeps a lone NAT'ed printer out).
pub const GW_SECOND_SHARE: f32 = 0.1;
/// At most this many gateways are shown.
pub const GW_MAX: usize = 4;

const VOTES_MAX: usize = 65_536;
const ARP_MAX: usize = 4096;
const NETS_MAX: usize = 64;
const ROUTERS_MAX: usize = 8;
const DOMINANCE_MAX: usize = 4096;
/// Addresses remembered per MAC (a router carries many; two are enough to
/// tell, a few more name the gateway).
const MAC_ADDRS: usize = 8;

/// The requested capture mode (`--mode`, `[capture] mode`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Mode {
    #[default]
    Auto,
    Host,
    Mirror,
}

impl Mode {
    pub fn parse(s: &str) -> Option<Mode> {
        match s.trim().to_ascii_lowercase().as_str() {
            "auto" => Some(Mode::Auto),
            "host" => Some(Mode::Host),
            "mirror" | "observer" => Some(Mode::Mirror),
            _ => None,
        }
    }

    pub fn id(self) -> &'static str {
        match self {
            Mode::Auto => "auto",
            Mode::Host => "host",
            Mode::Mirror => "mirror",
        }
    }
}

/// The mode in effect.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Active {
    #[default]
    Host,
    Mirror,
}

impl Active {
    pub fn id(self) -> &'static str {
        match self {
            Active::Host => "host",
            Active::Mirror => "mirror",
        }
    }
}

/// Why the active mode was chosen.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Why {
    /// `--mode` or `[capture] mode`.
    Forced,
    /// The capture interface has no address.
    NoAddress,
    /// Less than the threshold of the packets involve the interface's
    /// own addresses (`share` in the snapshot).
    QuietAddress,
    /// At least the threshold of the packets involve them.
    OwnTraffic,
    /// The first window is not complete yet (provisional host mode).
    #[default]
    Learning,
    /// Replay: one address carries most of the unicast traffic.
    Dominant,
    /// Replay: no address does.
    NoDominant,
    /// The synthetic demo (a household seen from one of its machines).
    Demo,
}

impl Why {
    /// Message id of the reason (`mode-why-*`).
    pub fn key(self) -> &'static str {
        match self {
            Why::Forced => "mode-why-forced",
            Why::NoAddress => "mode-why-no-address",
            Why::QuietAddress => "mode-why-quiet",
            Why::OwnTraffic => "mode-why-own",
            Why::Learning => "mode-why-learning",
            Why::Dominant => "mode-why-dominant",
            Why::NoDominant => "mode-why-no-dominant",
            Why::Demo => "mode-why-demo",
        }
    }

    /// English text for logs and `diag`.
    pub fn english(self) -> &'static str {
        match self {
            Why::Forced => "set by --mode / [capture] mode",
            Why::NoAddress => "the interface has no address",
            Why::QuietAddress => "the interface's own addresses are in too few packets",
            Why::OwnTraffic => "the interface's own addresses are in the traffic",
            Why::Learning => "deciding from the first 30 s of traffic",
            Why::Dominant => "replay: one address carries most of the traffic",
            Why::NoDominant => "replay: no address carries most of the traffic",
            Why::Demo => "the demo is seen from one of its machines",
        }
    }
}

/// An address block: `10.0.0.0/8`, `fd00::/8`, or one address.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Cidr {
    pub addr: [u8; 16],
    pub v6: bool,
    pub len: u8,
}

fn mask_bytes(addr: &mut [u8; 16], len: u8, total: u8) {
    for (i, b) in addr.iter_mut().enumerate().take(total as usize / 8) {
        let bits = (len as i32 - 8 * i as i32).clamp(0, 8) as u32;
        *b &= if bits == 0 { 0 } else { 0xffu8 << (8 - bits) };
    }
}

impl Cidr {
    pub fn parse(s: &str) -> Option<Cidr> {
        let s = s.trim();
        let (a, l) = match s.split_once('/') {
            Some((a, l)) => (a, Some(l.trim().parse::<u8>().ok()?)),
            None => (s, None),
        };
        let ip: IpAddr = a.trim().parse().ok()?;
        let (k, v6) = key(&ip);
        let total = if v6 { 128 } else { 32 };
        let len = l.unwrap_or(total);
        if len > total {
            return None;
        }
        Some(Cidr::new(k, v6, len))
    }

    /// The block of `len` bits around `addr` (host bits cleared).
    pub fn new(mut addr: [u8; 16], v6: bool, len: u8) -> Cidr {
        let total = if v6 { 128 } else { 32 };
        let len = len.min(total);
        if !v6 {
            addr[4..].fill(0);
        }
        mask_bytes(&mut addr, len, total);
        Cidr { addr, v6, len }
    }

    pub fn contains(&self, ip: &[u8; 16], v6: bool) -> bool {
        if v6 != self.v6 {
            return false;
        }
        let total = if v6 { 128 } else { 32 };
        let mut a = *ip;
        if !v6 {
            a[4..].fill(0);
        }
        mask_bytes(&mut a, self.len, total);
        a == self.addr
    }
}

impl std::fmt::Display for Cidr {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}/{}", to_ip(&self.addr, self.v6), self.len)
    }
}

/// `--gateway`: an address or a MAC.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GatewaySpec {
    Ip(IpAddr),
    Mac([u8; 6]),
}

impl GatewaySpec {
    pub fn parse(s: &str) -> Option<GatewaySpec> {
        let s = s.trim();
        if let Ok(ip) = s.parse::<IpAddr>() {
            return Some(GatewaySpec::Ip(ip));
        }
        let parts: Vec<&str> = s.split([':', '-']).collect();
        if parts.len() != 6 {
            return None;
        }
        let mut m = [0u8; 6];
        for (b, p) in m.iter_mut().zip(parts) {
            if p.len() != 2 {
                return None;
            }
            *b = u8::from_str_radix(p, 16).ok()?;
        }
        Some(GatewaySpec::Mac(m))
    }
}

impl std::fmt::Display for GatewaySpec {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            GatewaySpec::Ip(ip) => write!(f, "{ip}"),
            GatewaySpec::Mac(m) => write!(f, "{}", mac_text(m)),
        }
    }
}

fn mac_text(m: &[u8; 6]) -> String {
    format!(
        "{:02x}:{:02x}:{:02x}:{:02x}:{:02x}:{:02x}",
        m[0], m[1], m[2], m[3], m[4], m[5]
    )
}

/// `[capture]` / `--mode --gateway --local-net`.
#[derive(Clone, Debug, PartialEq)]
pub struct NetConfig {
    pub mode: Mode,
    /// `auto`: below this share of packets with the interface's own
    /// addresses, mirror mode.
    pub mirror_share: f32,
    /// Overrides of the inferred gateway (empty = infer).
    pub gateways: Vec<GatewaySpec>,
    /// Exactly these networks are local (empty = infer).
    pub local_nets: Vec<Cidr>,
}

impl Default for NetConfig {
    fn default() -> Self {
        NetConfig {
            mode: Mode::Auto,
            mirror_share: MIRROR_SHARE,
            gateways: Vec::new(),
            local_nets: Vec::new(),
        }
    }
}

/// Which networks are local.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct LocalNets {
    /// `--local-net`: when set, exactly these (and link-local / loopback).
    pub explicit: Vec<Cidr>,
    /// Learned from DHCP leases (address + mask).
    pub learned: Vec<Cidr>,
    /// IPv4 addresses named by ARP (on the link by definition).
    pub arp: HashSet<[u8; 4]>,
    /// On-link subnets besides ARP and DHCP (rc8): the interface's
    /// prefixes, `--local-net` in mirror mode, or the inferred ones.
    pub on_link: Vec<Cidr>,
}

const V6_LOOPBACK: [u8; 16] = [0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1];

fn link_local(ip: &[u8; 16], v6: bool) -> bool {
    if v6 {
        (ip[0] == 0xfe && ip[1] & 0xc0 == 0x80) || *ip == V6_LOOPBACK
    } else {
        (ip[0] == 169 && ip[1] == 254) || ip[0] == 127
    }
}

impl LocalNets {
    pub fn explicit(nets: Vec<Cidr>) -> LocalNets {
        LocalNets {
            explicit: nets,
            ..LocalNets::default()
        }
    }

    /// `ip` is on a local network (LAN), not the Internet. Multicast is
    /// the caller's business.
    pub fn is_local(&self, ip: &[u8; 16], v6: bool) -> bool {
        if link_local(ip, v6) {
            return true;
        }
        if !self.explicit.is_empty() {
            return self.explicit.iter().any(|c| c.contains(ip, v6));
        }
        crate::classifier::is_private(ip, v6)
            || (!v6 && self.arp.contains(&[ip[0], ip[1], ip[2], ip[3]]))
            || self.learned.iter().any(|c| c.contains(ip, v6))
    }

    /// `ip` is on the capture interface's link (rc8): its MAC is its own.
    /// Everything else is reached through a router and carries the
    /// router's MAC.
    ///
    /// Until the on-link subnets are known (the first second of a replay,
    /// a capture with nothing to infer from) every local address counts.
    pub fn is_on_link(&self, ip: &[u8; 16], v6: bool) -> bool {
        if self.on_link.is_empty() {
            return self.is_local(ip, v6);
        }
        link_local(ip, v6)
            || (!v6 && self.arp.contains(&[ip[0], ip[1], ip[2], ip[3]]))
            || self.learned.iter().any(|c| c.contains(ip, v6))
            || self.on_link.iter().any(|c| c.contains(ip, v6))
    }

    /// `a` and `b` are on the same link (rc9): both on-link and inside one
    /// on-link subnet (or both named by ARP). Traffic between them never
    /// passes the gateway. Until the on-link subnets are known: both local
    /// and in the same /24 (IPv6 /64).
    pub fn same_link(&self, a: &[u8; 16], b: &[u8; 16], v6: bool) -> bool {
        if self.on_link.is_empty() {
            let n = if v6 { 8 } else { 3 };
            return self.is_local(a, v6) && self.is_local(b, v6) && a[..n] == b[..n];
        }
        if !self.is_on_link(a, v6) || !self.is_on_link(b, v6) {
            return false;
        }
        let both = |c: &Cidr| c.contains(a, v6) && c.contains(b, v6);
        let arp = |x: &[u8; 16]| !v6 && self.arp.contains(&[x[0], x[1], x[2], x[3]]);
        self.on_link.iter().any(both)
            || self.learned.iter().any(both)
            || (arp(a) && arp(b))
            || (link_local(a, v6) && link_local(b, v6))
    }

    /// The networks as text (explicit ones, else the learned ones).
    pub fn describe(&self) -> Vec<String> {
        if !self.explicit.is_empty() {
            return self.explicit.iter().map(|c| c.to_string()).collect();
        }
        self.learned.iter().map(|c| c.to_string()).collect()
    }
}

thread_local! {
    static CURRENT: RefCell<Option<LocalNets>> = const { RefCell::new(None) };
}

/// The viewer thread's local networks (from the feed's snapshot); `None`
/// goes back to the private ranges. Thread-local, so tests stay apart.
pub fn set_thread_nets(n: Option<LocalNets>) {
    CURRENT.with(|c| *c.borrow_mut() = n);
}

/// `ip` is LAN under this thread's local networks (private ranges when
/// none were set).
pub fn is_lan(ip: &[u8; 16], v6: bool) -> bool {
    CURRENT.with(|c| match &*c.borrow() {
        Some(n) => n.is_local(ip, v6),
        None => crate::classifier::is_private(ip, v6),
    })
}

/// `ip` is on the link under this thread's networks (rc8); without a
/// snapshot every private address counts as on the link (as before).
pub fn on_link(ip: &[u8; 16], v6: bool) -> bool {
    CURRENT.with(|c| match &*c.borrow() {
        Some(n) => n.is_on_link(ip, v6),
        None => crate::classifier::is_private(ip, v6),
    })
}

/// `a` and `b` share a link under this thread's networks (rc9); without a
/// snapshot: both private and in the same /24 (IPv6 /64).
pub fn same_link(a: &[u8; 16], b: &[u8; 16], v6: bool) -> bool {
    CURRENT.with(|c| match &*c.borrow() {
        Some(n) => n.same_link(a, b, v6),
        None => LocalNets::default().same_link(a, b, v6),
    })
}

/// What made a MAC a gateway (shown in its info card).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Gateway {
    pub mac: Option<[u8; 6]>,
    /// Its addresses: the DHCP router option, ARP bindings, or the
    /// override.
    pub ips: Vec<IpAddr>,
    /// Distinct off-subnet addresses reached through this MAC.
    pub off_subnet: u32,
    /// A DHCP lease names one of its addresses as the router.
    pub dhcp: bool,
    /// ARP binds that router address to this MAC.
    pub arp: bool,
    /// Given with `--gateway` / `[capture] gateway`.
    pub forced: bool,
    /// The gateway of the interface's default route (host mode, rc8).
    pub route: bool,
}

impl Gateway {
    pub fn has_ip(&self, ip: &[u8; 16], v6: bool) -> bool {
        let k = norm(ip, v6);
        self.ips.iter().any(|a| key(a) == k)
    }
}

/// What the viewer needs to know.
#[derive(Clone, Debug, Default)]
pub struct NetSnapshot {
    pub requested: Mode,
    pub active: Active,
    pub why: Why,
    /// Share of the window's packets with the interface's own addresses
    /// (replay: of the dominant address), when measured.
    pub share: Option<f32>,
    pub threshold: f32,
    pub gateways: Vec<Gateway>,
    pub nets: LocalNets,
    /// Counts up with every publication.
    pub generation: u64,
}

impl NetSnapshot {
    pub fn mirror(&self) -> bool {
        self.active == Active::Mirror
    }

    /// The gateway with this MAC or address.
    pub fn gateway_of(&self, ip: &[u8; 16], v6: bool, mac: Option<&[u8; 6]>) -> Option<&Gateway> {
        self.gateways.iter().find(|g| {
            g.has_ip(ip, v6) || (mac.is_some() && g.mac.is_some() && g.mac.as_ref() == mac)
        })
    }

    /// One line for logs and `diag`: "mirror (the interface has no address)".
    pub fn describe(&self) -> String {
        let mut s = format!("{} ({}", self.active.id(), self.why.english());
        if let Some(sh) = self.share {
            s.push_str(&format!(", {:.1} %", sh * 100.0));
        }
        s.push(')');
        s
    }
}

/// The handle the classifier publishes through and the viewer reads.
pub type Shared = Arc<Mutex<NetSnapshot>>;

pub fn shared() -> Shared {
    Arc::new(Mutex::new(NetSnapshot::default()))
}

/// Where the source sits.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Vantage {
    /// A live interface (its addresses may be empty).
    Interface,
    /// A replay: no interface.
    Replay,
    /// The synthetic demo.
    Demo,
}

fn key(ip: &IpAddr) -> ([u8; 16], bool) {
    match ip {
        IpAddr::V4(a) => {
            let mut k = [0u8; 16];
            k[..4].copy_from_slice(&a.octets());
            (k, false)
        }
        IpAddr::V6(a) => (a.octets(), true),
    }
}

fn norm(ip: &[u8; 16], v6: bool) -> ([u8; 16], bool) {
    let mut k = [0u8; 16];
    if v6 {
        k = *ip;
    } else {
        k[..4].copy_from_slice(&ip[..4]);
    }
    (k, v6)
}

fn to_ip(ip: &[u8; 16], v6: bool) -> IpAddr {
    if v6 {
        IpAddr::from(*ip)
    } else {
        IpAddr::from([ip[0], ip[1], ip[2], ip[3]])
    }
}

fn unicast_mac(m: &[u8; 6]) -> bool {
    *m != [0; 6] && m[0] & 1 == 0
}

fn multicast_ip(ip: &[u8; 16], v6: bool) -> bool {
    if v6 {
        ip[0] == 0xff
    } else {
        (224..=239).contains(&ip[0]) || ip[..4] == [255, 255, 255, 255]
    }
}

fn unspecified(ip: &[u8; 16]) -> bool {
    ip.iter().all(|&b| b == 0)
}

fn insert_bounded<K: std::hash::Hash + Eq, V>(m: &mut HashMap<K, V>, max: usize, k: K, v: V) {
    if m.len() >= max && !m.contains_key(&k) {
        return;
    }
    m.insert(k, v);
}

/// The packet-level model (lives in the classifier).
pub struct NetModel {
    cfg: NetConfig,
    vantage: Vantage,
    own: Vec<([u8; 16], bool)>,
    win_start: Option<u64>,
    win_total: u64,
    win_own: u64,
    /// Replay: unicast packets per address in the window.
    win_addrs: HashMap<([u8; 16], bool), u64>,
    win_unicast: u64,
    /// The largest count in `win_addrs`.
    win_top: u64,
    active: Active,
    why: Why,
    share: Option<f32>,
    nets: LocalNets,
    arp_bind: HashMap<[u8; 4], [u8; 6]>,
    /// Local addresses per MAC from IP packets (at most [`MAC_ADDRS`]).
    mac_ips: HashMap<[u8; 6], Vec<([u8; 16], bool)>>,
    /// The interface's own subnets (live capture, rc8).
    iface_nets: Vec<Cidr>,
    /// Source time of the first and the latest packet (rc9 warm-up).
    first_ts: Option<u64>,
    last_ts: Option<u64>,
    /// The routing table's gateways of the interface (live capture).
    routes: Vec<IpAddr>,
    routers: Vec<[u8; 4]>,
    votes: HashSet<([u8; 6], [u8; 16], bool)>,
    vote_count: HashMap<[u8; 6], u32>,
    dirty: bool,
    last_publish: Option<u64>,
    generation: u64,
    shared: Option<Shared>,
}

impl Default for NetModel {
    fn default() -> Self {
        NetModel::new(NetConfig::default(), Vantage::Replay, &[])
    }
}

impl NetModel {
    pub fn new(cfg: NetConfig, vantage: Vantage, own: &[IpAddr]) -> NetModel {
        let mut m = NetModel {
            nets: LocalNets::explicit(cfg.local_nets.clone()),
            cfg,
            vantage,
            own: own.iter().map(key).collect(),
            win_start: None,
            win_total: 0,
            win_own: 0,
            win_addrs: HashMap::new(),
            win_unicast: 0,
            win_top: 0,
            active: Active::Host,
            why: Why::Learning,
            share: None,
            arp_bind: HashMap::new(),
            mac_ips: HashMap::new(),
            iface_nets: Vec::new(),
            first_ts: None,
            last_ts: None,
            routes: Vec::new(),
            routers: Vec::new(),
            votes: HashSet::new(),
            vote_count: HashMap::new(),
            dirty: true,
            last_publish: None,
            generation: 0,
            shared: None,
        };
        m.initial_mode();
        // `--local-net` makes the on-link networks known from the start.
        m.refresh_on_link();
        m
    }

    fn initial_mode(&mut self) {
        (self.active, self.why) = match (self.cfg.mode, self.vantage) {
            (Mode::Host, _) => (Active::Host, Why::Forced),
            (Mode::Mirror, _) => (Active::Mirror, Why::Forced),
            (Mode::Auto, Vantage::Demo) => (Active::Host, Why::Demo),
            (Mode::Auto, Vantage::Interface) if self.own.is_empty() => {
                (Active::Mirror, Why::NoAddress)
            }
            (Mode::Auto, _) => (Active::Host, Why::Learning),
        };
    }

    pub fn config(&self) -> &NetConfig {
        &self.cfg
    }

    /// The interface's addresses changed (or became known).
    pub fn set_vantage(&mut self, vantage: Vantage, own: &[IpAddr]) {
        self.vantage = vantage;
        self.own = own.iter().map(key).collect();
        self.win_start = None;
        self.win_total = 0;
        self.win_own = 0;
        self.win_addrs.clear();
        self.win_unicast = 0;
        self.win_top = 0;
        self.share = None;
        self.initial_mode();
        self.dirty = true;
    }

    /// The interface's own subnets (from its addresses and prefix
    /// lengths): the on-link networks of a live capture.
    pub fn set_iface_nets(&mut self, nets: Vec<Cidr>) {
        self.iface_nets = nets;
        self.refresh_on_link();
        self.dirty = true;
    }

    /// The gateways of the interface's default routes (host mode labels
    /// the gateway with them).
    pub fn set_routes(&mut self, routes: Vec<IpAddr>) {
        self.routes = routes;
        self.dirty = true;
    }

    pub fn set_shared(&mut self, s: Shared) {
        self.shared = Some(s);
        self.dirty = true;
    }

    pub fn active(&self) -> Active {
        self.active
    }

    pub fn mirror(&self) -> bool {
        self.active == Active::Mirror
    }

    pub fn is_local(&self, ip: &[u8; 16], v6: bool) -> bool {
        self.nets.is_local(ip, v6)
    }

    /// On the capture interface's link (rc8): only such an address is
    /// paired with its packets' source MAC.
    pub fn is_on_link(&self, ip: &[u8; 16], v6: bool) -> bool {
        self.nets.is_on_link(ip, v6)
    }

    /// The on-link networks are known (rc9): the interface's prefixes,
    /// `--local-net`, or inferred ones. Until then the Watcher does not
    /// judge source addresses.
    ///
    /// Given networks are known at once; inferred ones only after the
    /// first evaluation window ([`WINDOW_NS`] of source time): early on a
    /// router's MAC may have carried a single routed address only and look
    /// like a host.
    pub fn link_known(&self) -> bool {
        if !self.iface_nets.is_empty() || !self.cfg.local_nets.is_empty() {
            return true;
        }
        let settled = match (self.first_ts, self.last_ts) {
            (Some(a), Some(b)) => b.saturating_sub(a) >= WINDOW_NS,
            _ => false,
        };
        settled && !self.nets.on_link.is_empty()
    }

    /// A router's MAC: it carries off-subnet traffic, is a given or DHCP
    /// gateway, or ARP binds it to an address other than `ip`.
    fn router_mac(&self, mac: &[u8; 6], ip: Option<[u8; 4]>) -> bool {
        self.vote_count.get(mac).is_some_and(|n| *n > 0)
            || self
                .cfg
                .gateways
                .iter()
                .any(|g| matches!(g, GatewaySpec::Mac(m) if m == mac))
            || self
                .routers
                .iter()
                .any(|r| self.arp_bind.get(r) == Some(mac) && Some(*r) != ip)
            || self
                .arp_bind
                .iter()
                .any(|(a, m)| m == mac && Some(*a) != ip)
    }

    /// Recompute the on-link subnets (rc8).
    fn refresh_on_link(&mut self) {
        let nets = self.on_link_nets();
        if nets != self.nets.on_link {
            self.nets.on_link = nets;
            self.dirty = true;
        }
    }

    fn on_link_nets(&self) -> Vec<Cidr> {
        if !self.iface_nets.is_empty() {
            self.iface_nets.clone()
        } else if !self.cfg.local_nets.is_empty() {
            // `--local-net` (mirror mode, a replay): the configured networks.
            self.cfg.local_nets.clone()
        } else {
            let mut v: Vec<Cidr> = Vec::new();
            for (mac, addrs) in &self.mac_ips {
                let v4: Vec<&[u8; 16]> = addrs.iter().filter(|a| !a.1).map(|a| &a.0).collect();
                if let [a] = v4[..]
                    && !self.router_mac(mac, Some([a[0], a[1], a[2], a[3]]))
                {
                    v.push(Cidr::new(*a, false, 24));
                }
                let mut p6: Vec<[u8; 8]> = addrs
                    .iter()
                    .filter(|a| a.1 && !link_local(&a.0, true))
                    .map(|a| {
                        let mut p = [0u8; 8];
                        p.copy_from_slice(&a.0[..8]);
                        p
                    })
                    .collect();
                p6.sort();
                p6.dedup();
                if let [p] = p6[..]
                    && !self.router_mac(mac, None)
                {
                    let mut a = [0u8; 16];
                    a[..8].copy_from_slice(&p);
                    v.push(Cidr::new(a, true, 64));
                }
            }
            v.sort_by_key(|c| (c.v6, c.addr, c.len));
            v.dedup();
            v.truncate(NETS_MAX * 4);
            v
        }
    }

    fn is_own(&self, ip: &[u8; 16], v6: bool) -> bool {
        let k = norm(ip, v6);
        self.own.contains(&k)
    }

    /// Count one parsed packet.
    pub fn observe(&mut self, p: &Packet<'_>, ts: u64) {
        // A clock that jumps back (a looped replay) keeps the warm-up done.
        self.first_ts.get_or_insert(ts);
        self.last_ts = Some(self.last_ts.map_or(ts, |t| t.max(ts)));
        match p.l3 {
            L3::Arp => self.arp(p),
            L3::Ipv4 | L3::Ipv6 => self.ip(p),
            _ => return,
        }
        self.window(p, ts);
        if self
            .last_publish
            .is_none_or(|t| ts >= t.saturating_add(S) || ts < t)
        {
            self.publish(ts);
        }
    }

    fn arp(&mut self, p: &Packet<'_>) {
        let a = &p.arp;
        for ip in [a.sender_ip, a.target_ip] {
            if ip != [0; 4]
                && ip != [255; 4]
                && self.nets.arp.len() < ARP_MAX
                && self.nets.arp.insert(ip)
            {
                self.dirty = true;
            }
        }
        if a.sender_ip != [0; 4] && unicast_mac(&a.sender_mac) {
            insert_bounded(&mut self.arp_bind, ARP_MAX, a.sender_ip, a.sender_mac);
        }
    }

    fn ip(&mut self, p: &Packet<'_>) {
        let v6 = p.is_v6();
        if !v6 && p.l4 == L4::Udp && matches!((p.sport, p.dport), (67, 68) | (67, 67)) {
            self.dhcp(p.payload);
        }
        if !p.has_eth {
            return;
        }
        let src_local = self.nets.is_local(&p.src_ip, v6);
        let dst_local = self.nets.is_local(&p.dst_ip, v6);
        // Local addresses per MAC: a host sends from one, a router from
        // many (the on-link inference and the gateway's own address).
        for (ip, mac, local) in [
            (&p.src_ip, &p.src_mac, src_local),
            (&p.dst_ip, &p.dst_mac, dst_local),
        ] {
            if !local || unspecified(ip) || multicast_ip(ip, v6) || !unicast_mac(mac) {
                continue;
            }
            if !v6 && ip[..4] == [255; 4] {
                continue;
            }
            let k = norm(ip, v6);
            let full = self.mac_ips.len() >= ARP_MAX;
            match self.mac_ips.get_mut(mac) {
                Some(a) => {
                    if a.len() < MAC_ADDRS && !a.contains(&k) {
                        a.push(k);
                        self.dirty = true;
                    }
                }
                None if !full => {
                    self.mac_ips.insert(*mac, vec![k]);
                    self.dirty = true;
                }
                None => {}
            }
        }
        // The MAC behind which off-subnet addresses are reached.
        for (ip, mac, local) in [
            (&p.dst_ip, &p.dst_mac, dst_local),
            (&p.src_ip, &p.src_mac, src_local),
        ] {
            if local || multicast_ip(ip, v6) || unspecified(ip) || !unicast_mac(mac) {
                continue;
            }
            if self.votes.len() < VOTES_MAX && self.votes.insert((*mac, norm(ip, v6).0, v6)) {
                *self.vote_count.entry(*mac).or_insert(0) += 1;
                self.dirty = true;
            }
        }
    }

    /// DHCP OFFER / ACK: the lease's subnet and the router option.
    fn dhcp(&mut self, d: &[u8]) {
        if d.len() < 240 || d[0] != 2 || d[236..240] != [0x63, 0x82, 0x53, 0x63] {
            return;
        }
        let yi = [d[16], d[17], d[18], d[19]];
        let (mut ty, mut mask, mut router) = (0u8, None, None);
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
            let Some(&l) = d.get(o + 1) else { break };
            let Some(v) = d.get(o + 2..o + 2 + l as usize) else {
                break;
            };
            match t {
                53 if !v.is_empty() => ty = v[0],
                1 if v.len() == 4 => mask = Some(u32::from_be_bytes([v[0], v[1], v[2], v[3]])),
                3 if v.len() >= 4 => router = Some([v[0], v[1], v[2], v[3]]),
                _ => {}
            }
            o += 2 + l as usize;
        }
        if !matches!(ty, 2 | 5) {
            return;
        }
        if let Some(m) = mask
            && yi != [0; 4]
            && m.leading_ones() + m.trailing_zeros() == 32
            && (8..=30).contains(&m.leading_ones())
        {
            let mut a = [0u8; 16];
            a[..4].copy_from_slice(&yi);
            let c = Cidr::new(a, false, m.leading_ones() as u8);
            if !self.nets.learned.contains(&c) && self.nets.learned.len() < NETS_MAX {
                self.nets.learned.push(c);
                self.dirty = true;
            }
        }
        if let Some(r) = router
            && r != [0; 4]
            && !self.routers.contains(&r)
            && self.routers.len() < ROUTERS_MAX
        {
            self.routers.push(r);
            self.dirty = true;
        }
    }

    fn window(&mut self, p: &Packet<'_>, ts: u64) {
        let start = *self.win_start.get_or_insert(ts);
        // A clock that jumps back (a looped replay) starts a new window too.
        if ts >= start.saturating_add(WINDOW_NS) || ts < start {
            self.decide();
            self.win_start = Some(ts);
            self.win_total = 0;
            self.win_own = 0;
            self.win_addrs.clear();
            self.win_unicast = 0;
            self.win_top = 0;
        }
        let (a, b, v6) = match p.l3 {
            L3::Arp => {
                let mut s = [0u8; 16];
                let mut t = [0u8; 16];
                s[..4].copy_from_slice(&p.arp.sender_ip);
                t[..4].copy_from_slice(&p.arp.target_ip);
                (s, t, false)
            }
            _ => (p.src_ip, p.dst_ip, p.is_v6()),
        };
        self.win_total += 1;
        if self.is_own(&a, v6) || self.is_own(&b, v6) {
            self.win_own += 1;
        }
        if self.vantage == Vantage::Replay
            && p.l3 != L3::Arp
            && !multicast_ip(&b, v6)
            && !p.l2_bcast
            && !p.l2_mcast
        {
            self.win_unicast += 1;
            for ip in [a, b] {
                if !unspecified(&ip) {
                    let k = norm(&ip, v6);
                    let n = if let Some(n) = self.win_addrs.get_mut(&k) {
                        *n += 1;
                        *n
                    } else if self.win_addrs.len() < DOMINANCE_MAX {
                        self.win_addrs.insert(k, 1);
                        1
                    } else {
                        0
                    };
                    self.win_top = self.win_top.max(n);
                }
            }
        }
        if self.win_total >= MIN_PACKETS {
            self.decide();
        }
    }

    /// Evaluate the current window (auto only).
    fn decide(&mut self) {
        if self.cfg.mode != Mode::Auto || self.win_total < MIN_PACKETS {
            return;
        }
        let before = (self.active, self.why);
        match self.vantage {
            Vantage::Demo => return,
            Vantage::Interface if self.own.is_empty() => return,
            Vantage::Interface => {
                let share = self.win_own as f32 / self.win_total as f32;
                self.share = Some(share);
                (self.active, self.why) = if share < self.cfg.mirror_share {
                    (Active::Mirror, Why::QuietAddress)
                } else {
                    (Active::Host, Why::OwnTraffic)
                };
            }
            Vantage::Replay => {
                if self.win_unicast < MIN_PACKETS / 2 {
                    return;
                }
                let share = self.win_top as f32 / self.win_unicast as f32;
                self.share = Some(share);
                (self.active, self.why) = if share >= HOST_DOMINANCE {
                    (Active::Host, Why::Dominant)
                } else {
                    (Active::Mirror, Why::NoDominant)
                };
            }
        }
        if before != (self.active, self.why) {
            self.dirty = true;
            self.last_publish = None;
        }
    }

    /// The gateways: the overrides, else the inference.
    pub fn gateways(&self) -> Vec<Gateway> {
        if !self.cfg.gateways.is_empty() {
            return self.cfg.gateways.iter().map(|g| self.forced(g)).collect();
        }
        if self.active == Active::Host && !self.routes.is_empty() {
            return self.routes.iter().map(|r| self.routed(*r)).collect();
        }
        let mut c: Vec<([u8; 6], u32)> = self
            .vote_count
            .iter()
            .filter(|(_, n)| **n >= GW_MIN_DESTS)
            .map(|(m, n)| (*m, *n))
            .collect();
        c.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
        let top = c.first().map_or(0, |x| x.1);
        let mut out: Vec<Gateway> = c
            .into_iter()
            .filter(|(_, n)| *n as f32 >= top as f32 * GW_SECOND_SHARE)
            .take(GW_MAX)
            .map(|(m, n)| self.inferred(m, n))
            .collect();
        // A DHCP router whose ARP binding is seen is a gateway even before
        // traffic through it was counted.
        for r in &self.routers {
            if let Some(m) = self.arp_bind.get(r)
                && !out.iter().any(|g| g.mac == Some(*m))
                && out.len() < GW_MAX
            {
                out.push(self.inferred(*m, self.vote_count.get(m).copied().unwrap_or(0)));
            }
        }
        out
    }

    /// A gateway of the routing table: its MAC from the ARP binding, else
    /// the MAC that carries the most off-subnet traffic (one IPv4 route).
    fn routed(&self, ip: IpAddr) -> Gateway {
        let bound = match ip {
            IpAddr::V4(a) => self.arp_bind.get(&a.octets()).copied(),
            IpAddr::V6(_) => None,
        };
        let (k, v6) = key(&ip);
        let mac = bound.or_else(|| self.only_mac_of(&k, v6)).or_else(|| {
            let v4_routes = self.routes.iter().filter(|r| r.is_ipv4()).count();
            (ip.is_ipv4() && v4_routes == 1)
                .then(|| {
                    self.vote_count
                        .iter()
                        .max_by_key(|(m, n)| (**n, std::cmp::Reverse(**m)))
                        .map(|(m, _)| *m)
                })
                .flatten()
        });
        Gateway {
            mac,
            ips: vec![ip],
            off_subnet: mac
                .and_then(|m| self.vote_count.get(&m).copied())
                .unwrap_or(0),
            dhcp: matches!(ip, IpAddr::V4(a) if self.routers.contains(&a.octets())),
            arp: bound.is_some(),
            route: true,
            forced: false,
        }
    }

    /// The MAC an address was seen with, preferring one that sends from no
    /// other address.
    fn only_mac_of(&self, k: &[u8; 16], v6: bool) -> Option<[u8; 6]> {
        self.mac_ips
            .iter()
            .filter(|(_, a)| a.contains(&(*k, v6)))
            .map(|(m, a)| (a.len() > 1, *m))
            .min()
            .map(|(_, m)| m)
    }

    /// The gateway's own address among the addresses its MAC was seen
    /// with: an on-link one (never a host behind it).
    fn own_addr(&self, mac: &[u8; 6]) -> Option<IpAddr> {
        self.mac_ips.get(mac).and_then(|a| {
            a.iter()
                .find(|(k, v6)| !link_local(k, *v6) && self.nets.is_on_link(k, *v6))
                .map(|(k, v6)| to_ip(k, *v6))
        })
    }

    fn inferred(&self, mac: [u8; 6], n: u32) -> Gateway {
        let mut g = Gateway {
            mac: Some(mac),
            off_subnet: n,
            ..Gateway::default()
        };
        for r in &self.routers {
            if self.arp_bind.get(r) == Some(&mac) {
                g.dhcp = true;
                g.arp = true;
                g.ips.push(IpAddr::from(*r));
            }
        }
        if g.ips.is_empty() {
            // A router address whose binding was not seen: an on-link
            // address of its MAC, never a routed host behind it.
            if let Some(ip) = self.own_addr(&mac) {
                g.ips.push(ip);
            }
            let mut bound: Vec<&[u8; 4]> = self
                .arp_bind
                .iter()
                .filter(|(_, m)| **m == mac)
                .map(|(ip, _)| ip)
                .collect();
            bound.sort();
            if let Some(ip) = bound.first() {
                g.arp = true;
                let ip = IpAddr::from(**ip);
                if !g.ips.contains(&ip) {
                    g.ips.insert(0, ip);
                }
            }
            g.dhcp = g
                .ips
                .iter()
                .any(|ip| matches!(ip, IpAddr::V4(a) if self.routers.contains(&a.octets())));
        }
        g
    }

    fn forced(&self, spec: &GatewaySpec) -> Gateway {
        let mut g = Gateway {
            forced: true,
            ..Gateway::default()
        };
        match spec {
            GatewaySpec::Mac(m) => {
                g.mac = Some(*m);
                g.off_subnet = self.vote_count.get(m).copied().unwrap_or(0);
                if let Some(ip) = self.own_addr(m) {
                    g.ips.push(ip);
                }
            }
            GatewaySpec::Ip(ip) => {
                g.ips.push(*ip);
                let (k, v6) = key(ip);
                g.mac = match ip {
                    IpAddr::V4(a) => self.arp_bind.get(&a.octets()).copied(),
                    IpAddr::V6(_) => None,
                }
                .or_else(|| self.only_mac_of(&k, v6));
                g.off_subnet = g
                    .mac
                    .and_then(|m| self.vote_count.get(&m).copied())
                    .unwrap_or(0);
            }
        }
        g
    }

    pub fn snapshot(&self) -> NetSnapshot {
        NetSnapshot {
            requested: self.cfg.mode,
            active: self.active,
            why: self.why,
            share: self.share,
            threshold: self.cfg.mirror_share,
            gateways: self.gateways(),
            nets: LocalNets {
                on_link: self.on_link_nets(),
                ..self.nets.clone()
            },
            generation: self.generation,
        }
    }

    /// Publish to the shared handle (when something changed).
    pub fn publish(&mut self, ts: u64) {
        self.last_publish = Some(ts);
        if !self.dirty {
            return;
        }
        self.refresh_on_link();
        self.dirty = false;
        self.generation += 1;
        if let Some(s) = &self.shared {
            let snap = self.snapshot();
            if let Ok(mut g) = s.lock() {
                *g = snap;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cidr_parse_and_contains() {
        let c = Cidr::parse("10.20.0.0/16").unwrap();
        let mut ip = [0u8; 16];
        ip[..4].copy_from_slice(&[10, 20, 99, 1]);
        assert!(c.contains(&ip, false));
        ip[1] = 21;
        assert!(!c.contains(&ip, false));
        assert_eq!(
            Cidr::parse("10.20.30.40/24").unwrap().to_string(),
            "10.20.30.0/24"
        );
        assert_eq!(Cidr::parse("198.51.100.7").unwrap().len, 32);
        let v6 = Cidr::parse("2001:db8:1::/48").unwrap();
        let a: std::net::Ipv6Addr = "2001:db8:1:2::9".parse().unwrap();
        assert!(v6.contains(&a.octets(), true));
        assert!(!v6.contains(&ip, false));
        assert!(Cidr::parse("10.0.0.0/33").is_none());
        assert!(Cidr::parse("nonsense").is_none());
        assert_eq!(
            GatewaySpec::parse("02:00:5e:10:00:01"),
            Some(GatewaySpec::Mac([2, 0, 0x5e, 0x10, 0, 1]))
        );
        assert!(matches!(
            GatewaySpec::parse("10.0.0.1"),
            Some(GatewaySpec::Ip(_))
        ));
        assert!(GatewaySpec::parse("02:00").is_none());
        assert_eq!(Mode::parse("Mirror"), Some(Mode::Mirror));
    }

    #[test]
    fn explicit_local_nets_replace_the_private_ranges() {
        let mut ip = [0u8; 16];
        ip[..4].copy_from_slice(&[198, 51, 100, 7]);
        let mut n = LocalNets::default();
        assert!(!n.is_local(&ip, false));
        n.arp.insert([198, 51, 100, 7]);
        assert!(n.is_local(&ip, false), "ARP names on-link addresses");
        let e = LocalNets::explicit(vec![Cidr::parse("198.51.100.0/24").unwrap()]);
        assert!(e.is_local(&ip, false));
        let mut p = [0u8; 16];
        p[..4].copy_from_slice(&[192, 168, 1, 1]);
        assert!(
            !e.is_local(&p, false),
            "outside the explicit nets: Internet"
        );
        p[..4].copy_from_slice(&[169, 254, 1, 1]);
        assert!(e.is_local(&p, false), "link-local stays local");
        // Thread-local: set, read, reset.
        set_thread_nets(Some(e));
        assert!(is_lan(&ip, false));
        set_thread_nets(None);
        assert!(!is_lan(&ip, false));
    }
}
