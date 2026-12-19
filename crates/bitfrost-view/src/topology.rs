//! Topology map (SCENES 4.3): a hologram table with everything the capture
//! has seen – the LAN on the left half, the Internet on the right, the
//! gateway between them.
//!
//! - Nothing vanishes: every host seen stays as a persistent object. A host
//!   without packets for [`IDLE_S`] dims and its label says "last seen".
//! - LAN side: hosts grouped by subnet (IPv4 /24, IPv6 /64). The gateway –
//!   the MAC address that carries the Internet traffic – is the hub of its
//!   subnet; other subnets are rings of their own. Only an on-link host is
//!   paired with its MAC (rc8): a private subnet reached through the router
//!   arrives with the router's MAC, so its hosts are keyed by address and
//!   drawn as a group "behind the gateway". The gateway is labelled with
//!   the routing table's gateway address (mirror mode: the inferred one)
//!   and its own MAC, never with an address of a host behind it. Switches appear only
//!   when they announce themselves (LLDP, CDP, STP bridge PDUs), never
//!   inferred from traffic. A device is named by the user's name, its mDNS /
//!   DHCP host name or its OUI vendor (else its address).
//! - Internet side: remote hosts grouped by a key that cycles (key O):
//!   provider (ASN from the bundled DB-IP snapshot), owner (DNS / TLS SNI
//!   suffix through a curated table) and top-level domain. Anything without
//!   a data source for the key goes to the "unknown" group: a group is never
//!   guessed. Groups are placed by the hash of their key.
//! - Edges are real flows: thickness from throughput (log scale), colour by
//!   class; multicast / broadcast is a dashed line to its group address.
//!   An edge fades when its flow ends (FIN / RST or [`EDGE_IDLE_S`] without
//!   a packet); its hosts stay.
//! - An anomaly's culprit (from the incident evidence, the same as the
//!   flocks' predator) is drawn red with a pulsing ring; a new device
//!   (Watcher NewDevice) has a flashing frame, a device back after an
//!   absence an orange ring.
//! - The layout is deterministic (subnet rings around the gateway, groups by
//!   key hash, hosts by address order); positions glide to their place when
//!   the set changes, nothing jitters.

use std::collections::{BTreeMap, BTreeSet};

use bitfrost_core::watch::{self, Culprit, Detector};
use bitfrost_core::{Event, FlowRecord, NameKind, Palette, VisualClass, classify, flags, kind};
use glam::Vec3;

use crate::camera::OrbitCam;
use crate::gpu::GpuCtx;
use crate::hosts::{HostDir, HostName};
use crate::hud::TextBatch;
use crate::labelstyle::{self, LabelCtx};
use crate::origin::Origin;
use crate::planetarium::mix;
use crate::prims::{PrimGpu, Prims, Style};
use crate::renderer::{Draw3d, GpuShared};
use crate::scene::{
    CameraHint, Element, Icon, LegendItem, Scene, Section, class_items, hud_items, panel_items,
};
use crate::ui::Ui;
use bitfrost_core::markup as mk;

/// A host without packets for this long is idle (dimmed, "last seen").
pub const IDLE_S: f64 = 30.0;
/// A flow without packets for this long has ended (its edge fades).
pub const EDGE_IDLE_S: f64 = 15.0;
pub const EDGE_FADE_S: f64 = 2.0;
/// Throughput is counted over this many whole seconds.
pub const RATE_WINDOW_S: i64 = 2;
/// An anomaly's culprit stays red this long after its last note or marked
/// packet; a new device flashes, a returning one has its ring this long.
pub const ALERT_HOLD_S: f64 = 12.0;
pub const NEW_FLASH_S: f64 = 12.0;
pub const RETURN_RING_S: f64 = 12.0;
/// Hosts and edges drawn at most; beyond, every N-th in key order.
pub const HOSTS_MAX: usize = 4_096;
pub const EDGES_MAX: usize = 4_000;
pub const PRIM_CAP: usize = 65_536;
/// Positions approach their target at this rate (1/s).
const GLIDE: f32 = 4.0;
const FOV_Y: f32 = 40.0;
/// Distance between neighbours on a subnet ring.
const RING_STEP: f32 = 0.16;
/// The gateway's subnet: an arc on the LAN half, from this angle to its
/// mirror image (radians from +x).
const ARC_FROM: f32 = 1.85;
const ARC_TO: f32 = std::f32::consts::TAU - 1.85;
const GW_R0: f32 = 1.0;
pub const LABEL_PX: f32 = 90.0;
pub const LABELS_MIN: usize = 2;
pub const LABELS_MAX: usize = 10;
/// Group labels at most.
pub const GROUP_LABELS: usize = 8;

/// Objects and effects of the map (legend coverage).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TopoElem {
    Halves,
    Gateway,
    LanHost,
    Subnet,
    Switch,
    NetHost,
    GroupProvider,
    GroupOwner,
    GroupTld,
    Unknown,
    Multicast,
    Edge,
    EdgeThickness,
    EdgeFade,
    Idle,
    Alert,
    NewDevice,
    Returned,
    Glide,
    Labels,
    Sampling,
    Attribution,
    DemoProviders,
}

impl TopoElem {
    pub const ALL: [TopoElem; 23] = [
        TopoElem::Halves,
        TopoElem::Gateway,
        TopoElem::LanHost,
        TopoElem::Subnet,
        TopoElem::Switch,
        TopoElem::NetHost,
        TopoElem::GroupProvider,
        TopoElem::GroupOwner,
        TopoElem::GroupTld,
        TopoElem::Unknown,
        TopoElem::Multicast,
        TopoElem::Edge,
        TopoElem::EdgeThickness,
        TopoElem::EdgeFade,
        TopoElem::Idle,
        TopoElem::Alert,
        TopoElem::NewDevice,
        TopoElem::Returned,
        TopoElem::Glide,
        TopoElem::Labels,
        TopoElem::Sampling,
        TopoElem::Attribution,
        TopoElem::DemoProviders,
    ];
}

/// How the Internet side is grouped (key O cycles).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum GroupBy {
    /// Autonomous system (provider / organization) from the ASN table.
    #[default]
    Provider,
    /// Owner by the DNS / SNI name suffix (curated table).
    Owner,
    /// Top-level domain of the name.
    Tld,
}

impl GroupBy {
    pub const ALL: [GroupBy; 3] = [GroupBy::Provider, GroupBy::Owner, GroupBy::Tld];

    pub fn next(self) -> GroupBy {
        match self {
            GroupBy::Provider => GroupBy::Owner,
            GroupBy::Owner => GroupBy::Tld,
            GroupBy::Tld => GroupBy::Provider,
        }
    }

    pub fn id(self) -> &'static str {
        match self {
            GroupBy::Provider => "provider",
            GroupBy::Owner => "owner",
            GroupBy::Tld => "tld",
        }
    }
}

/// A node of the map: an address, or a MAC for a LAN device seen without
/// an address of its own (a DHCP request from 0.0.0.0, an ARP poisoner).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum NodeKey {
    Ip([u8; 16], bool),
    Mac([u8; 6]),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Side {
    Lan,
    Internet,
    Multicast,
}

/// An Internet group: the key's value, or unknown.
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Group {
    Known(String),
    Unknown,
}

/// A LAN subnet: IPv4 /24 or IPv6 /64 prefix (MAC-only devices: none).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Subnet {
    V4([u8; 3]),
    V6([u8; 8]),
    NoAddress,
}

fn subnet(k: &NodeKey) -> Subnet {
    match k {
        NodeKey::Ip(a, false) => Subnet::V4([a[0], a[1], a[2]]),
        NodeKey::Ip(a, true) => {
            let mut p = [0u8; 8];
            p.copy_from_slice(&a[..8]);
            Subnet::V6(p)
        }
        NodeKey::Mac(_) => Subnet::NoAddress,
    }
}

fn subnet_text(s: &Subnet) -> String {
    match s {
        Subnet::V4(p) => format!("{}.{}.{}.0/24", p[0], p[1], p[2]),
        Subnet::V6(p) => {
            let mut a = [0u8; 16];
            a[..8].copy_from_slice(p);
            format!("{}/64", std::net::Ipv6Addr::from(a))
        }
        Subnet::NoAddress => String::new(),
    }
}

pub fn ip_text(a: &[u8; 16], v6: bool) -> String {
    if v6 {
        std::net::Ipv6Addr::from(*a).to_string()
    } else {
        std::net::Ipv4Addr::new(a[0], a[1], a[2], a[3]).to_string()
    }
}

fn usable_mac(m: &[u8; 6]) -> bool {
    *m != [0; 6] && !bitfrost_core::oui::group(m)
}

fn str_hash(s: &str) -> u32 {
    s.bytes().fold(0x811c_9dc5u32, |h, b| mix(h ^ b as u32))
}

struct Node {
    side: Side,
    first: f64,
    last: f64,
    mac: Option<[u8; 6]>,
    /// Name the probe saw for an Internet host (SNI / DNS).
    name: Option<(NameKind, String)>,
    asn: Option<bitfrost_core::asn::As>,
    /// Pick id of a flow where it is the far side (the info card names a
    /// LAN device by it), else of any of its flows.
    pid_far: u32,
    pid_any: u32,
    bytes: u64,
    alert: Option<f64>,
    new_at: Option<f64>,
    returned_at: Option<f64>,
    pos: Vec3,
    placed: bool,
}

struct Edge {
    a: NodeKey,
    b: NodeKey,
    pid: u32,
    multicast: bool,
    /// Through the gateway (the far side's MAC is the gateway's and the two
    /// ends are not on one link).
    via_gw: bool,
    far_mac: [u8; 6],
    /// Both ends on the same link (rc9): always a direct edge.
    same_link: bool,
    class_bytes: [u64; VisualClass::COUNT],
    buckets: [(i64, u64); 4],
    last: f64,
    ended: Option<f64>,
    rate: f32,
}

impl Edge {
    fn vclass(&self) -> VisualClass {
        let i = (0..VisualClass::COUNT)
            .max_by_key(|&i| (self.class_bytes[i], std::cmp::Reverse(i)))
            .unwrap_or(0);
        VisualClass::ALL[i]
    }
}

/// A switch that announced itself.
pub struct Switch {
    pub proto: bitfrost_core::l2::Proto,
    pub name: Option<String>,
    pub port: Option<String>,
    pub last: f64,
    pos: Vec3,
    placed: bool,
}

pub struct Topology {
    pub cam: OrbitCam,
    pub group_by: GroupBy,
    nodes: BTreeMap<NodeKey, Node>,
    edges: BTreeMap<(u8, u32), Edge>,
    switches: BTreeMap<[u8; 6], Switch>,
    gw_votes: BTreeMap<[u8; 6], u64>,
    culprits: Vec<Culprit>,
    now: f64,
    last_tick: f64,
    palette: Palette,
    prims: Prims,
    gpu: Option<PrimGpu>,
    host_n: usize,
    edge_n: usize,
    /// Layout of the last tick: group centres and radii (labels, tests).
    groups: Vec<(Group, Vec3, f32, usize)>,
    /// Subnets: key, centre, hosts, reached through the gateway (rc8).
    subnets: Vec<(Subnet, Vec3, usize, bool)>,
    gateway: Option<[u8; 6]>,
    /// The gateway's own address: the routing table's, else the inferred
    /// gateway's (rc8).
    gw_ip: Option<([u8; 16], bool)>,
    /// Mirror mode: further inferred gateways (labelled where they are).
    extra_gw: Vec<[u8; 6]>,
    /// The hub is an inferred gateway (mirror mode).
    gw_inferred: bool,
    /// Boxes of the LAN and the Internet half (their labels sit on them).
    lan_box: Option<(Vec3, Vec3)>,
    net_box: Option<(Vec3, Vec3)>,
    /// The source is the demo: documentation addresses get the fictional
    /// provider table (marked as demo data).
    demo: bool,
}

/// A provider group from the fictional demo table (documentation AS
/// numbers, RFC 5398).
fn is_demo_group(s: &str) -> bool {
    s.strip_prefix("AS")
        .and_then(|r| r.split(' ').next())
        .and_then(|n| n.parse::<u32>().ok())
        .is_some_and(|n| bitfrost_core::asn::DEMO_PROVIDERS.iter().any(|p| p.0 == n))
}

/// Provider of an Internet address: the real snapshot, or with the demo
/// source the fictional table for documentation ranges (asn.rs).
pub fn provider(ip: &[u8; 16], v6: bool, demo: bool) -> Option<bitfrost_core::asn::As> {
    if demo {
        bitfrost_core::asn::demo_lookup(ip, v6).or_else(|| bitfrost_core::asn::lookup(ip, v6))
    } else {
        bitfrost_core::asn::lookup(ip, v6)
    }
}

/// The gateway sits here.
pub const GW_POS: Vec3 = Vec3::ZERO;
/// Rows of multicast groups and switches: this far above / below the LAN.
const ROW_GAP: f32 = 0.45;
/// Internet groups: columns from this x on, packed into the LAN's height.
const NET_X0: f32 = 1.15;
const GROUP_PAD: f32 = 0.16;

impl Topology {
    /// Content box for automatic framing: every host, the gateway and the
    /// switches (with room for their labels). None before the first host.
    pub fn content_bounds(&self) -> Option<(Vec3, Vec3)> {
        crate::camera::bounds_of(self.nodes.values().map(|n| n.pos), 0.1, 0.8)
    }

    pub fn new(ctx: &GpuCtx, shared: &GpuShared) -> Topology {
        // Decode the ASN table in the background; the first lookup waits
        // for it (the same input still gives the same answer).
        std::thread::spawn(|| {
            let _ = bitfrost_core::asn::size();
        });
        let mut t = Topology::model(shared.palette.clone());
        t.gpu = Some(PrimGpu::new(ctx, shared, "topology", PRIM_CAP));
        t
    }

    /// The map without a GPU (tests).
    pub fn model(palette: Palette) -> Topology {
        Topology {
            cam: topology_hint().cam(),
            group_by: GroupBy::default(),
            nodes: BTreeMap::new(),
            edges: BTreeMap::new(),
            switches: BTreeMap::new(),
            gw_votes: BTreeMap::new(),
            culprits: Vec::new(),
            now: 0.0,
            last_tick: 0.0,
            palette,
            prims: Prims::new(PRIM_CAP),
            gpu: None,
            host_n: 1,
            edge_n: 1,
            groups: Vec::new(),
            subnets: Vec::new(),
            gateway: None,
            gw_ip: None,
            extra_gw: Vec::new(),
            gw_inferred: false,
            lan_box: None,
            net_box: None,
            demo: false,
        }
    }

    fn rgb(&self, vc: VisualClass) -> [f32; 3] {
        self.palette.color(vc).linear()
    }

    fn node(&mut self, k: NodeKey, side: Side, now: f64) -> &mut Node {
        let demo = self.demo;
        let n = self.nodes.entry(k).or_insert_with(|| Node {
            side,
            first: now,
            last: now,
            mac: None,
            name: None,
            asn: match (side, k) {
                (Side::Internet, NodeKey::Ip(a, v6)) => provider(&a, v6, demo),
                _ => None,
            },
            pid_far: 0,
            pid_any: 0,
            bytes: 0,
            alert: None,
            new_at: None,
            returned_at: None,
            pos: Vec3::ZERO,
            placed: false,
        });
        n.last = n.last.max(now);
        n
    }

    /// The node of an address: LAN, Internet or multicast by the address
    /// itself; the unspecified address falls back to the MAC.
    fn key_of(ip: &[u8; 16], v6: bool, mac: &[u8; 6]) -> Option<(NodeKey, Side)> {
        match Origin::of_ip(ip, v6) {
            Origin::Lan => Some((NodeKey::Ip(*ip, v6), Side::Lan)),
            Origin::Internet => Some((NodeKey::Ip(*ip, v6), Side::Internet)),
            Origin::Multicast => Some((NodeKey::Ip(*ip, v6), Side::Multicast)),
            Origin::Unknown if usable_mac(mac) => Some((NodeKey::Mac(*mac), Side::Lan)),
            Origin::Unknown => None,
        }
    }

    /// An anomaly or notice line of the Watcher: culprits turn red, a new
    /// device flashes, a returning device gets its ring.
    pub fn on_note(&mut self, text: &str, now: f64) {
        let Some(v) = watch::decode(text) else { return };
        if v.det == Detector::Return {
            let ip = v.field("ip").and_then(|s| watch::parse_ip(&s));
            let mac = v.field("device-mac").and_then(|s| watch::parse_mac(&s));
            if let Some(k) = self.find(ip, mac, now) {
                self.nodes.get_mut(&k).unwrap().returned_at = Some(now);
            }
            return;
        }
        let Some(c) = v.culprit() else { return };
        if !self.culprits.contains(&c) {
            self.culprits.push(c);
            if self.culprits.len() > 16 {
                self.culprits.remove(0);
            }
        }
        if let Some(k) = self.find(c.ip, c.mac, now) {
            let n = self.nodes.get_mut(&k).unwrap();
            n.alert = Some(now);
            if v.det == Detector::NewDevice && v.new {
                n.new_at = Some(now);
            }
        }
    }

    /// The node of a culprit: by its address, else the LAN device with its
    /// MAC, else a MAC node (created).
    fn find(
        &mut self,
        ip: Option<([u8; 16], bool)>,
        mac: Option<[u8; 6]>,
        now: f64,
    ) -> Option<NodeKey> {
        if let Some((a, v6)) = ip
            && let Some((k, side)) = Self::key_of(&a, v6, &mac.unwrap_or([0; 6]))
        {
            let n = self.node(k, side, now);
            if n.mac.is_none() && side == Side::Lan && bitfrost_core::netmodel::on_link(&a, v6) {
                n.mac = mac.filter(usable_mac);
            }
            return Some(k);
        }
        let m = mac.filter(usable_mac)?;
        if let Some((k, _)) = self.nodes.iter().find(|(_, n)| n.mac == Some(m)) {
            return Some(*k);
        }
        self.node(NodeKey::Mac(m), Side::Lan, now).mac = Some(m);
        Some(NodeKey::Mac(m))
    }

    /// A switch announcement (device string of `bitfrost_core::l2`).
    pub fn on_device_string(&mut self, text: &str, now: f64) {
        let Some(a) = bitfrost_core::l2::parse_summary(text) else {
            return;
        };
        let s = self.switches.entry(a.mac).or_insert(Switch {
            proto: a.proto,
            name: None,
            port: None,
            last: now,
            pos: Vec3::ZERO,
            placed: false,
        });
        // LLDP / CDP say more than STP: keep the richer protocol.
        if a.proto < s.proto || s.name.is_none() {
            s.proto = a.proto.min(s.proto);
        }
        if a.name.is_some() {
            s.name = a.name;
        }
        if a.port.is_some() {
            s.port = a.port;
        }
        s.last = now;
    }

    /// One event; `rec` is the probe's record of its flow.
    pub fn ingest(&mut self, e: &Event, pid: u32, rec: Option<&FlowRecord>, now: f64) {
        if e.is_disk()
            || matches!(
                e.kind,
                kind::WIFI_BEACON | kind::WIFI_DATA | kind::WIFI_MGMT | kind::DISK_FLUSH
            )
        {
            return;
        }
        if e.has(flags::ANOMALY)
            && let Some(sender) = watch::sender(e, rec)
        {
            let c = self.culprits.iter().find(|c| c.sent(&sender)).copied();
            let k = match c {
                Some(c) => self.find(c.ip, c.mac, now),
                None => self.find(Some(sender), None, now),
            };
            if let Some(k) = k {
                self.nodes.get_mut(&k).unwrap().alert = Some(now);
            }
        }
        if e.kind == kind::ARP {
            // The sender of an ARP packet is a LAN device.
            let s = &e.sample;
            let mut a = [0u8; 16];
            a[..4].copy_from_slice(&s[..4]);
            if Origin::of_ip(&a, false) == Origin::Lan {
                let n = self.node(NodeKey::Ip(a, false), Side::Lan, now);
                if n.pid_any == 0 {
                    n.pid_any = pid;
                }
            }
            return;
        }
        let Some(r) = rec else { return };
        let Some((ka, sa)) = Self::key_of(&r.local_ip, r.v6, &r.local_mac) else {
            return;
        };
        let Some((kb, sb)) = Self::key_of(&r.remote_ip, r.v6, &r.remote_mac) else {
            return;
        };
        let bytes = e.bytes();
        // Only an on-link host is paired with the MAC of its packets; a
        // host behind the router carries the router's (rc8). A pairing made
        // before the on-link networks were known is undone.
        let link_a = bitfrost_core::netmodel::on_link(&r.local_ip, r.v6);
        let link_b = bitfrost_core::netmodel::on_link(&r.remote_ip, r.v6);
        {
            let a = self.node(ka, sa, now);
            a.pid_any = pid;
            a.bytes += bytes;
            pair(a, sa, link_a, &r.local_mac);
        }
        {
            let b = self.node(kb, sb, now);
            b.pid_far = pid;
            b.pid_any = pid;
            b.bytes += bytes;
            pair(b, sb, link_b, &r.remote_mac);
            if sb == Side::Internet
                && matches!(r.name_kind, NameKind::Sni | NameKind::Dns)
                && !r.name().is_empty()
                && b.name.as_ref().is_none_or(|(k, _)| *k != NameKind::Sni)
            {
                b.name = Some((r.name_kind, r.name().to_string()));
            }
        }
        // The gateway: the MAC that carries the traffic to the Internet
        // (or to a private subnet behind it).
        if (sb == Side::Internet || (sb == Side::Lan && !link_b)) && usable_mac(&r.remote_mac) {
            *self.gw_votes.entry(r.remote_mac).or_insert(0) += 1;
        }
        let sec = now.floor() as i64;
        let vc = classify(e);
        let ed = self.edges.entry((e.source_id, e.flow_id)).or_insert(Edge {
            a: ka,
            b: kb,
            pid,
            multicast: sb == Side::Multicast,
            via_gw: false,
            far_mac: r.remote_mac,
            same_link: bitfrost_core::netmodel::same_link(&r.local_ip, &r.remote_ip, r.v6),
            class_bytes: [0; VisualClass::COUNT],
            buckets: [(i64::MIN, 0); 4],
            last: now,
            ended: None,
            rate: 0.0,
        });
        if ed.ended.is_some() {
            return;
        }
        ed.last = now;
        ed.pid = pid;
        ed.class_bytes[vc.index()] += bytes.max(1);
        let slot = &mut ed.buckets[sec.rem_euclid(4) as usize];
        if slot.0 != sec {
            *slot = (sec, 0);
        }
        slot.1 += bytes;
        if e.kind == kind::TCP && e.has(flags::FIN | flags::RST) {
            ed.ended = Some(now);
        }
    }

    /// Bytes per second over the last window.
    fn rate(b: &[(i64, u64); 4], now: f64) -> f32 {
        let sec = now.floor() as i64;
        let n: u64 = b
            .iter()
            .filter(|(s, _)| *s >= sec - RATE_WINDOW_S && *s <= sec)
            .map(|(_, c)| *c)
            .sum();
        n as f32 / (RATE_WINDOW_S as f32 + 1.0)
    }

    /// Edge width for a throughput (bytes/s, log scale).
    pub fn edge_width(bps: f32) -> f32 {
        (0.005 + 0.008 * (1.0 + bps.max(0.0) / 1e3).log10()).min(0.045)
    }

    /// The Internet group of a node for the current key.
    fn group_of(&self, n: &Node, hosts: Option<&HostDir>, k: &NodeKey) -> Group {
        let name = n.name.as_ref().map(|(_, s)| s.clone()).or_else(|| {
            let (NodeKey::Ip(a, v6), Some(h)) = (k, hosts) else {
                return None;
            };
            match h.name(a, *v6) {
                Some(HostName::Dns(d)) => Some(d),
                _ => None,
            }
        });
        let g = match self.group_by {
            GroupBy::Provider => n.asn.map(|a| format!("AS{} {}", a.asn, a.name)),
            GroupBy::Owner => name
                .as_deref()
                .and_then(bitfrost_core::orgs::owner)
                .map(str::to_string),
            GroupBy::Tld => name.as_deref().and_then(bitfrost_core::orgs::tld),
        };
        g.map_or(Group::Unknown, Group::Known)
    }

    /// Advance: rates, ended edges, the gateway, the layout.
    pub fn tick(&mut self, now: f64, hosts: Option<&HostDir>) {
        let dt = (now - self.last_tick).clamp(0.0, 0.25) as f32;
        self.last_tick = now;
        self.now = now;
        for e in self.edges.values_mut() {
            e.rate = Self::rate(&e.buckets, now);
            if e.ended.is_none() && now - e.last > EDGE_IDLE_S {
                e.ended = Some(e.last + EDGE_IDLE_S);
            }
        }
        self.edges
            .retain(|_, e| e.ended.is_none_or(|t| now - t < EDGE_FADE_S));
        // A MAC node whose device later showed an address: the same device.
        let with_ip: BTreeSet<[u8; 6]> = self
            .nodes
            .iter()
            .filter(|(k, _)| matches!(k, NodeKey::Ip(..)))
            .filter_map(|(_, n)| n.mac)
            .collect();
        let gone: Vec<NodeKey> = self
            .nodes
            .keys()
            .filter(|k| matches!(k, NodeKey::Mac(m) if with_ip.contains(m)))
            .copied()
            .collect();
        for g in gone {
            if let Some(old) = self.nodes.remove(&g)
                && let NodeKey::Mac(m) = g
                && let Some(n) = self.nodes.values_mut().find(|n| n.mac == Some(m))
            {
                n.first = n.first.min(old.first);
                n.alert = later(n.alert, old.alert);
                n.new_at = n.new_at.or(old.new_at);
                n.returned_at = later(n.returned_at, old.returned_at);
            }
        }
        let voted = self
            .gw_votes
            .iter()
            .max_by_key(|(m, v)| (**v, std::cmp::Reverse(**m)))
            .map(|(m, _)| *m);
        self.gateway = voted;
        self.gw_ip = None;
        self.extra_gw.clear();
        self.gw_inferred = false;
        if let Some(h) = hosts {
            let net = &h.net;
            let route = (!net.mirror())
                .then(|| h.this_host.gateways().first().map(ip_key))
                .flatten();
            if let Some((k, v6)) = route {
                // Host mode: the routing table's gateway, with the MAC that
                // ARP binds to it (else the one carrying the traffic out).
                self.gw_ip = Some((k, v6));
                self.gateway = net
                    .gateways
                    .iter()
                    .find(|g| g.has_ip(&k, v6))
                    .and_then(|g| g.mac)
                    .or_else(|| self.nodes.get(&NodeKey::Ip(k, v6)).and_then(|n| n.mac))
                    .or(voted);
            } else if let Some(g) = net.gateways.first() {
                // Mirror mode (inferred or given), or a replay's inferred
                // gateway; in mirror mode further ones are labelled in place.
                self.gateway = g.mac.or(voted);
                self.gw_ip = g.ips.first().map(ip_key);
                if net.mirror() {
                    self.gw_inferred = !g.forced;
                    self.extra_gw = net.gateways[1..].iter().filter_map(|g| g.mac).collect();
                }
            }
        }
        // Traffic between two hosts on one link is a direct edge, even
        // when its frames pass the router's MAC (proxy ARP, client
        // isolation); only traffic leaving the subnet runs via the gateway.
        let gw = self.gateway;
        for e in self.edges.values_mut() {
            if let (NodeKey::Ip(a, v6), NodeKey::Ip(b, _)) = (e.a, e.b) {
                e.same_link = bitfrost_core::netmodel::same_link(&a, &b, v6);
            }
            e.via_gw = !e.same_link && gw.is_some_and(|g| g == e.far_mac);
        }
        self.layout(dt, hosts);
        let total = self.nodes.len();
        self.host_n = total.div_ceil(HOSTS_MAX).max(1);
        self.edge_n = self.edges.len().div_ceil(EDGES_MAX).max(1);
    }

    /// The gateway's node(s): its own address, or LAN hosts with the
    /// gateway MAC (only on-link hosts carry a MAC, rc8).
    fn is_gateway(&self, k: &NodeKey, n: &Node) -> bool {
        n.side == Side::Lan
            && ((self.gateway.is_some() && n.mac == self.gateway)
                || matches!((k, self.gw_ip), (NodeKey::Ip(a, v6), Some(g)) if (*a, *v6) == g))
    }

    fn has_gateway(&self) -> bool {
        self.gateway.is_some() || self.gw_ip.is_some()
    }

    fn layout(&mut self, dt: f32, hosts: Option<&HostDir>) {
        let mut targets: BTreeMap<NodeKey, Vec3> = BTreeMap::new();
        // --- LAN: subnets ---
        let gw_subnet = self
            .nodes
            .iter()
            .filter(|(k, n)| self.is_gateway(k, n) && matches!(k, NodeKey::Ip(_, false)))
            .map(|(k, _)| subnet(k))
            .next();
        let mut subnets: BTreeMap<Subnet, Vec<NodeKey>> = BTreeMap::new();
        for (k, n) in &self.nodes {
            if n.side != Side::Lan {
                continue;
            }
            if self.is_gateway(k, n) {
                targets.insert(*k, GW_POS);
                continue;
            }
            subnets.entry(subnet(k)).or_default().push(*k);
        }
        self.subnets.clear();
        // The gateway's subnet: arcs around the gateway on the LAN half.
        let mut outer = GW_R0;
        if let Some(sn) = gw_subnet
            && let Some(keys) = subnets.remove(&sn)
        {
            outer = arcs(&keys, GW_POS, GW_R0, ARC_FROM, ARC_TO, &mut targets);
            self.subnets.push((sn, GW_POS, keys.len() + 1, false));
        }
        // Other subnets: full rings in a column on the far left; on-link
        // ones first, then the private subnets behind the gateway (rc8).
        let behind = |keys: &[NodeKey]| {
            keys.iter().all(|k| match k {
                NodeKey::Ip(a, v6) => !bitfrost_core::netmodel::on_link(a, *v6),
                NodeKey::Mac(_) => false,
            })
        };
        let mut rings: Vec<(Subnet, Vec<NodeKey>, f32, bool)> = subnets
            .into_iter()
            .map(|(s, keys)| {
                let r = ring_radius(keys.len());
                let b = behind(&keys);
                (s, keys, r, b)
            })
            .collect();
        rings.sort_by_key(|r| (r.3, r.0));
        let rmax = rings.iter().map(|r| r.2).fold(0.0f32, f32::max);
        let col_x = if self.has_gateway() || !self.subnets.is_empty() {
            -(outer + 0.5 + rmax)
        } else {
            -(0.4 + rmax)
        };
        let total_h: f32 = rings.iter().map(|r| 2.0 * r.2 + 0.35).sum();
        let mut z = -total_h * 0.5;
        for (s, keys, r, b) in rings {
            let c = Vec3::new(col_x, 0.0, z + r + 0.175);
            z += 2.0 * r + 0.35;
            arcs(&keys, c, r, 0.0, std::f32::consts::TAU, &mut targets);
            self.subnets.push((s, c, keys.len(), b));
        }
        // --- Multicast / broadcast groups: a row behind the gateway ---
        let mc: Vec<NodeKey> = self
            .nodes
            .iter()
            .filter(|(_, n)| n.side == Side::Multicast)
            .map(|(k, _)| *k)
            .collect();
        // Half-height of the band the map fills (the LAN's extent).
        let lan_z = targets
            .values()
            .map(|p| p.z.abs())
            .fold(outer, f32::max)
            .max(1.0);
        for (i, k) in mc.iter().enumerate() {
            let (row, col) = (i / 12, i % 12);
            let n = mc.len().min(12) as f32;
            let x = (col as f32 - (n - 1.0) * 0.5) * 0.2;
            targets.insert(*k, Vec3::new(x, 0.0, -lan_z - ROW_GAP - row as f32 * 0.2));
        }
        // --- Switches: a row below the LAN ---
        for (i, s) in self.switches.values_mut().enumerate() {
            let t = Vec3::new(-0.35 - i as f32 * 0.32, 0.0, lan_z + ROW_GAP);
            glide(&mut s.pos, &mut s.placed, t, dt);
        }
        // --- Internet: groups by key hash ---
        let mut groups: BTreeMap<Group, Vec<NodeKey>> = BTreeMap::new();
        for (k, n) in &self.nodes {
            if n.side == Side::Internet {
                groups
                    .entry(self.group_of(n, hosts, k))
                    .or_default()
                    .push(*k);
            }
        }
        let mut known: Vec<(u32, Group, Vec<NodeKey>)> = Vec::new();
        let mut unknown: Option<Vec<NodeKey>> = None;
        for (g, keys) in groups {
            match &g {
                Group::Unknown => unknown = Some(keys),
                Group::Known(s) => known.push((str_hash(s), g, keys)),
            }
        }
        known.sort_by(|a, b| (a.0, &a.1).cmp(&(b.0, &b.1)));
        self.groups.clear();
        // Columns to the right of the gateway, each as high as the LAN
        // band (a compact map that fills a wide panel); groups in hash
        // order, "unknown" last.
        let mut items: Vec<(Group, Vec<NodeKey>)> =
            known.into_iter().map(|(_, g, k)| (g, k)).collect();
        if let Some(keys) = unknown {
            items.push((Group::Unknown, keys));
        }
        let band = lan_z * 2.0;
        let mut cols: Vec<Vec<(usize, f32)>> = Vec::new();
        let mut used = f32::INFINITY;
        for (i, (_, keys)) in items.iter().enumerate() {
            let r = cluster_radius(keys.len());
            let h = 2.0 * r + GROUP_PAD * 2.0;
            if used + h > band && !(cols.last().is_some_and(|c| c.is_empty())) {
                cols.push(Vec::new());
                used = 0.0;
            }
            cols.last_mut().expect("column").push((i, r));
            used += h;
        }
        let mut x = NET_X0;
        for col in &cols {
            let w = col.iter().map(|c| c.1).fold(0.0f32, f32::max);
            let h: f32 = col.iter().map(|c| 2.0 * c.1 + GROUP_PAD * 2.0).sum();
            let mut z = -h * 0.5;
            for &(i, r) in col {
                let (g, keys) = &items[i];
                let c = Vec3::new(x + w, 0.0, z + GROUP_PAD + r);
                z += 2.0 * r + GROUP_PAD * 2.0;
                let gr = cluster(keys, c, &mut targets);
                self.groups.push((g.clone(), c, gr, keys.len()));
            }
            x += 2.0 * w + GROUP_PAD * 2.0;
        }
        let side_box = |side: Side| {
            crate::camera::bounds_of(
                self.nodes
                    .iter()
                    .filter(|(_, n)| n.side == side)
                    .filter_map(|(k, _)| targets.get(k).copied()),
                0.0,
                0.0,
            )
        };
        self.lan_box = side_box(Side::Lan);
        self.net_box = side_box(Side::Internet);
        for (k, n) in self.nodes.iter_mut() {
            if let Some(t) = targets.get(k) {
                glide(&mut n.pos, &mut n.placed, *t, dt);
            }
        }
    }

    /// Build this frame's primitives and upload them.
    pub fn upload(&mut self, ctx: &GpuCtx) {
        let mut pr = std::mem::take(&mut self.prims);
        pr.clear();
        self.build(&mut pr);
        let focal = 1.0 / (FOV_Y.to_radians() * 0.5).tan();
        if let Some(g) = &mut self.gpu {
            g.upload(ctx, &pr, focal);
        }
        self.prims = pr;
    }

    /// The source is the demo (fictional providers for documentation
    /// addresses, marked as demo data). Known hosts are looked up again.
    pub fn set_demo(&mut self, on: bool) {
        if self.demo == on {
            return;
        }
        self.demo = on;
        for (k, n) in self.nodes.iter_mut() {
            if let (Side::Internet, NodeKey::Ip(a, v6)) = (n.side, k) {
                n.asn = provider(a, *v6, on);
            }
        }
    }

    /// Multicast groups, alerted, new and returned hosts are drawn even
    /// when the hosts are sampled (edges end at them; reactions show).
    fn always_drawn(&self, n: &Node) -> bool {
        n.side == Side::Multicast
            || self.alerted(n) > 0.0
            || n.new_at.is_some_and(|t| self.now - t < NEW_FLASH_S)
            || n.returned_at.is_some_and(|t| self.now - t < RETURN_RING_S)
    }

    fn idle(&self, n: &Node) -> bool {
        self.now - n.last > IDLE_S
    }

    fn alerted(&self, n: &Node) -> f32 {
        match n.alert {
            Some(t) if self.now - t < ALERT_HOLD_S => 1.0,
            Some(t) if self.now - t < ALERT_HOLD_S + 2.0 => {
                (1.0 - (self.now - t - ALERT_HOLD_S) / 2.0) as f32
            }
            _ => 0.0,
        }
    }

    fn ribbon(pr: &mut Prims, a: Vec3, b: Vec3, w: f32, rgb: [f32; 3], i: f32, pid: u32) {
        let d = b - a;
        let side = Vec3::new(-d.z, 0.0, d.x).normalize_or_zero() * (w * 0.5);
        let lift = Vec3::Y * 0.004;
        pr.quad(
            [
                a - side + lift,
                b - side + lift,
                b + side + lift,
                a + side + lift,
            ],
            rgb,
            i,
            pid,
        );
    }

    fn dashed(pr: &mut Prims, a: Vec3, b: Vec3, rgb: [f32; 3], i: f32, pid: u32) {
        let n = ((a.distance(b) / 0.06) as usize).clamp(2, 64);
        for s in (0..n).step_by(2) {
            let p0 = a.lerp(b, s as f32 / n as f32);
            let p1 = a.lerp(b, (s + 1) as f32 / n as f32);
            pr.line(p0, p1, rgb, i, pid);
        }
    }

    fn build(&self, pr: &mut Prims) {
        if self.nodes.is_empty() && self.switches.is_empty() {
            return;
        }
        let (x, z) = (Vec3::X, Vec3::Z);
        // Hosts not drawn (sampling): no edge may end at them.
        let hidden: std::collections::BTreeSet<NodeKey> = if self.host_n > 1 {
            self.nodes
                .iter()
                .enumerate()
                .filter(|(i, (_, n))| !self.always_drawn(n) && i % self.host_n != 0)
                .map(|(_, (k, _))| *k)
                .collect()
        } else {
            Default::default()
        };
        // Subnet rings and Internet group outlines.
        for (s, c, _, _) in &self.subnets {
            if *c == GW_POS {
                continue;
            }
            let r = self
                .nodes
                .iter()
                .filter(|(k, n)| n.side == Side::Lan && subnet(k) == *s)
                .count();
            pr.circle(
                *c,
                ring_radius(r) + 0.08,
                x,
                z,
                64,
                false,
                [0.4, 0.75, 0.6],
                0.3,
                0,
            );
            if self.has_gateway() {
                Self::dashed(pr, GW_POS, *c, [0.4, 0.75, 0.6], 0.25, 0);
            }
        }
        for (g, c, r, _) in &self.groups {
            let unk = *g == Group::Unknown;
            let col = if unk {
                [0.6, 0.6, 0.6]
            } else {
                [0.45, 0.65, 0.95]
            };
            pr.circle(*c, r + 0.06, x, z, 48, unk, col, 0.35, 0);
        }
        // Edges: real flows.
        let pos = |k: &NodeKey| self.nodes.get(k).map(|n| n.pos);
        type Link = (f32, [u64; VisualClass::COUNT], u32, f32);
        let mut links: BTreeMap<NodeKey, Link> = BTreeMap::new();
        for (i, e) in self.edges.values().enumerate() {
            if i % self.edge_n != 0 {
                continue;
            }
            // Every edge ends at a visible node.
            if hidden.contains(&e.a) || hidden.contains(&e.b) {
                continue;
            }
            let (Some(a), Some(b)) = (pos(&e.a), pos(&e.b)) else {
                continue;
            };
            let fade = match e.ended {
                Some(t) => (1.0 - (self.now - t) / EDGE_FADE_S).clamp(0.0, 1.0) as f32,
                None => 1.0,
            };
            let rgb = self.rgb(e.vclass());
            if e.multicast {
                Self::dashed(pr, a, b, rgb, 0.8 * fade, e.pid);
                continue;
            }
            let w = Self::edge_width(e.rate);
            let i = (0.2 + 0.3 * (e.rate > 0.0) as u8 as f32) * fade;
            if e.via_gw && a != GW_POS && b != GW_POS {
                // The LAN host's link to the gateway carries all its
                // Internet flows: one ribbon with their summed throughput
                // (below), then one ribbon per flow from the gateway out.
                let l = links
                    .entry(e.a)
                    .or_insert((0.0, [0u64; VisualClass::COUNT], 0, 0.0));
                l.0 += e.rate;
                for (s, c) in l.1.iter_mut().zip(e.class_bytes.iter()) {
                    *s += c;
                }
                if e.rate >= l.3 {
                    (l.2, l.3) = (e.pid, e.rate);
                }
                Self::ribbon(pr, GW_POS, b, w, rgb, i * 0.8, e.pid);
            } else {
                Self::ribbon(pr, a, b, w, rgb, i, e.pid);
            }
        }
        for (k, (rate, cb, pid, _)) in &links {
            let Some(a) = pos(k) else { continue };
            let vi = (0..VisualClass::COUNT)
                .max_by_key(|&i| (cb[i], std::cmp::Reverse(i)))
                .unwrap_or(0);
            let rgb = self.rgb(VisualClass::ALL[vi]);
            let i = 0.2 + 0.3 * (*rate > 0.0) as u8 as f32;
            Self::ribbon(pr, a, GW_POS, Self::edge_width(*rate), rgb, i, *pid);
        }
        // The gateway.
        if self.has_gateway() {
            let c = [0.9, 0.95, 0.9];
            let pid = self
                .nodes
                .iter()
                .find(|(k, n)| self.is_gateway(k, n))
                .map(|(_, n)| n)
                .map_or(0, |n| n.pid_far.max(n.pid_any));
            pr.disc(GW_POS + Vec3::Y * 0.02, 0.07, c, 1.3, pid, Style::Sphere);
            pr.circle(GW_POS, 0.13, x, z, 6, false, c, 0.8, pid);
        }
        // Switches: a square frame and a dot.
        for s in self.switches.values() {
            let c = [0.75, 0.85, 1.0];
            let h = 0.07;
            let q = [
                s.pos + Vec3::new(-h, 0.0, -h),
                s.pos + Vec3::new(h, 0.0, -h),
                s.pos + Vec3::new(h, 0.0, h),
                s.pos + Vec3::new(-h, 0.0, h),
            ];
            for j in 0..4 {
                pr.line(q[j], q[(j + 1) % 4], c, 0.9, 0);
            }
            pr.disc(s.pos + Vec3::Y * 0.01, 0.03, c, 1.0, 0, Style::Dot);
        }
        // Hosts.
        let red = self.rgb(VisualClass::Anomaly);
        let pulse = (0.5 + 0.5 * (self.now as f32 * 6.0).sin()).max(0.0);
        for (i, (k, n)) in self.nodes.iter().enumerate() {
            if (i % self.host_n != 0 && !self.always_drawn(n)) || self.is_gateway(k, n) {
                continue;
            }
            let pid = if n.pid_far != 0 { n.pid_far } else { n.pid_any };
            let dim = if self.idle(n) { 0.3 } else { 1.0 };
            let (rgb, r, style) = match n.side {
                Side::Lan => ([0.45, 0.95, 0.7], 0.034, Style::Sphere),
                Side::Internet => ([0.5, 0.72, 1.0], 0.026, Style::Sphere),
                Side::Multicast => (self.rgb(VisualClass::Broadcast), 0.04, Style::Ring),
            };
            let al = self.alerted(n);
            let p = n.pos + Vec3::Y * 0.02;
            if al > 0.0 {
                pr.disc(p, r * 1.4, red, 1.6 * al, pid, Style::Sphere);
                pr.circle(
                    n.pos,
                    0.09 + 0.05 * pulse,
                    x,
                    z,
                    32,
                    false,
                    red,
                    0.9 * al,
                    pid,
                );
            } else {
                pr.disc(p, r, rgb, 1.1 * dim, pid, style);
            }
            if let Some(t) = n.new_at
                && self.now - t < NEW_FLASH_S
                && (self.now * 3.0).fract() < 0.6
            {
                let h = 0.085;
                let q = [
                    n.pos + Vec3::new(-h, 0.0, -h),
                    n.pos + Vec3::new(h, 0.0, -h),
                    n.pos + Vec3::new(h, 0.0, h),
                    n.pos + Vec3::new(-h, 0.0, h),
                ];
                for j in 0..4 {
                    pr.line(q[j], q[(j + 1) % 4], [1.0, 0.9, 0.35], 1.4, pid);
                }
            }
            if let Some(t) = n.returned_at
                && self.now - t < RETURN_RING_S
            {
                pr.circle(n.pos, 0.075, x, z, 32, false, [1.0, 0.62, 0.2], 1.1, pid);
            }
        }
    }

    pub fn label_count(h: f32) -> usize {
        ((h / LABEL_PX).round() as usize).clamp(LABELS_MIN, LABELS_MAX)
    }

    /// Lines naming a node through the privacy level: the user's name, the
    /// announced host name, the vendor (LAN) or the server name (Internet),
    /// then the address.
    fn node_lines(&self, k: &NodeKey, n: &Node, cx: &LabelCtx<'_>) -> Vec<String> {
        Self::lines_of(k, n, cx.ui, cx.hosts)
    }

    fn lines_of(k: &NodeKey, n: &Node, ui: &Ui, hosts: &HostDir) -> Vec<String> {
        let mut v = Vec::new();
        if ui.privacy.hides() {
            return v;
        }
        match k {
            NodeKey::Ip(a, v6) => {
                if n.side == Side::Lan {
                    if let Some(name) = n.mac.and_then(|m| ui.device_name(&m)) {
                        v.push(name);
                    } else {
                        match hosts.name(a, *v6) {
                            Some(HostName::Host(h)) => v.push(ui.plain_host(&h)),
                            Some(HostName::Vendor(s)) => v.push(s.to_string()),
                            Some(HostName::Randomized(m)) => {
                                v.push(ui.render(&watch::randomized_note(&m)))
                            }
                            Some(HostName::Dns(d)) => v.push(ui.render(&mk::domain(&d))),
                            None => {
                                if let Some(m) = n.mac
                                    && let Some(vm) = watch::vendor_markup(&m)
                                {
                                    v.push(ui.render(&vm));
                                }
                            }
                        }
                    }
                } else if let Some((nk, s)) = &n.name {
                    v.push(crate::labels::short_name(&ui.record_name(*nk, s)));
                } else if let Some(HostName::Dns(d)) = hosts.name(a, *v6) {
                    v.push(crate::labels::short_name(&ui.render(&mk::domain(&d))));
                }
                v.push(ui.render(&mk::ip(&ip_text(a, *v6))));
            }
            NodeKey::Mac(m) => {
                if let Some(name) = ui.device_name(m) {
                    v.push(name);
                }
                v.push(crate::infocard::device_value(m, ui));
            }
        }
        v
    }

    /// The text of an Internet group's label.
    pub fn group_text(&self, g: &Group, count: usize, ui: &Ui) -> String {
        let name = match g {
            Group::Unknown => ui.t("topo-group-unknown"),
            Group::Known(_) if ui.privacy.hides() => "▒▒▒".to_string(),
            Group::Known(s) if self.group_by == GroupBy::Provider && is_demo_group(s) => {
                format!("{s} · {}", ui.t("topo-demo-data"))
            }
            Group::Known(s) => s.clone(),
        };
        ui.ta(
            "topo-group",
            &[("name", name.as_str().into()), ("n", (count as u32).into())],
        )
    }

    /// Labels: the two halves, the gateway, culprits, new devices, the
    /// selected host, subnets, switches, Internet groups, then the busiest
    /// hosts and the most recently idle ones ("last seen").
    pub fn labels(&self, out: &mut TextBatch, cx: &LabelCtx<'_>) {
        if self.nodes.is_empty() && self.switches.is_empty() {
            return;
        }
        let ui = cx.ui;
        let fs = cx.font_size();
        let mut placer = cx.placer();
        let mut put = |out: &mut TextBatch, p: Vec3, lines: &[(String, [f32; 4])], gap: f32| {
            let Some((px, py)) = cx.project(p) else {
                return false;
            };
            let ls: Vec<labelstyle::Line<'_>> =
                lines.iter().map(|(t, c)| (t.as_str(), *c)).collect();
            let (bw, bh) = labelstyle::measure(&ls, fs);
            match placer.around(px, py, bw, bh, gap) {
                Some((x, y, far)) => {
                    if far {
                        labelstyle::leader(out, px, py, [x, y, bw, bh]);
                    }
                    labelstyle::draw(out, cx.atlas, x, y, &ls, fs);
                    true
                }
                None => false,
            }
        };
        let head = [0.86, 0.97, 0.9, 0.95];
        let info = [0.62, 0.82, 0.72, 0.9];
        let dim = [0.5, 0.6, 0.56, 0.85];
        let red = [1.0, 0.55, 0.5, 0.98];
        let gold = [1.0, 0.88, 0.5, 0.98];
        let orange = [1.0, 0.7, 0.35, 0.98];
        let blue = [0.65, 0.8, 1.0, 0.95];
        let tint = |v: Vec<String>, first: [f32; 4]| -> Vec<(String, [f32; 4])> {
            v.into_iter()
                .enumerate()
                .map(|(i, t)| (t, if i == 0 { first } else { info }))
                .collect()
        };
        let mut done: BTreeSet<NodeKey> = BTreeSet::new();
        // Culprits and new / returning devices first: they must be seen.
        for (k, n) in &self.nodes {
            let al = self.alerted(n) > 0.0;
            let new = n.new_at.is_some_and(|t| self.now - t < NEW_FLASH_S);
            let back = n.returned_at.is_some_and(|t| self.now - t < RETURN_RING_S);
            if !(al || new || back) {
                continue;
            }
            let (word, c) = if new {
                ("topo-new-device", gold)
            } else if al {
                ("topo-alert", red)
            } else {
                ("topo-returned", orange)
            };
            let mut lines = vec![(ui.t(word), c)];
            lines.extend(tint(self.node_lines(k, n, cx), head));
            put(out, n.pos, &lines, 6.0);
            done.insert(*k);
        }
        // The selected host.
        if cx.selected != 0
            && let Some((k, n)) = self
                .nodes
                .iter()
                .find(|(_, n)| n.pid_far == cx.selected || n.pid_any == cx.selected)
            && !done.contains(k)
        {
            put(out, n.pos, &tint(self.node_lines(k, n, cx), gold), 6.0);
            done.insert(*k);
        }
        // This host (every address of it the map shows).
        for (k, n) in &self.nodes {
            let NodeKey::Ip(ip, v6) = k else { continue };
            if done.contains(k) || !cx.hosts.this_host.is_this(ip, *v6) {
                continue;
            }
            let mut word = ui.t("this-host");
            if cx.hosts.this_host.origin() == bitfrost_core::identity::Origin::Inferred {
                word = format!("{word} · {}", ui.t("this-host-inferred"));
            }
            let mut lines = vec![(word, gold)];
            lines.extend(tint(self.node_lines(k, n, cx), head));
            put(out, n.pos, &lines, 6.0);
            done.insert(*k);
        }
        // The gateway.
        if self.has_gateway() {
            put(
                out,
                GW_POS,
                &self.gateway_lines(ui, cx.hosts, head, info),
                6.0,
            );
        }
        // Further gateways (mirror mode), where they are.
        for (k, n) in &self.nodes {
            if done.contains(k) || !n.mac.is_some_and(|m| self.extra_gw.contains(&m)) {
                continue;
            }
            let mut lines = vec![(
                format!("{} · {}", ui.t("topo-gateway"), ui.t("gw-inferred")),
                head,
            )];
            lines.extend(tint(self.node_lines(k, n, cx), info));
            put(out, n.pos, &lines, 6.0);
            done.insert(*k);
        }
        // The halves: each name on top of its own hosts.
        if let Some((lo, hi)) = self.lan_box {
            let p = Vec3::new((lo.x + hi.x) * 0.5, 0.0, lo.z - 0.12);
            put(out, p, &[(ui.t("topo-lan"), head)], 2.0);
        }
        if let Some((lo, hi)) = self.net_box {
            let p = Vec3::new((lo.x + hi.x) * 0.5, 0.0, lo.z - 0.3);
            put(out, p, &[(ui.t("topo-internet"), head)], 2.0);
        }
        // Subnets (not the gateway's: the gateway label names it).
        for (s, c, k, behind) in &self.subnets {
            if *s == Subnet::NoAddress {
                let t = ui.ta("topo-no-address", &[("n", (*k as u32).into())]);
                put(out, *c, &[(t, info)], 4.0);
                continue;
            }
            let addr = if ui.privacy.hides() {
                "▒▒▒".to_string()
            } else {
                ui.render(&mk::ip(&subnet_text(s)))
            };
            let t = ui.ta(
                if *behind {
                    "topo-subnet-behind"
                } else {
                    "topo-subnet"
                },
                &[("subnet", addr.as_str().into()), ("n", (*k as u32).into())],
            );
            let p = if *c == GW_POS {
                Vec3::new(-GW_R0 - 0.1, 0.0, -GW_R0 - 0.1)
            } else {
                *c
            };
            put(out, p, &[(t, info)], 4.0);
        }
        // Switches.
        for (m, s) in &self.switches {
            let mut lines = vec![(
                ui.ta(
                    "topo-switch",
                    &[("proto", s.proto.tag().to_uppercase().as_str().into())],
                ),
                blue,
            )];
            if !ui.privacy.hides() {
                if let Some(n) = &s.name {
                    lines.push((ui.plain_host(n), info));
                } else {
                    lines.push((ui.render(&mk::mac(&watch::mac_text(m))), info));
                }
                if let Some(p) = &s.port {
                    lines.push((ui.ta("topo-port", &[("port", p.as_str().into())]), info));
                }
            }
            put(out, s.pos, &lines, 4.0);
        }
        // Multicast row.
        if let Some((lo, hi)) = crate::camera::bounds_of(
            self.nodes
                .values()
                .filter(|n| n.side == Side::Multicast)
                .map(|n| n.pos),
            0.0,
            0.0,
        ) {
            let p = Vec3::new(hi.x + 0.1, 0.0, (lo.z + hi.z) * 0.5);
            put(out, p, &[(ui.t("topo-multicast"), info)], 4.0);
        }
        // Internet groups: the largest, and unknown.
        let mut gs: Vec<&(Group, Vec3, f32, usize)> = self.groups.iter().collect();
        gs.sort_by_key(|g| (g.0 != Group::Unknown, std::cmp::Reverse(g.3)));
        for (g, c, r, k) in gs.into_iter().take(GROUP_LABELS) {
            let t = self.group_text(g, *k, ui);
            put(out, *c + Vec3::new(0.0, 0.0, -r - 0.08), &[(t, blue)], 3.0);
        }
        // Busiest hosts, then the most recently idle.
        let mut active: Vec<(f32, &NodeKey)> = Vec::new();
        let mut rate: BTreeMap<NodeKey, f32> = BTreeMap::new();
        for e in self.edges.values().filter(|e| e.ended.is_none()) {
            *rate.entry(e.a).or_default() += e.rate;
            *rate.entry(e.b).or_default() += e.rate;
        }
        for (k, n) in &self.nodes {
            if n.side != Side::Multicast && !self.is_gateway(k, n) && !done.contains(k) {
                active.push((rate.get(k).copied().unwrap_or(0.0), k));
            }
        }
        active.sort_by(|a, b| b.0.total_cmp(&a.0).then(a.1.cmp(b.1)));
        let budget = Self::label_count(cx.h);
        let mut shown = 0;
        let mut idle: Vec<(f64, &NodeKey)> = Vec::new();
        for (r, k) in &active {
            let n = &self.nodes[*k];
            if self.idle(n) {
                idle.push((n.last, k));
                continue;
            }
            if shown >= budget || *r <= 0.0 {
                continue;
            }
            let lines = self.node_lines(k, n, cx);
            if lines.is_empty() {
                continue;
            }
            if put(out, n.pos, &tint(lines, head), 6.0) {
                shown += 1;
            }
        }
        idle.sort_by(|a, b| b.0.total_cmp(&a.0).then(a.1.cmp(b.1)));
        for (last, k) in idle.into_iter().take(budget.saturating_sub(shown).min(3)) {
            let n = &self.nodes[k];
            let ago = watch::duration_text((self.now - last).max(0.0) as u64);
            let mut lines = tint(self.node_lines(k, n, cx), dim);
            lines.push((
                ui.ta("topo-last-seen", &[("ago", ago.as_str().into())]),
                dim,
            ));
            put(out, n.pos, &lines, 6.0);
        }
    }

    /// The gateway's label (rc8): the word, its own address (the routing
    /// table's, else the inferred one) with its name, then its own MAC –
    /// never the address of a host behind it.
    pub fn gateway_lines(
        &self,
        ui: &Ui,
        hosts: &HostDir,
        head: [f32; 4],
        info: [f32; 4],
    ) -> Vec<(String, [f32; 4])> {
        let mut word = ui.t("topo-gateway");
        if self.gw_inferred {
            word = format!("{word} · {}", ui.t("gw-inferred"));
        }
        let mut lines = vec![(word, head)];
        if ui.privacy.hides() {
            return lines;
        }
        let node = match self.gw_ip {
            Some((a, v6)) => self.nodes.get_key_value(&NodeKey::Ip(a, v6)),
            None => self.nodes.iter().find(|(k, n)| self.is_gateway(k, n)),
        };
        match (node, self.gw_ip) {
            (Some((k, n)), _) => lines.extend(
                Self::lines_of(k, n, ui, hosts)
                    .into_iter()
                    .map(|t| (t, info)),
            ),
            (None, Some((a, v6))) => lines.push((ui.render(&mk::ip(&ip_text(&a, v6))), info)),
            (None, None) => {}
        }
        if let Some(m) = self.gateway {
            let mac = ui.render(&mk::mac(&watch::mac_text(&m)));
            let name = ui
                .device_name(&m)
                .or_else(|| watch::vendor_markup(&m).map(|v| ui.render(&v)));
            let t = match name {
                Some(n) if !lines.iter().any(|(l, _)| *l == n) => format!("{mac} ({n})"),
                _ => mac,
            };
            lines.push((t, info));
        }
        lines
    }

    /// The gateway's own address (rc8).
    pub fn gateway_ip(&self) -> Option<([u8; 16], bool)> {
        self.gw_ip
    }

    /// Subnets with their host count and whether they are behind the
    /// gateway (tests).
    pub fn subnet_groups(&self) -> Vec<(String, usize, bool)> {
        self.subnets
            .iter()
            .map(|(s, _, n, b)| (subnet_text(s), *n, *b))
            .collect()
    }

    /// The MAC a node is paired with (tests).
    pub fn node_mac(&self, k: &NodeKey) -> Option<[u8; 6]> {
        self.nodes.get(k).and_then(|n| n.mac)
    }

    /// HUD line.
    pub fn status(&self, ui: &Ui) -> String {
        let lan = self.nodes.values().filter(|n| n.side == Side::Lan).count();
        let net = self
            .nodes
            .values()
            .filter(|n| n.side == Side::Internet)
            .count();
        let idle = self.nodes.values().filter(|n| self.idle(n)).count();
        let flows = self.edges.values().filter(|e| e.ended.is_none()).count();
        ui.ta(
            "topo-status",
            &[
                ("lan", (lan as u32).into()),
                ("internet", (net as u32).into()),
                ("idle", (idle as u32).into()),
                ("flows", (flows as u32).into()),
                (
                    "by",
                    ui.t(&format!("topo-by-{}", self.group_by.id()))
                        .as_str()
                        .into(),
                ),
                ("n", (self.host_n as u32).into()),
            ],
        )
    }

    pub fn sampling(&self) -> u32 {
        self.host_n as u32
    }

    /// Next Internet grouping key (O).
    pub fn next_group(&mut self) -> GroupBy {
        self.group_by = self.group_by.next();
        self.group_by
    }

    /// Where a host or a flow's far (else near) end is drawn now, for the
    /// kiosk director camera; None when it is not on the map or sampled
    /// out.
    pub fn locate(&self, s: &crate::kiosk_cam::Subject) -> Option<Vec3> {
        use crate::kiosk_cam::Subject;
        let drawn = |k: &NodeKey| -> Option<Vec3> {
            let i = self.nodes.keys().position(|x| x == k)?;
            let n = &self.nodes[k];
            let shown = i % self.host_n == 0 || self.always_drawn(n) || self.is_gateway(k, n);
            (shown && n.placed && n.pos.is_finite()).then_some(n.pos)
        };
        let by_ip = |ip: &Option<([u8; 16], bool)>| {
            ip.as_ref().and_then(|(a, v6)| drawn(&NodeKey::Ip(*a, *v6)))
        };
        match s {
            Subject::Host { ip, mac } => by_ip(ip).or_else(|| {
                let m = (*mac)?;
                drawn(&NodeKey::Mac(m)).or_else(|| {
                    let k = self
                        .nodes
                        .iter()
                        .find(|(_, n)| n.mac == Some(m))
                        .map(|(k, _)| *k)?;
                    drawn(&k)
                })
            }),
            Subject::Flow { far, near, .. } => by_ip(far).or_else(|| by_ip(near)),
        }
    }

    // --- test access ---

    /// (key, side, idle) of every node.
    pub fn nodes(&self) -> Vec<(NodeKey, Side, bool)> {
        self.nodes
            .iter()
            .map(|(k, n)| (*k, n.side, self.idle(n)))
            .collect()
    }

    /// Nodes drawn red: (address, MAC).
    pub fn alerts(&self) -> Vec<crate::flocks::PredatorSource> {
        self.nodes
            .iter()
            .filter(|(_, n)| n.alert.is_some())
            .map(|(k, n)| match k {
                NodeKey::Ip(a, v6) => (Some((*a, *v6)), n.mac),
                NodeKey::Mac(m) => (None, Some(*m)),
            })
            .collect()
    }

    /// Internet groups of the last layout: (group, host count).
    pub fn groups(&self) -> Vec<(Group, usize)> {
        self.groups.iter().map(|g| (g.0.clone(), g.3)).collect()
    }

    pub fn gateway(&self) -> Option<[u8; 6]> {
        self.gateway
    }

    pub fn switches(&self) -> Vec<([u8; 6], Option<String>)> {
        self.switches
            .iter()
            .map(|(m, s)| (*m, s.name.clone()))
            .collect()
    }

    /// Positions of the nodes (determinism tests).
    pub fn positions(&self) -> Vec<(NodeKey, Vec3)> {
        self.nodes.iter().map(|(k, n)| (*k, n.pos)).collect()
    }

    /// Live edges: (from, to, multicast, width).
    /// Edges and whether each is drawn via the gateway (tests).
    pub fn routes(&self) -> Vec<(NodeKey, NodeKey, bool)> {
        self.edges.values().map(|e| (e.a, e.b, e.via_gw)).collect()
    }

    pub fn edges(&self) -> Vec<(NodeKey, NodeKey, bool, f32)> {
        self.edges
            .values()
            .filter(|e| e.ended.is_none())
            .map(|e| (e.a, e.b, e.multicast, Self::edge_width(e.rate)))
            .collect()
    }
}

/// Pair a node with the MAC of its packets when it is an on-link LAN host;
/// otherwise drop a pairing with that MAC made too early (rc8).
fn pair(n: &mut Node, side: Side, on_link: bool, mac: &[u8; 6]) {
    if side != Side::Lan || !usable_mac(mac) {
        return;
    }
    if on_link {
        n.mac = Some(*mac);
    } else if n.mac == Some(*mac) {
        n.mac = None;
    }
}

fn ip_key(ip: &std::net::IpAddr) -> ([u8; 16], bool) {
    match ip {
        std::net::IpAddr::V4(a) => {
            let mut k = [0u8; 16];
            k[..4].copy_from_slice(&a.octets());
            (k, false)
        }
        std::net::IpAddr::V6(a) => (a.octets(), true),
    }
}

fn later(a: Option<f64>, b: Option<f64>) -> Option<f64> {
    match (a, b) {
        (Some(x), Some(y)) => Some(x.max(y)),
        (x, None) => x,
        (None, y) => y,
    }
}

fn glide(pos: &mut Vec3, placed: &mut bool, target: Vec3, dt: f32) {
    if !*placed {
        *pos = target;
        *placed = true;
        return;
    }
    let k = 1.0 - (-GLIDE * dt).exp();
    *pos += (target - *pos) * k;
}

/// Radius of a full ring holding `n` hosts.
fn ring_radius(n: usize) -> f32 {
    (n as f32 * RING_STEP / std::f32::consts::TAU).max(0.22)
}

/// Hosts on arcs around `c` from angle `a0` to `a1`, inner radius `r0`,
/// in address order; returns the outer radius.
fn arcs(
    keys: &[NodeKey],
    c: Vec3,
    r0: f32,
    a0: f32,
    a1: f32,
    out: &mut BTreeMap<NodeKey, Vec3>,
) -> f32 {
    let mut r = r0;
    let mut i = 0;
    let full = (a1 - a0) >= std::f32::consts::TAU - 1e-3;
    while i < keys.len() {
        let cap = (((a1 - a0) * r / RING_STEP) as usize).max(1);
        let n = (keys.len() - i).min(cap);
        for j in 0..n {
            let f = if full {
                j as f32 / n as f32
            } else if n == 1 {
                0.5
            } else {
                j as f32 / (n - 1) as f32
            };
            let a = a0 + (a1 - a0) * f;
            out.insert(keys[i + j], c + Vec3::new(a.cos() * r, 0.0, a.sin() * r));
        }
        i += n;
        if i < keys.len() {
            r += RING_STEP * 1.6;
        }
    }
    r
}

/// Hosts of a group in a sunflower disc around `c`; returns its radius.
/// Radius of a sunflower cluster of `n` hosts (`cluster`).
fn cluster_radius(n: usize) -> f32 {
    0.055 * (n as f32 + 0.5).sqrt()
}

fn cluster(keys: &[NodeKey], c: Vec3, out: &mut BTreeMap<NodeKey, Vec3>) -> f32 {
    const GOLDEN: f32 = 2.399_963;
    let step = 0.055;
    for (k, key) in keys.iter().enumerate() {
        let r = step * (k as f32 + 0.5).sqrt();
        let a = k as f32 * GOLDEN;
        out.insert(*key, c + Vec3::new(a.cos() * r, 0.0, a.sin() * r));
    }
    step * (keys.len() as f32 + 0.5).sqrt()
}

impl Draw3d for Topology {
    fn draw(&self, rp: &mut wgpu::RenderPass<'_>, s: &GpuShared) {
        if let Some(g) = &self.gpu {
            g.draw(rp, s);
        }
    }

    fn draw_pick(&self, rp: &mut wgpu::RenderPass<'_>, s: &GpuShared) {
        if let Some(g) = &self.gpu {
            g.draw_pick(rp, s);
        }
    }
}

/// Seen from the front and above: the LAN half on the left, the Internet
/// half on the right.
pub fn topology_hint() -> CameraHint {
    CameraHint {
        yaw: 0.0,
        pitch: 1.0,
        dist: 8.6,
        target: Vec3::new(1.0, 0.0, 0.3),
    }
}

impl Scene for Topology {
    fn name_key(&self) -> &'static str {
        "scene-topology"
    }

    fn legend(&self) -> Vec<LegendItem> {
        topology_legend()
    }

    fn camera_hint(&self) -> Option<CameraHint> {
        Some(topology_hint())
    }
}

pub fn topology_legend() -> Vec<LegendItem> {
    let fx = |e: TopoElem| Element::Effect(e as u8);
    let item = |id: &str, icon, covers: Vec<Element>| LegendItem {
        section: Section::Topology,
        title_key: format!("legend-topo-{id}-title"),
        body_key: format!("legend-topo-{id}-body"),
        icon,
        covers,
    };
    let mut v = vec![
        item("table", Icon::Badge("LAN|NET"), vec![fx(TopoElem::Halves)]),
        item(
            "gateway",
            Icon::Sphere(VisualClass::Plain, true),
            vec![fx(TopoElem::Gateway)],
        ),
        item(
            "lan-host",
            Icon::Sphere(VisualClass::Plain, false),
            vec![fx(TopoElem::LanHost)],
        ),
        item("subnet", Icon::OrbitRing(false), vec![fx(TopoElem::Subnet)]),
        item("switch", Icon::Frame, vec![fx(TopoElem::Switch)]),
        item(
            "net-host",
            Icon::Sphere(VisualClass::Tls, false),
            vec![fx(TopoElem::NetHost)],
        ),
        item(
            "provider",
            Icon::Badge("AS"),
            vec![fx(TopoElem::GroupProvider), fx(TopoElem::Attribution)],
        ),
        item(
            "owner",
            Icon::Badge("*.com"),
            vec![fx(TopoElem::GroupOwner)],
        ),
        item(
            "demo-providers",
            Icon::Badge("DEMO"),
            vec![fx(TopoElem::DemoProviders)],
        ),
        item("tld", Icon::Badge(".cz"), vec![fx(TopoElem::GroupTld)]),
        item(
            "unknown",
            Icon::OrbitRing(true),
            vec![fx(TopoElem::Unknown)],
        ),
        item(
            "multicast",
            Icon::Ridge(VisualClass::Broadcast),
            vec![fx(TopoElem::Multicast)],
        ),
        item(
            "edge",
            Icon::Comet(VisualClass::Tls),
            vec![
                fx(TopoElem::Edge),
                fx(TopoElem::EdgeThickness),
                fx(TopoElem::EdgeFade),
            ],
        ),
        item("idle", Icon::Badge("zzz"), vec![fx(TopoElem::Idle)]),
        item(
            "alert",
            Icon::Sphere(VisualClass::Anomaly, false),
            vec![fx(TopoElem::Alert)],
        ),
        item("new", Icon::Badge("NEW"), vec![fx(TopoElem::NewDevice)]),
        item(
            "returned",
            Icon::Badge(crate::hud::NOTICE_MARK),
            vec![fx(TopoElem::Returned)],
        ),
        item("layout", Icon::Orbit, vec![fx(TopoElem::Glide)]),
        item("labels", Icon::Labels, vec![fx(TopoElem::Labels)]),
        item("sampling", Icon::Badge("1:N"), vec![fx(TopoElem::Sampling)]),
    ];
    v.extend(hud_items());
    v.extend(panel_items());
    v.extend(class_items());
    v
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scene::assert_legend;

    #[test]
    fn legend_covers_every_element() {
        let all: Vec<Element> = TopoElem::ALL
            .iter()
            .map(|e| Element::Effect(*e as u8))
            .collect();
        assert_legend(&topology_legend(), &all);
    }

    #[test]
    fn group_keys_cycle() {
        let mut g = GroupBy::default();
        for want in [GroupBy::Owner, GroupBy::Tld, GroupBy::Provider] {
            g = g.next();
            assert_eq!(g, want);
        }
    }

    #[test]
    fn arcs_and_clusters_are_deterministic() {
        let keys: Vec<NodeKey> = (1..=40u8)
            .map(|i| NodeKey::Ip([192, 168, 1, i, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0], false))
            .collect();
        let mut a = BTreeMap::new();
        let mut b = BTreeMap::new();
        let ra = arcs(&keys, GW_POS, GW_R0, ARC_FROM, ARC_TO, &mut a);
        let rb = arcs(&keys, GW_POS, GW_R0, ARC_FROM, ARC_TO, &mut b);
        assert_eq!(a, b);
        assert_eq!(ra, rb);
        // Every LAN host of the gateway's subnet is on the LAN half.
        assert!(a.values().all(|p| p.x < 0.0), "{a:?}");
        // No two hosts on the same spot.
        let pts: Vec<&Vec3> = a.values().collect();
        for i in 0..pts.len() {
            for j in i + 1..pts.len() {
                assert!(pts[i].distance(*pts[j]) > 0.05);
            }
        }
        let mut c = BTreeMap::new();
        cluster(&keys, Vec3::X * 3.0, &mut c);
        assert_eq!(c.len(), keys.len());
    }

    use bitfrost_core::classifier::{Classifier, Config, RawPacket};
    use bitfrost_core::event::{Collect, StrKind};
    use bitfrost_core::parse::{LinkDir, linktype};
    use bitfrost_core::pktgen::{self, Eth, Ip, Proto};
    use bitfrost_core::rng::Rng;

    const HOST_MAC: [u8; 6] = [0x00, 0x1b, 0x21, 0x3a, 0x6c, 0x70];
    const ROUTER: [u8; 6] = [0x50, 0xc7, 0xbf, 0x5e, 0x10, 0x01];
    const NAS: [u8; 6] = [0x00, 0x11, 0x32, 0x8c, 0x4e, 0x20];
    const SWITCH: [u8; 6] = [0x00, 0x1b, 0x21, 0x0a, 0x0b, 0x0c];
    const S: u64 = 1_000_000_000;

    struct Run {
        c: Classifier,
        t: Topology,
        recs: std::collections::HashMap<(u8, u32), FlowRecord>,
    }

    impl Run {
        fn new() -> Run {
            let mut c = Classifier::new(Config::default());
            c.set_local_addrs([std::net::IpAddr::from([192, 168, 1, 10])]);
            Run {
                c,
                t: Topology::model(Palette::default()),
                recs: Default::default(),
            }
        }

        fn feed(&mut self, f: &[u8], ts: u64) {
            let mut out = Collect::default();
            let dir = if f[6..12] == HOST_MAC {
                LinkDir::Out
            } else {
                LinkDir::Unknown
            };
            let ev = self.c.process_with(
                &RawPacket {
                    ts_ns: ts,
                    linktype: linktype::ETHERNET,
                    data: f,
                    wire_len: f.len() as u32,
                    dir,
                    source_id: 0,
                },
                &mut out,
            );
            let now = ts as f64 / 1e9;
            for r in out.flows {
                self.recs.insert((r.source_id, r.flow_id), r);
            }
            for s in &out.strings {
                match s.kind {
                    StrKind::Anomaly => self.t.on_note(&s.text, now),
                    StrKind::Device => self.t.on_device_string(&s.text, now),
                    _ => {}
                }
            }
            if let Some(e) = ev {
                let rec = self.recs.get(&(e.source_id, e.flow_id)).copied();
                self.t.ingest(&e, e.flow_id, rec.as_ref(), now);
            }
            self.t.tick(now, None);
        }
    }

    fn tcp(sm: [u8; 6], dm: [u8; 6], s: [u8; 4], d: [u8; 4], dp: u16, payload: &[u8]) -> Vec<u8> {
        pktgen::frame(
            &Eth::new(sm, dm),
            Ip::v4(s, d),
            Proto::Tcp {
                sport: 40_000 + dp % 1000,
                dport: dp,
                flags: 0x18,
                seq: 1,
                ack: 1,
            },
            payload,
        )
    }

    fn v4(a: [u8; 4]) -> NodeKey {
        let mut b = [0u8; 16];
        b[..4].copy_from_slice(&a);
        NodeKey::Ip(b, false)
    }

    fn lldp() -> Vec<u8> {
        let mut f = vec![0x01, 0x80, 0xc2, 0, 0, 0x0e];
        f.extend_from_slice(&SWITCH);
        f.extend_from_slice(&[0x88, 0xcc, 0x02, 0x07, 0x04]);
        f.extend_from_slice(&SWITCH);
        f.extend_from_slice(&[0x04, 0x03, 0x05, b'g', b'7', 0x06, 0x02, 0x00, 0x78]);
        f.extend_from_slice(&[0x0a, 0x07]);
        f.extend_from_slice(b"sw-lab1");
        f.extend_from_slice(&[0, 0]);
        f
    }

    /// A small network: this host talks to two Internet servers through the
    /// router, to the NAS, the NAS announces itself by mDNS, a device ARPs.
    fn network(r: &mut Run, t0: u64) {
        let mut rng = Rng::new(7);
        let me = [192, 168, 1, 10];
        let yt = tcp(
            HOST_MAC,
            ROUTER,
            me,
            [8, 8, 8, 8],
            443,
            &pktgen::tls_client_hello("www.youtube.com", &mut rng),
        );
        let cz = tcp(
            HOST_MAC,
            ROUTER,
            me,
            [192, 0, 2, 5],
            443,
            &pktgen::tls_client_hello("files.example.cz", &mut rng),
        );
        let nas = tcp(
            HOST_MAC,
            NAS,
            me,
            [192, 168, 1, 20],
            445,
            b"\0\0\0\x10hello-nas-smb",
        );
        let mdns = pktgen::frame(
            &Eth::new(NAS, [0x01, 0x00, 0x5e, 0, 0, 0xfb]),
            Ip::v4([192, 168, 1, 20], [224, 0, 0, 251]),
            Proto::Udp {
                sport: 5353,
                dport: 5353,
            },
            &pktgen::mdns_announce("nas", "_smb._tcp", "nas", [192, 168, 1, 20]),
        );
        let arp = pktgen::arp_request(
            [0x00, 0x11, 0x32, 1, 2, 3],
            [192, 168, 1, 30],
            [192, 168, 1, 1],
        );
        for (i, f) in [yt, cz, nas, mdns, arp].iter().enumerate() {
            r.feed(f, t0 + i as u64 * S / 10);
        }
    }

    #[test]
    fn map_from_real_packets() {
        let mut r = Run::new();
        network(&mut r, S);
        assert!(
            r.t.switches().is_empty(),
            "no switch without an announcement"
        );
        r.feed(&lldp(), 2 * S);
        let t = &r.t;
        assert_eq!(t.gateway(), Some(ROUTER));
        assert_eq!(t.switches(), vec![(SWITCH, Some("sw-lab1".to_string()))]);
        let nodes = t.nodes();
        let side = |k: NodeKey| nodes.iter().find(|n| n.0 == k).map(|n| n.1);
        assert_eq!(side(v4([192, 168, 1, 10])), Some(Side::Lan));
        assert_eq!(side(v4([192, 168, 1, 20])), Some(Side::Lan));
        assert_eq!(side(v4([192, 168, 1, 30])), Some(Side::Lan), "ARP sender");
        assert_eq!(side(v4([8, 8, 8, 8])), Some(Side::Internet));
        assert_eq!(side(v4([224, 0, 0, 251])), Some(Side::Multicast));
        // Multicast is its own kind of edge.
        let edges = t.edges();
        assert!(edges.iter().any(|e| e.1 == v4([224, 0, 0, 251]) && e.2));
        assert!(edges.iter().any(|e| e.1 == v4([8, 8, 8, 8]) && !e.2));
        // Provider: the ASN table knows 8.8.8.8, not a documentation address.
        let g = t.groups();
        assert!(
            g.iter()
                .any(|(g, _)| matches!(g, Group::Known(s) if s.starts_with("AS15169 "))),
            "{g:?}"
        );
        assert!(g.contains(&(Group::Unknown, 1)), "{g:?}");
    }

    /// Mirror mode (rc7): the hub is the capture's inferred gateway, a
    /// second gateway is labelled where it stands, nothing is this host.
    #[test]
    fn mirror_mode_hub_is_the_inferred_gateway() {
        use bitfrost_probe::mirror::{self, GW1_MAC, GW2_MAC, Kind};
        let frames = mirror::capture(Kind::TwoGateways, 15, None);
        let mut c = Classifier::new(Config::default());
        c.set_vantage(bitfrost_core::netmodel::Vantage::Interface, &[]);
        let mut t = Topology::model(Palette::default());
        let mut recs = std::collections::HashMap::new();
        let mut hosts = HostDir::new();
        for f in &frames {
            let mut out = Collect::default();
            let ev = c.process_with(
                &RawPacket {
                    ts_ns: f.ts_ns,
                    linktype: f.linktype,
                    data: &f.data,
                    wire_len: f.data.len() as u32,
                    dir: LinkDir::Unknown,
                    source_id: 0,
                },
                &mut out,
            );
            let now = (f.ts_ns - frames[0].ts_ns) as f64 / 1e9;
            for r in out.flows {
                hosts.on_record(&r);
                recs.insert((r.source_id, r.flow_id), r);
            }
            if let Some(e) = ev {
                let rec = recs.get(&(e.source_id, e.flow_id)).copied();
                t.ingest(&e, e.flow_id, rec.as_ref(), now);
            }
        }
        hosts.set_net(c.net.snapshot());
        assert!(hosts.net.mirror());
        t.tick(20.0, Some(&hosts));
        let first = hosts.net.gateways[0].mac.unwrap();
        assert_eq!(t.gateway(), Some(first));
        assert!(t.gw_inferred);
        let other = if first == GW1_MAC { GW2_MAC } else { GW1_MAC };
        assert_eq!(t.extra_gw, vec![other]);
        // No address of the map is this host.
        assert!(t.nodes().iter().all(|n| match n.0 {
            NodeKey::Ip(ip, v6) => !hosts.this_host.is_this(&ip, v6),
            _ => true,
        }));
        bitfrost_core::netmodel::set_thread_nets(None);
    }

    /// Feed the routed-subnet fixture (rc8) as the viewer does: records to
    /// the host directory, the capture's snapshot read once a second.
    fn routed_map(mirror: bool) -> (Topology, HostDir) {
        routed_map_with(mirror, Vec::new())
    }

    /// As [`routed_map`], with `extra` frames after the fixture's.
    fn routed_map_with(
        mirror: bool,
        extra: Vec<bitfrost_probe::fixtures::Frame>,
    ) -> (Topology, HostDir) {
        use bitfrost_core::identity::{LocalIdentity, ThisHost};
        use bitfrost_core::netmodel::{Cidr, Vantage};
        use bitfrost_probe::routed::{self, GW, LINK_NET, ME};
        let mut c = Classifier::new(Config::default());
        let mut hosts = HostDir::new();
        if mirror {
            c.set_vantage(Vantage::Interface, &[]);
        } else {
            let me = std::net::IpAddr::from(ME);
            c.set_vantage(Vantage::Interface, &[me]);
            c.set_local_addrs([me]);
            c.set_iface_nets(
                vec![Cidr::parse(LINK_NET).unwrap()],
                vec![std::net::IpAddr::from(GW)],
            );
            hosts.this_host = ThisHost::new(vec![LocalIdentity {
                iface: "eth0".into(),
                addrs: vec![me],
                gateways: vec![std::net::IpAddr::from(GW)],
                mac: Some(routed::ME_MAC),
                nets: vec![Cidr::parse(LINK_NET).unwrap()],
            }]);
        }
        let shared = bitfrost_core::netmodel::shared();
        c.set_net_shared(shared.clone());
        let mut seen = u64::MAX;
        let mut t = Topology::model(Palette::default());
        let mut recs = std::collections::HashMap::new();
        let mut frames = routed::capture(60);
        frames.extend(extra);
        let t0 = frames[0].ts_ns;
        for f in &frames {
            let mut out = Collect::default();
            let ev = c.process_with(
                &RawPacket {
                    ts_ns: f.ts_ns,
                    linktype: f.linktype,
                    data: &f.data,
                    wire_len: f.data.len() as u32,
                    dir: LinkDir::Unknown,
                    source_id: 0,
                },
                &mut out,
            );
            let snap = shared.lock().unwrap().clone();
            if snap.generation != seen {
                seen = snap.generation;
                hosts.set_net(snap);
            }
            let now = (f.ts_ns - t0) as f64 / 1e9;
            for r in out.flows {
                hosts.on_record(&r);
                recs.insert((r.source_id, r.flow_id), r);
            }
            for s in &out.strings {
                if s.kind == StrKind::Anomaly {
                    t.on_note(&s.text, now);
                }
            }
            if let Some(e) = ev {
                let rec = recs.get(&(e.source_id, e.flow_id)).copied();
                t.ingest(&e, e.flow_id, rec.as_ref(), now);
            }
        }
        t.tick(61.0, Some(&hosts));
        (t, hosts)
    }

    /// A host on another private subnet behind the router, in a long SSH
    /// session: the gateway keeps its own address and MAC, the SSH server
    /// is its own node in a group behind the gateway (rc8).
    fn assert_routed_map(t: &Topology, hosts: &HostDir, inferred: bool) {
        use bitfrost_probe::routed::{GW, GW_MAC, NAS, NAS_MAC, ROUTED_NET, SSH, WEB};
        let ui = Ui::new(
            crate::i18n::Lang::En,
            crate::ui::Privacy::Lab,
            Default::default(),
        );
        assert_eq!(t.gateway(), Some(GW_MAC));
        let mut gw = [0u8; 16];
        gw[..4].copy_from_slice(&GW);
        assert_eq!(t.gateway_ip(), Some((gw, false)));
        assert_eq!(t.gw_inferred, inferred);
        // The label: the gateway's own address and MAC, never the SSH
        // server's address.
        let lines: Vec<String> = t
            .gateway_lines(&ui, hosts, [1.0; 4], [1.0; 4])
            .into_iter()
            .map(|l| l.0)
            .collect();
        let text = lines.join(" | ");
        assert!(text.contains("172.16.10.254"), "{text}");
        assert!(text.contains("00:00:5e:00:53:fe"), "{text}");
        assert!(!text.contains("172.16.20."), "{text}");
        // The routed hosts: their own nodes, no MAC, LAN side, not the hub.
        for h in [SSH, WEB] {
            let k = v4(h);
            let side = t.nodes().iter().find(|n| n.0 == k).map(|n| n.1);
            assert_eq!(side, Some(Side::Lan), "{h:?}");
            assert_eq!(t.node_mac(&k), None, "{h:?} is not the router");
            assert!(t.positions().iter().any(|(pk, p)| *pk == k && *p != GW_POS));
            let mut a = [0u8; 16];
            a[..4].copy_from_slice(&h);
            assert_eq!(hosts.mac(&a, false), None);
            assert!(
                !matches!(hosts.name(&a, false), Some(HostName::Vendor(_))),
                "not named after the router's vendor"
            );
        }
        // On-link hosts keep their MAC.
        assert_eq!(t.node_mac(&v4(NAS)), Some(NAS_MAC));
        // The routed subnet is a group behind the gateway; the gateway's
        // own subnet is not.
        let groups = t.subnet_groups();
        assert!(
            groups.contains(&(ROUTED_NET.to_string(), 2, true)),
            "{groups:?}"
        );
        assert!(
            groups.iter().all(|g| !(g.0 == "172.16.10.0/24" && g.2)),
            "{groups:?}"
        );
        assert!(
            ui.ta(
                "topo-subnet-behind",
                &[("subnet", "x".into()), ("n", 2u32.into())]
            )
            .contains("behind the gateway")
        );
        bitfrost_core::netmodel::set_thread_nets(None);
    }

    /// Traffic between two on-link hosts is a direct edge, even when its
    /// frames carry the router's MAC (proxy ARP, client isolation); traffic
    /// to a routed host and to the Internet runs via the gateway (rc9).
    #[test]
    fn on_link_pairs_are_direct_edges_routed_pairs_go_via_the_gateway() {
        use bitfrost_probe::routed::{GW_MAC, ME, ME_MAC, NAS, SSH, WEB, WS};
        // This host talks to the workstation through the router's MAC.
        let last = bitfrost_probe::routed::capture(60).last().unwrap().ts_ns;
        let extra: Vec<bitfrost_probe::fixtures::Frame> = (0..6u64)
            .map(|i| {
                let (eth, ip) = if i % 2 == 0 {
                    (Eth::new(ME_MAC, GW_MAC), Ip::v4(ME, WS))
                } else {
                    (Eth::new(GW_MAC, ME_MAC), Ip::v4(WS, ME))
                };
                let (sport, dport) = if i % 2 == 0 {
                    (45000, 8080)
                } else {
                    (8080, 45000)
                };
                bitfrost_probe::fixtures::Frame {
                    ts_ns: last + (i + 1) * 10_000_000,
                    linktype: linktype::ETHERNET,
                    iface: 0,
                    data: pktgen::frame(
                        &eth,
                        ip,
                        Proto::Tcp {
                            sport,
                            dport,
                            flags: 0x18,
                            seq: 1 + i as u32,
                            ack: 1,
                        },
                        b"GET / HTTP/1.1\r\n\r\n",
                    ),
                }
            })
            .collect();
        for mirror in [false, true] {
            let (t, hosts) = routed_map_with(mirror, extra.clone());
            let routes = t.routes();
            let via = |a: [u8; 4], b: [u8; 4]| {
                let (ka, kb) = (v4(a), v4(b));
                let r: Vec<bool> = routes
                    .iter()
                    .filter(|r| (r.0 == ka && r.1 == kb) || (r.0 == kb && r.1 == ka))
                    .map(|r| r.2)
                    .collect();
                assert!(!r.is_empty(), "no edge {a:?} – {b:?} (mirror {mirror})");
                r.iter().all(|v| *v)
            };
            let direct = |a: [u8; 4], b: [u8; 4]| {
                let (ka, kb) = (v4(a), v4(b));
                let r: Vec<bool> = routes
                    .iter()
                    .filter(|r| (r.0 == ka && r.1 == kb) || (r.0 == kb && r.1 == ka))
                    .map(|r| r.2)
                    .collect();
                !r.is_empty() && r.iter().all(|v| !*v)
            };
            assert!(direct(ME, NAS), "on-link pair (mirror {mirror})");
            assert!(
                direct(ME, WS),
                "on-link pair through the router MAC (mirror {mirror})"
            );
            assert!(via(ME, SSH), "routed pair (mirror {mirror})");
            assert!(via(ME, WEB), "routed pair (mirror {mirror})");
            assert!(
                routes
                    .iter()
                    .any(|r| matches!(r.1, NodeKey::Ip(a, false) if a[0] == 192 || a[0] == 198 || a[0] == 203)
                        && r.2),
                "Internet traffic via the gateway (mirror {mirror})"
            );
            drop(hosts);
            bitfrost_core::netmodel::set_thread_nets(None);
        }
    }

    #[test]
    fn routed_subnet_behind_the_gateway_host_mode() {
        let (t, hosts) = routed_map(false);
        assert!(!hosts.net.mirror());
        assert_routed_map(&t, &hosts, false);
    }

    #[test]
    fn routed_subnet_behind_the_gateway_mirror_mode() {
        let (t, hosts) = routed_map(true);
        assert!(hosts.net.mirror());
        assert!(hosts.this_host.addrs().is_empty());
        assert_routed_map(&t, &hosts, true);
    }

    #[test]
    fn grouping_keys_follow_their_data_source() {
        let mut r = Run::new();
        network(&mut r, S);
        r.t.next_group();
        r.t.tick(3.0, None);
        let g = r.t.groups();
        assert!(g.contains(&(Group::Known("Google".into()), 1)), "{g:?}");
        assert!(g.contains(&(Group::Unknown, 1)), "{g:?}");
        r.t.next_group();
        r.t.tick(3.1, None);
        let g = r.t.groups();
        assert!(g.contains(&(Group::Known(".com".into()), 1)), "{g:?}");
        assert!(g.contains(&(Group::Known(".cz".into()), 1)), "{g:?}");
    }

    #[test]
    fn hosts_stay_when_quiet_and_edges_fade() {
        let mut r = Run::new();
        network(&mut r, S);
        let before: Vec<NodeKey> = r.t.nodes().iter().map(|n| n.0).collect();
        r.t.tick(10.0, None);
        assert!(!r.t.edges().is_empty());
        r.t.tick(120.0, None);
        let after = r.t.nodes();
        assert_eq!(after.iter().map(|n| n.0).collect::<Vec<_>>(), before);
        assert!(after.iter().all(|n| n.2), "every host idle: {after:?}");
        assert!(r.t.edges().is_empty(), "flows ended");
    }

    #[test]
    fn same_packets_same_map() {
        let run = || {
            let mut r = Run::new();
            network(&mut r, S);
            r.feed(&lldp(), 2 * S);
            for k in 0..40 {
                r.t.tick(2.5 + k as f64 * 0.1, None);
            }
            r.t.positions()
        };
        assert_eq!(run(), run());
    }

    #[test]
    fn edge_width_follows_throughput() {
        assert!(Topology::edge_width(0.0) > 0.0);
        assert!(Topology::edge_width(1e6) > Topology::edge_width(1e4));
        assert!(Topology::edge_width(1e12) <= 0.045);
    }
}
