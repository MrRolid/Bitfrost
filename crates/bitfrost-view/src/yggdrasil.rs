//! Yggdrasil (SCENES 3.3): the DNS hierarchy as a tree, grown only from
//! real DNS, mDNS and LLMNR messages (the DnsSample channel).
//!
//! - The root at the bottom is the resolver. A question for
//!   `api.github.com` grows the branch root → `com` → `github.com` →
//!   `api.github.com`; no branch exists without a real question behind it
//!   (a response counts too: it repeats its question).
//! - Branch thickness = questions for names in that branch in the last
//!   five minutes (log scale); leaf size = questions for that very name.
//! - Leaf = the state of the name's last answer: a green leaf when it was
//!   answered, a red ring for NXDOMAIN, a pale ring for an empty answer
//!   (NODATA), an orange ring for other errors, a white bud while the
//!   question waits, a grey bud when no answer came within 5 s.
//! - An answer's TTL is the leaf's life: it yellows in the last part of
//!   the TTL and falls when the TTL runs out. Negative and unanswered
//!   leaves fall a minute after their last question.
//! - A CNAME chain is a graft: the alias target grows where it belongs in
//!   the tree and a dashed cyan graft joins the two.
//! - A question sends a light pulse from the root to its leaf (every N-th
//!   above the budget, HUD "1:N"); the answer makes the leaf flash.
//! - Layout is a pure function of the names (hash → angle), so the same
//!   name always grows in the same place.
//!
//! - A DNS tunnel the Watcher found: the branch of its domain and all
//!   names under it are red for [`TUNNEL_HOLD_S`] after the last note, and
//!   the domain's label names the client that asks.
//!
//! Without DNS traffic nothing moves; the tree only loses leaves as their
//! TTLs run out.
//!
//! The tree is never a black panel (rc9): the root is always drawn, and
//! when no plain DNS message arrived for [`QUIET_S`] a caption says so –
//! DNS over HTTPS / TLS is encrypted and cannot be shown – with the number
//! of encrypted DNS flows seen (DoT on port 853, DoH by the server name of
//! well-known resolvers). Each panel keeps the DNS messages of the last
//! [`HISTORY_S`] while it shows another scene, so switching to the tree
//! (key 6) on a live network shows what was asked, not an empty tree that
//! waits for the next uncached question.

use std::collections::{BTreeMap, VecDeque};

use bitfrost_core::markup as mk;
use bitfrost_core::watch::{self, Detector};
use bitfrost_core::{DnsSample, VisualClass, l7};
use glam::Vec3;

use crate::camera::OrbitCam;
use crate::gpu::GpuCtx;
use crate::hud::TextBatch;
use crate::labels;
use crate::labelstyle::{self, LabelCtx};
use crate::planetarium::mix;
use crate::prims::{PrimGpu, Prims, Style};
use crate::renderer::{Draw3d, GpuShared};
use crate::sampling::Sampler;
use crate::scene::{
    CameraHint, Element, Icon, LeafIcon, LegendItem, Scene, Section, hud_items, panel_items,
};
use crate::ui::Ui;

/// Question window for thickness and leaf size: 30 buckets of 10 s.
pub const BUCKET_S: i64 = 10;
pub const BUCKETS: usize = 30;
/// A question without an answer for this long is "unanswered".
pub const PENDING_S: f64 = 5.0;
/// NXDOMAIN, empty, error and unanswered leaves stay this long after the
/// last question (their negative TTL is not decoded).
pub const NEG_HOLD_S: f64 = 60.0;
/// A leaf yellows during the last fifth of its TTL, at most 30 s.
pub const YELLOW_FRAC: f64 = 0.2;
pub const YELLOW_MAX_S: f64 = 30.0;
pub const FALL_S: f64 = 2.5;
/// A new branch grows out over this time.
pub const GROW_S: f64 = 1.0;
/// No plain DNS for this long: the caption about encrypted DNS.
pub const QUIET_S: f64 = 60.0;
/// A tunnel's branch stays red this long after the Watcher's last note
/// about it (updates come every few seconds while it goes on).
pub const TUNNEL_HOLD_S: f64 = 60.0;
/// DNS messages a panel keeps for a later switch to the tree.
pub const HISTORY_S: f64 = 300.0;
pub const HISTORY_MAX: usize = 4096;

/// Server names of public DNS-over-HTTPS resolvers (DoH; a TLS or QUIC
/// flow to one of them carries encrypted DNS).
pub const DOH_HOSTS: [&str; 22] = [
    "dns.google",
    "dns.google.com",
    "dns64.dns.google",
    "cloudflare-dns.com",
    "one.one.one.one",
    "dns.quad9.net",
    "dns9.quad9.net",
    "dns10.quad9.net",
    "dns11.quad9.net",
    "doh.opendns.com",
    "dns.nextdns.io",
    "doh.cleanbrowsing.org",
    "dns.adguard.com",
    "dns.adguard-dns.com",
    "doh.mullvad.net",
    "dns.mullvad.net",
    "doh.dns.sb",
    "dns.alidns.com",
    "doh.pub",
    "odvr.nic.cz",
    "doh.libredns.gr",
    "dns.controld.com",
];

/// A flow record of encrypted DNS: DoT (port 853) or a TLS / QUIC flow to
/// a known DoH resolver (also its subdomains, e.g.
/// `mozilla.cloudflare-dns.com`).
pub fn encrypted_dns(r: &bitfrost_core::FlowRecord) -> bool {
    if r.l7 == l7::DOT {
        return true;
    }
    if r.name_kind != bitfrost_core::NameKind::Sni {
        return false;
    }
    let n = r.name().trim_end_matches('.').to_ascii_lowercase();
    DOH_HOSTS
        .iter()
        .any(|h| n == *h || n.strip_suffix(h).is_some_and(|p| p.ends_with('.')))
}
pub const FLASH_S: f64 = 0.8;
pub const PULSE_S: f32 = 0.8;
/// Pulses per second before sampling.
pub const PULSE_BUDGET: f32 = 120.0;
/// Deepest level drawn as its own branch; longer names end in one leaf.
pub const MAX_DEPTH: usize = 7;
/// Names kept at most (beyond, new names are counted, not grown).
pub const NODES_CAP: usize = 20_000;
/// Leaves drawn at most; beyond, every N-th in name order (HUD "1:N").
pub const LEAVES_MAX: usize = 2_500;
pub const NEW_S: f64 = 10.0;
pub const LABEL_PX: f32 = 54.0;
pub const LABELS_MIN: usize = 3;
pub const LABELS_MAX: usize = 18;
pub const LABELS_EXTRA: usize = 6;
pub const PRIM_CAP: usize = 131_072;
const FOV_Y: f32 = 40.0;
const EASE_S: f64 = 0.25;
/// Radius and height of each level (cylinder coordinates).
/// TLDs stand close to the trunk; their domains spread around most of
/// the circle, so even one busy TLD makes a round crown.
const RHO: [f32; MAX_DEPTH + 1] = [0.0, 0.36, 1.25, 1.62, 1.9, 2.12, 2.3, 2.45];
const HEIGHT: [f32; MAX_DEPTH + 1] = [0.0, 0.8, 1.6, 2.15, 2.6, 2.95, 3.25, 3.5];
/// Angular spread of a node's children around its own angle.
const SPREAD: [f32; MAX_DEPTH + 1] = [0.0, std::f32::consts::TAU, 4.7, 0.9, 0.6, 0.45, 0.34, 0.27];

const WOOD: [f32; 3] = [0.62, 0.43, 0.25];
const GREEN: [f32; 3] = [0.35, 0.95, 0.42];
const YELLOW: [f32; 3] = [1.0, 0.82, 0.2];
const BROWN: [f32; 3] = [0.55, 0.33, 0.12];
const RED: [f32; 3] = [1.0, 0.28, 0.24];
const PALE: [f32; 3] = [0.72, 0.78, 0.86];
const ORANGE: [f32; 3] = [1.0, 0.58, 0.18];
const BUD: [f32; 3] = [0.92, 0.96, 1.0];
const GREY: [f32; 3] = [0.42, 0.44, 0.48];
const GRAFT: [f32; 3] = [0.35, 0.9, 1.0];
const PULSE: [f32; 3] = [1.0, 0.95, 0.72];
const ROOT: [f32; 3] = [1.0, 0.86, 0.55];
const TUNNEL: [f32; 3] = [1.0, 0.16, 0.14];

/// Objects and effects (legend coverage).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum YggElem {
    Root,
    Branch,
    Thickness,
    Leaf,
    LeafSize,
    Pending,
    Unanswered,
    NxDomain,
    Empty,
    Error,
    Graft,
    Yellowing,
    Falling,
    Pulse,
    Flash,
    Growth,
    Labels,
    Sampling,
    Tunnel,
}

impl YggElem {
    pub const ALL: [YggElem; 19] = [
        YggElem::Root,
        YggElem::Branch,
        YggElem::Thickness,
        YggElem::Leaf,
        YggElem::LeafSize,
        YggElem::Pending,
        YggElem::Unanswered,
        YggElem::NxDomain,
        YggElem::Empty,
        YggElem::Error,
        YggElem::Graft,
        YggElem::Yellowing,
        YggElem::Falling,
        YggElem::Pulse,
        YggElem::Flash,
        YggElem::Growth,
        YggElem::Labels,
        YggElem::Sampling,
        YggElem::Tunnel,
    ];
}

/// State of a name's last answer.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum LeafState {
    /// The question waits for its answer.
    Pending,
    /// Answered; the leaf lives until `expires` (answer time + TTL).
    Answered {
        ttl: f64,
        expires: f64,
    },
    Empty,
    NxDomain,
    Error,
    /// No answer within [`PENDING_S`].
    Unanswered,
    /// Expired, falling since the given time.
    Falling {
        since: f64,
        from: LeafKind,
    },
}

/// What a falling leaf was.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LeafKind {
    Answered,
    Negative,
}

/// Full names of the nodes from the TLD down to `name`. Reverse lookups
/// (`…in-addr.arpa`, `…ip6.arpa`) keep the address as one leaf; names
/// deeper than [`MAX_DEPTH`] end in one leaf.
pub fn path(name: &str) -> Vec<String> {
    let name = name.trim_end_matches('.');
    if name.is_empty() {
        return Vec::new();
    }
    for rev in ["in-addr.arpa", "ip6.arpa"] {
        if let Some(head) = name.strip_suffix(rev)
            && let Some(head) = head.strip_suffix('.')
            && !head.is_empty()
        {
            return vec!["arpa".into(), rev.into(), name.into()];
        }
    }
    let labels: Vec<&str> = name.split('.').filter(|l| !l.is_empty()).collect();
    let n = labels.len();
    let mut out = Vec::with_capacity(n.min(MAX_DEPTH));
    for k in 1..=n.min(MAX_DEPTH - 1) {
        out.push(labels[n - k..].join("."));
    }
    if n > MAX_DEPTH - 1 {
        out.push(labels.join("."));
    }
    out
}

/// Tunnels kept at most.
const TUNNELS: usize = 8;

/// The tunnel a Watcher note is about, if it is about one.
pub fn tunnel_of(text: &str, now: f64) -> Option<Tunnel> {
    let v = watch::decode(text).filter(|v| v.det == Detector::DnsTunnel)?;
    let raw = |key: &str| v.fields.iter().find(|(k, _)| *k == key).map(|f| f.1);
    Some(Tunnel {
        domain: v.field("domain")?,
        client: v.culprit().and_then(|c| c.ip),
        client_text: raw("client").unwrap_or_default().to_string(),
        seen: now,
    })
}

fn name_hash(s: &str) -> u32 {
    s.bytes().fold(0x811c_9dc5u32, |h, b| {
        mix(h ^ b as u32).wrapping_add(0x9e37)
    })
}

fn unit(h: u32) -> f32 {
    (h >> 8) as f32 / (1u32 << 24) as f32
}

fn ease(dt: f64) -> f32 {
    if dt <= 0.0 {
        0.0
    } else {
        (1.0 - (-dt / EASE_S).exp()) as f32
    }
}

fn approach(v: &mut f32, target: f32, k: f32, eps: f32) {
    if k <= 0.0 {
        return;
    }
    let d = target - *v;
    if d.abs() <= eps {
        *v = target;
    } else {
        *v += d * k;
    }
}

fn lerp3(a: [f32; 3], b: [f32; 3], t: f32) -> [f32; 3] {
    let t = t.clamp(0.0, 1.0);
    [
        a[0] + (b[0] - a[0]) * t,
        a[1] + (b[1] - a[1]) * t,
        a[2] + (b[2] - a[2]) * t,
    ]
}

/// Branch thickness for the questions of a branch in the window.
pub fn thickness(questions: f32) -> f32 {
    if questions <= 0.0 {
        0.0035
    } else {
        (0.0045 + 0.0032 * (1.0 + questions).log2()).min(0.034)
    }
}

/// Leaf radius for the questions of one name in the window.
pub fn leaf_size(questions: f32) -> f32 {
    (0.013 + 0.0065 * (1.0 + questions).log2()).min(0.055)
}

/// Position of a node: angle from its parent's angle and its own hash,
/// radius and height by level.
fn place(depth: usize, hash: u32, parent_angle: f32) -> (f32, Vec3) {
    let d = depth.min(MAX_DEPTH);
    let angle = if d <= 1 {
        unit(hash) * std::f32::consts::TAU
    } else {
        parent_angle + (unit(hash) - 0.5) * SPREAD[d]
    };
    let lift = (unit(mix(hash ^ 0x51ed)) - 0.5) * 0.16;
    let y = HEIGHT[d] + if d > 0 { lift } else { 0.0 };
    (
        angle,
        Vec3::new(angle.cos() * RHO[d], y, angle.sin() * RHO[d]),
    )
}

/// Point `t` on the branch from `p` (parent) to `c`: up first, then out.
fn branch_at(p: Vec3, c: Vec3, t: f32) -> Vec3 {
    let k = Vec3::new(p.x * 0.7 + c.x * 0.3, c.y, p.z * 0.7 + c.z * 0.3);
    let u = 1.0 - t;
    p * (u * u) + k * (2.0 * u * t) + c * (t * t)
}

struct Node {
    parent: String,
    depth: usize,
    hash: u32,
    angle: f32,
    pos: Vec3,
    born: f64,
    children: u32,
    /// Own questions per 10 s bucket.
    buckets: [(i64, u32); BUCKETS],
    total: u64,
    last_query: f64,
    /// Questions in the window: own and of the whole branch (in `tick`).
    own: f32,
    sub: f32,
    thick: f32,
    size: f32,
    leaf: Option<LeafState>,
    flash: f64,
    /// CNAME: this name is an alias of the target.
    graft: Option<String>,
    pid: u32,
    /// mDNS / LLMNR rather than unicast DNS.
    local: bool,
}

struct Pulse {
    node: String,
    born: f64,
    pid: u32,
}

/// A DNS tunnel from the Watcher's evidence.
#[derive(Clone, Debug, PartialEq)]
pub struct Tunnel {
    pub domain: String,
    /// The client that asks: (address, IPv6), and as marked-up text.
    pub client: Option<([u8; 16], bool)>,
    pub client_text: String,
    /// Time of the last note (scene time).
    pub seen: f64,
}

pub struct Yggdrasil {
    pub cam: OrbitCam,
    nodes: BTreeMap<String, Node>,
    pulses: VecDeque<Pulse>,
    sampler: Sampler,
    budget: f32,
    now: f64,
    last_tick: f64,
    frame_dt: f32,
    /// Leaves drawn 1:N.
    leaf_n: usize,
    /// Names not grown because the tree is full.
    overflow: u64,
    /// Questions per 10 s (whole panel) for the HUD.
    rate: [(i64, u32); 6],
    prims: Prims,
    /// None in the unit tests (no GPU).
    gpu: Option<PrimGpu>,
    /// The last plain (unicast, unencrypted) DNS message.
    last_plain: Option<f64>,
    /// Encrypted DNS flows seen in the last [`QUIET_S`] (set by the viewer).
    encrypted: u32,
    tunnels: Vec<Tunnel>,
}

impl Yggdrasil {
    /// Encrypted DNS flows (DoH / DoT) seen recently, for the caption.
    pub fn set_encrypted(&mut self, n: u32) {
        self.encrypted = n;
    }

    /// No plain DNS for [`QUIET_S`] (or never): the caption is shown.
    pub fn quiet(&self) -> bool {
        self.last_plain.is_none_or(|t| self.now - t >= QUIET_S)
    }

    /// Sampling budget (per second) of the quality preset; the sampler
    /// starts over when it changes.
    pub fn set_budget(&mut self, per_s: f32) {
        if (per_s - self.budget).abs() > 1e-3 {
            self.budget = per_s;
            self.sampler = Sampler::new(per_s);
        }
    }

    /// Content box for automatic framing: every node of the tree (with
    /// room for the leaf labels); the root alone (and its caption) while
    /// the tree is empty.
    pub fn content_bounds(&self) -> Option<(Vec3, Vec3)> {
        crate::camera::bounds_of(
            std::iter::once(Vec3::ZERO).chain(self.nodes.values().map(|n| n.pos)),
            0.12,
            0.6,
        )
    }

    pub fn new(ctx: &GpuCtx, shared: &GpuShared) -> Yggdrasil {
        Yggdrasil {
            cam: yggdrasil_hint().cam(),
            nodes: BTreeMap::new(),
            pulses: VecDeque::new(),
            sampler: Sampler::new(PULSE_BUDGET),
            budget: PULSE_BUDGET,
            now: 0.0,
            last_tick: 0.0,
            frame_dt: 0.0,
            leaf_n: 1,
            overflow: 0,
            rate: [(i64::MIN, 0); 6],
            prims: Prims::new(PRIM_CAP),
            gpu: Some(PrimGpu::new(ctx, shared, "yggdrasil", PRIM_CAP)),
            last_plain: None,
            encrypted: 0,
            tunnels: Vec::new(),
        }
    }

    /// The tree without a GPU (tests).
    #[cfg(test)]
    fn model() -> Yggdrasil {
        Yggdrasil {
            cam: yggdrasil_hint().cam(),
            nodes: BTreeMap::new(),
            pulses: VecDeque::new(),
            sampler: Sampler::new(PULSE_BUDGET),
            budget: PULSE_BUDGET,
            now: 0.0,
            last_tick: 0.0,
            frame_dt: 0.0,
            leaf_n: 1,
            overflow: 0,
            rate: [(i64::MIN, 0); 6],
            prims: Prims::new(PRIM_CAP),
            gpu: None,
            last_plain: None,
            encrypted: 0,
            tunnels: Vec::new(),
        }
    }

    /// An anomaly note of the Watcher: only DNS tunnels belong to the tree.
    pub fn on_note(&mut self, text: &str, now: f64) {
        let Some(t) = tunnel_of(text, now) else {
            return;
        };
        self.add_tunnel(t);
    }

    /// A tunnel (also one the panel remembered from before the switch to
    /// the tree).
    pub fn add_tunnel(&mut self, t: Tunnel) {
        self.tunnels
            .retain(|o| (&o.domain, &o.client) != (&t.domain, &t.client));
        self.tunnels.push(t);
        if self.tunnels.len() > TUNNELS {
            self.tunnels.remove(0);
        }
    }

    /// The tunnel a name belongs to: its domain or anything under it.
    fn tunnel(&self, name: &str) -> Option<&Tunnel> {
        self.tunnels.iter().rev().find(|t| {
            self.now - t.seen < TUNNEL_HOLD_S
                && name
                    .strip_suffix(t.domain.as_str())
                    .is_some_and(|p| p.is_empty() || p.ends_with('.'))
        })
    }

    /// Names drawn as part of a tunnel now (tests).
    pub fn tunnel_names(&self) -> Vec<String> {
        self.nodes
            .keys()
            .filter(|k| self.tunnel(k).is_some())
            .cloned()
            .collect()
    }

    /// Make sure every node on the way to `name` exists; returns whether
    /// the leaf node exists afterwards.
    fn grow(&mut self, name: &str, now: f64, local: bool) -> bool {
        let p = path(name);
        if p.is_empty() {
            return false;
        }
        if !self.nodes.contains_key("") {
            self.nodes.insert(
                String::new(),
                Self::node(String::new(), 0, 0, 0.0, Vec3::ZERO, now, local),
            );
        }
        let mut parent = String::new();
        for (i, full) in p.iter().enumerate() {
            if !self.nodes.contains_key(full) {
                if self.nodes.len() >= NODES_CAP {
                    self.overflow += 1;
                    return false;
                }
                let pa = self.nodes.get(&parent).map_or(0.0, |n| n.angle);
                let hash = name_hash(full);
                let (angle, pos) = place(i + 1, hash, pa);
                let n = Self::node(parent.clone(), i + 1, hash, angle, pos, now, local);
                self.nodes.insert(full.clone(), n);
                if let Some(pn) = self.nodes.get_mut(&parent) {
                    pn.children += 1;
                }
            }
            parent = full.clone();
        }
        true
    }

    fn node(
        parent: String,
        depth: usize,
        hash: u32,
        angle: f32,
        pos: Vec3,
        now: f64,
        local: bool,
    ) -> Node {
        Node {
            parent,
            depth,
            hash,
            angle,
            pos,
            born: now,
            children: 0,
            buckets: [(i64::MIN, 0); BUCKETS],
            total: 0,
            last_query: now,
            own: 0.0,
            sub: 0.0,
            thick: thickness(0.0),
            size: leaf_size(0.0),
            leaf: None,
            flash: f64::NEG_INFINITY,
            graft: None,
            pid: 0,
            local,
        }
    }

    fn count(&mut self, name: &str, now: f64, pid: u32) {
        let b = (now.floor() as i64).div_euclid(BUCKET_S);
        if let Some(n) = self.nodes.get_mut(name) {
            let slot = &mut n.buckets[b.rem_euclid(BUCKETS as i64) as usize];
            if slot.0 != b {
                *slot = (b, 0);
            }
            slot.1 += 1;
            n.total += 1;
            n.last_query = now;
            n.pid = pid;
        }
        let r = &mut self.rate[b.rem_euclid(6) as usize];
        if r.0 != b {
            *r = (b, 0);
        }
        r.1 += 1;
        if self.sampler.take(now) {
            self.pulses.push_back(Pulse {
                node: name.to_string(),
                born: now,
                pid,
            });
        }
    }

    /// Lowest TTL of the records that answer `name` (its own records and
    /// the CNAME chain from it).
    fn chain_ttl(s: &DnsSample, name: &str) -> Option<u32> {
        let mut cur = name.to_string();
        let mut ttl: Option<u32> = None;
        for _ in 0..8 {
            let mine: Vec<_> = s.answers.iter().filter(|a| a.name == cur).collect();
            if mine.is_empty() {
                break;
            }
            for a in &mine {
                ttl = Some(ttl.map_or(a.ttl, |t| t.min(a.ttl)));
            }
            match mine
                .iter()
                .find(|a| a.rtype == 5)
                .and_then(|a| a.target.clone())
            {
                Some(t) => cur = t,
                None => break,
            }
        }
        ttl
    }

    fn answer(&mut self, name: &str, ttl: u32, now: f64, pid: u32) {
        if let Some(n) = self.nodes.get_mut(name) {
            let ttl = ttl as f64;
            n.leaf = Some(LeafState::Answered {
                ttl,
                expires: now + ttl,
            });
            n.flash = now;
            n.pid = pid;
        }
    }

    /// One DNS message of the panel.
    pub fn ingest(&mut self, s: &DnsSample, pid: u32, now: f64) {
        let local = s.l7 != l7::DNS;
        if !local {
            self.last_plain = Some(self.last_plain.map_or(now, |t| t.max(now)));
        }
        if !s.response {
            if s.qname.is_empty() || !self.grow(&s.qname, now, local) {
                return;
            }
            let leaf = path(&s.qname).pop().unwrap_or_default();
            if let Some(n) = self.nodes.get_mut(&leaf) {
                let keep = matches!(
                    n.leaf,
                    Some(LeafState::Answered { .. } | LeafState::Pending)
                );
                if !keep {
                    n.leaf = Some(LeafState::Pending);
                }
            }
            self.count(&leaf, now, pid);
            return;
        }
        // A response: its question (if any), then what it says.
        if !s.qname.is_empty() {
            if !self.grow(&s.qname, now, local) {
                return;
            }
            let leaf = path(&s.qname).pop().unwrap_or_default();
            let waited = self
                .nodes
                .get(&leaf)
                .is_some_and(|n| n.leaf == Some(LeafState::Pending));
            if !waited {
                // The question was not seen (capture started later, other
                // path): the response repeats it.
                self.count(&leaf, now, pid);
            }
            let state = if s.nxdomain() {
                Some(LeafState::NxDomain)
            } else if s.rcode != 0 {
                Some(LeafState::Error)
            } else if s.empty() {
                Some(LeafState::Empty)
            } else {
                None
            };
            match state {
                Some(st) => {
                    if let Some(n) = self.nodes.get_mut(&leaf) {
                        // An empty answer for another record type does not
                        // undo a valid answer for the name.
                        let answered = matches!(n.leaf, Some(LeafState::Answered { .. }));
                        if !(st == LeafState::Empty && answered) {
                            n.leaf = Some(st);
                        }
                        n.flash = now;
                        n.pid = pid;
                    }
                }
                None => {
                    let ttl = Self::chain_ttl(s, &s.qname).unwrap_or(0);
                    self.answer(&leaf, ttl, now, pid);
                }
            }
            // CNAME chain: each target grows where it belongs, grafted on.
            let mut cur = s.qname.clone();
            for _ in 0..8 {
                let Some(t) = s
                    .answers
                    .iter()
                    .find(|a| a.name == cur && a.rtype == 5)
                    .and_then(|a| a.target.clone())
                else {
                    break;
                };
                if !self.grow(&t, now, local) {
                    break;
                }
                let from = path(&cur).pop().unwrap_or_default();
                let to = path(&t).pop().unwrap_or_default();
                if let Some(n) = self.nodes.get_mut(&from) {
                    n.graft = Some(to.clone());
                }
                let ttl = Self::chain_ttl(s, &t).unwrap_or(0);
                self.answer(&to, ttl, now, pid);
                cur = t;
            }
            self.service_answers(s, &s.qname, now, pid, local);
            return;
        }
        // mDNS announcement / answer without a question: only names that
        // were asked for (and their service instances) change.
        let asked: Vec<String> = s
            .answers
            .iter()
            .map(|a| a.name.clone())
            .filter(|n| {
                let leaf = path(n).pop().unwrap_or_default();
                self.nodes.get(&leaf).is_some_and(|x| x.leaf.is_some())
            })
            .collect();
        for name in asked {
            let leaf = path(&name).pop().unwrap_or_default();
            let ttl = Self::chain_ttl(s, &name).unwrap_or(0);
            self.answer(&leaf, ttl, now, pid);
            self.service_answers(s, &name, now, pid, local);
        }
    }

    /// PTR answers that name instances below the asked name (service
    /// browsing: `_ipp._tcp.local` → `printer._ipp._tcp.local`).
    fn service_answers(&mut self, s: &DnsSample, asked: &str, now: f64, pid: u32, local: bool) {
        let suffix = format!(".{asked}");
        for a in &s.answers {
            if a.name != asked || a.rtype != 12 {
                continue;
            }
            let Some(t) = &a.target else { continue };
            if !t.ends_with(&suffix) || !self.grow(t, now, local) {
                continue;
            }
            let leaf = path(t).pop().unwrap_or_default();
            self.answer(&leaf, a.ttl, now, pid);
        }
    }

    /// Advance to `now` (panel simulation time).
    pub fn tick(&mut self, now: f64) {
        let dt = (now - self.last_tick).max(0.0);
        self.frame_dt = dt as f32;
        self.last_tick = now;
        self.now = now;
        self.sampler.idle(now);
        let k = ease(dt);
        let b = (now.floor() as i64).div_euclid(BUCKET_S);
        // Leaf states follow the clock: pending → unanswered, expired →
        // falling, fallen → gone.
        for n in self.nodes.values_mut() {
            n.own = n
                .buckets
                .iter()
                .filter(|(s, _)| *s > b - BUCKETS as i64 && *s <= b)
                .map(|(_, c)| *c as f32)
                .sum();
            n.leaf = match n.leaf {
                Some(LeafState::Pending) if now - n.last_query > PENDING_S => {
                    Some(LeafState::Unanswered)
                }
                Some(LeafState::Answered { expires, .. }) if now >= expires => {
                    Some(LeafState::Falling {
                        since: expires,
                        from: LeafKind::Answered,
                    })
                }
                Some(
                    LeafState::NxDomain
                    | LeafState::Empty
                    | LeafState::Error
                    | LeafState::Unanswered,
                ) if now - n.last_query > NEG_HOLD_S => Some(LeafState::Falling {
                    since: n.last_query + NEG_HOLD_S,
                    from: LeafKind::Negative,
                }),
                Some(LeafState::Falling { since, .. }) if now - since > FALL_S => None,
                other => other,
            };
        }
        // Bare branches without leaves go with their last leaf.
        loop {
            let gone: Vec<String> = self
                .nodes
                .iter()
                .filter(|(k, n)| !k.is_empty() && n.leaf.is_none() && n.children == 0)
                .map(|(k, _)| k.clone())
                .collect();
            if gone.is_empty() {
                break;
            }
            for k in gone {
                if let Some(n) = self.nodes.remove(&k)
                    && let Some(p) = self.nodes.get_mut(&n.parent)
                {
                    p.children = p.children.saturating_sub(1);
                }
            }
        }
        if self.nodes.len() == 1 {
            self.nodes.clear();
        }
        // Branch questions: deepest level first, each adds to its parent.
        for n in self.nodes.values_mut() {
            n.sub = n.own;
        }
        for d in (1..=MAX_DEPTH).rev() {
            let adds: Vec<(String, f32)> = self
                .nodes
                .values()
                .filter(|n| n.depth == d)
                .map(|n| (n.parent.clone(), n.sub))
                .collect();
            for (p, v) in adds {
                if let Some(pn) = self.nodes.get_mut(&p) {
                    pn.sub += v;
                }
            }
        }
        for n in self.nodes.values_mut() {
            approach(&mut n.thick, thickness(n.sub), k, 1e-5);
            approach(&mut n.size, leaf_size(n.own), k, 1e-5);
        }
        while self
            .pulses
            .front()
            .is_some_and(|p| now - p.born > PULSE_S as f64)
        {
            self.pulses.pop_front();
        }
        let leaves = self.nodes.values().filter(|n| n.leaf.is_some()).count();
        self.leaf_n = leaves.div_ceil(LEAVES_MAX).max(1);
    }

    /// Leaves drawn (every N-th in name order above the budget).
    fn drawn_leaves(&self) -> impl Iterator<Item = (&String, &Node)> {
        let n = self.leaf_n;
        self.nodes
            .iter()
            .filter(|(_, x)| x.leaf.is_some())
            .enumerate()
            .filter(move |(i, _)| i % n == 0)
            .map(|(_, kv)| kv)
    }

    /// Where a node's leaf is now (a falling leaf drops).
    fn leaf_pos(&self, n: &Node) -> Vec3 {
        match n.leaf {
            Some(LeafState::Falling { since, .. }) => {
                let f = ((self.now - since) / FALL_S).clamp(0.0, 1.0) as f32;
                n.pos - Vec3::new(0.0, 0.9 * f * f, 0.0)
            }
            _ => n.pos,
        }
    }

    /// Colour, style, radius and brightness of a leaf.
    fn leaf_look(&self, n: &Node) -> Option<([f32; 3], Style, f32, f32)> {
        let flash = ((self.now - n.flash) / FLASH_S).clamp(0.0, 1.0) as f32;
        let boost = 1.0 + 1.6 * (1.0 - flash);
        let size = n.size;
        Some(match n.leaf? {
            LeafState::Pending => (BUD, Style::Dot, size * 0.55, 1.4),
            LeafState::Unanswered => (GREY, Style::Dot, size * 0.55, 0.8),
            LeafState::Answered { ttl, expires } => {
                let left = expires - self.now;
                let win = (ttl * YELLOW_FRAC).min(YELLOW_MAX_S);
                let y = if win > 0.0 {
                    (1.0 - left / win).clamp(0.0, 1.0) as f32
                } else {
                    1.0
                };
                (lerp3(GREEN, YELLOW, y), Style::Sphere, size, 1.2 * boost)
            }
            LeafState::Empty => (PALE, Style::Ring, size * 1.1, 0.9 * boost),
            LeafState::NxDomain => (RED, Style::Ring, size * 1.1, 1.3 * boost),
            LeafState::Error => (ORANGE, Style::Ring, size * 1.1, 1.2 * boost),
            LeafState::Falling { since, from } => {
                let f = ((self.now - since) / FALL_S).clamp(0.0, 1.0) as f32;
                let c = match from {
                    LeafKind::Answered => lerp3(YELLOW, BROWN, f),
                    LeafKind::Negative => lerp3(GREY, BROWN, f),
                };
                (c, Style::Sphere, size * (1.0 - 0.4 * f), 1.1 * (1.0 - f))
            }
        })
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

    fn build(&self, pr: &mut Prims) {
        let now = self.now;
        // The root: the resolver.
        let root_q = self.nodes.get("").map_or(0.0, |n| n.sub);
        pr.disc(
            Vec3::ZERO,
            0.05 + 0.012 * (1.0 + root_q).log2().min(8.0),
            ROOT,
            1.4,
            0,
            Style::Sphere,
        );
        // Branches.
        for (name, n) in &self.nodes {
            if name.is_empty() {
                continue;
            }
            let Some(p) = self.nodes.get(&n.parent) else {
                continue;
            };
            let grow = ((now - n.born) / GROW_S).clamp(0.0, 1.0) as f32;
            let (a, c) = (p.pos, n.pos);
            let segs = 10;
            let activity = (n.sub / 8.0).min(1.0);
            let wood = if self.tunnel(name).is_some() {
                TUNNEL
            } else {
                lerp3(WOOD, [0.9, 0.72, 0.45], activity)
            };
            let mut prev = a;
            for i in 1..=segs {
                let t = grow * i as f32 / segs as f32;
                let q = branch_at(a, c, t);
                pr.line(prev, q, wood, 0.45 + 0.5 * activity, n.pid);
                prev = q;
            }
            // Thick branches: a tube of overlapping discs.
            if n.thick > 0.005 {
                let len = a.distance(c) * grow;
                let k = ((len / (n.thick * 1.6)).ceil() as usize).clamp(3, 18);
                for i in 0..=k {
                    let t = grow * i as f32 / k as f32;
                    pr.disc(
                        branch_at(a, c, t),
                        n.thick,
                        wood,
                        0.55 + 0.35 * activity,
                        n.pid,
                        Style::Sphere,
                    );
                }
            }
        }
        // Grafts: dashed arcs from an alias to its target.
        for n in self.nodes.values() {
            let Some(t) = n.graft.as_ref().and_then(|g| self.nodes.get(g)) else {
                continue;
            };
            if n.leaf.is_none() || t.leaf.is_none() {
                continue;
            }
            let (a, b) = (self.leaf_pos(n), self.leaf_pos(t));
            let mid = (a + b) * 0.5 + Vec3::new(0.0, 0.35 + a.distance(b) * 0.15, 0.0);
            let segs = 16;
            for i in 0..segs {
                if i % 2 == 1 {
                    continue;
                }
                let at = |t: f32| {
                    let u = 1.0 - t;
                    a * (u * u) + mid * (2.0 * u * t) + b * (t * t)
                };
                let (t0, t1) = (i as f32 / segs as f32, (i + 1) as f32 / segs as f32);
                pr.line(at(t0), at(t1), GRAFT, 0.9, n.pid);
            }
        }
        // Leaves.
        for (name, n) in self.drawn_leaves() {
            let Some((mut rgb, style, r, i)) = self.leaf_look(n) else {
                continue;
            };
            if self.tunnel(name).is_some() {
                rgb = TUNNEL;
            }
            pr.disc(self.leaf_pos(n), r, rgb, i, n.pid, style);
        }
        // Pulses from the root up the branch to the asked name; drawn as a
        // streak from the last frame's position (continuous with trails).
        for p in &self.pulses {
            let Some(n) = self.nodes.get(&p.node) else {
                continue;
            };
            let chain = self.chain(&p.node);
            let t = ((now - p.born) as f32 / PULSE_S).clamp(0.0, 1.0);
            let t0 = (t - self.frame_dt / PULSE_S)
                .max(0.0)
                .min(t - 0.04)
                .max(0.0);
            let a = self.along(&chain, t0);
            let b = self.along(&chain, t);
            let fade = 1.0 - t * 0.4;
            pr.line2(a, 0.2 * fade, b, 1.6 * fade, PULSE, p.pid);
            pr.disc(b, 0.012, PULSE, 2.2 * fade, p.pid, Style::Dot);
            let _ = n;
        }
    }

    /// Positions from the root to `name`.
    fn chain(&self, name: &str) -> Vec<Vec3> {
        let mut v = Vec::new();
        let mut cur = name.to_string();
        let mut guard = 0;
        while let Some(n) = self.nodes.get(&cur) {
            v.push(n.pos);
            if cur.is_empty() || guard > MAX_DEPTH + 1 {
                break;
            }
            cur = n.parent.clone();
            guard += 1;
        }
        if v.last() != Some(&Vec3::ZERO) {
            v.push(Vec3::ZERO);
        }
        v.reverse();
        v
    }

    /// Point at `t` of a pulse along the branches of `chain`.
    fn along(&self, chain: &[Vec3], t: f32) -> Vec3 {
        let segs = chain.len().saturating_sub(1).max(1);
        let x = t * segs as f32;
        let i = (x.floor() as usize).min(segs - 1);
        let f = x - i as f32;
        let a = chain.get(i).copied().unwrap_or(Vec3::ZERO);
        let b = chain.get(i + 1).copied().unwrap_or(a);
        branch_at(a, b, f)
    }

    /// Number of name labels for a panel `h` px tall.
    pub fn label_count(h: f32) -> usize {
        ((h / LABEL_PX).round() as usize).clamp(LABELS_MIN, LABELS_MAX)
    }

    /// Text of a node's label through the privacy level: TLDs with
    /// children as they are, reverse lookups as the address, other names
    /// as DNS names (promo fakes them, stealth shows none).
    fn label_text(&self, name: &str, n: &Node, ui: &Ui) -> Option<String> {
        if ui.privacy.hides() {
            return None;
        }
        if n.depth == 1 && n.children > 0 {
            // A top-level suffix names nobody – except an internal one-word
            // domain, which promo fakes like a host name.
            return Some(
                if ui.privacy != crate::ui::Privacy::Promo || generic_tld(name) {
                    format!(".{name}")
                } else {
                    format!(".{}", ui.plain_host(name))
                },
            );
        }
        if let Some(ip) = reverse_ip(name) {
            return Some(ui.render(&mk::ip(&ip.to_string())));
        }
        if name == "in-addr.arpa" || name == "ip6.arpa" {
            return Some(name.to_string());
        }
        let shown = ui.render(&mk::name(name));
        Some(labels::short_name(&shown))
    }

    /// Labels: the resolver, then the TLDs, then the busiest names
    /// (questions in the window) with selected, new and negative ones
    /// first. Greedy placement as in every scene.
    pub fn labels(&self, out: &mut TextBatch, cx: &LabelCtx<'_>) {
        let ui = cx.ui;
        let fs = cx.font_size();
        let mut placer = cx.placer();
        let now = self.now;
        let caption = self.caption(ui);
        let mut root_lines: Vec<(String, [f32; 4])> =
            vec![(ui.t("yg-root"), [1.0, 0.9, 0.7, 0.92])];
        root_lines.extend(caption.into_iter().map(|t| (t, [0.62, 0.82, 0.72, 0.9])));
        if let Some((px, py)) = cx.project(Vec3::ZERO) {
            let lines: Vec<labelstyle::Line<'_>> =
                root_lines.iter().map(|(t, c)| (t.as_str(), *c)).collect();
            let (bw, bh) = labelstyle::measure(&lines, fs);
            if let Some((x, y)) = placer.place(
                [(px - bw * 0.5, py + 8.0), (px + 8.0, py - bh * 0.5)],
                bw,
                bh,
            ) {
                labelstyle::draw(out, cx.atlas, x, y, &lines, fs);
            }
        }
        let sel = cx.selected;
        let visible: Vec<(&String, &Node)> = self
            .nodes
            .iter()
            .filter(|(k, n)| !k.is_empty() && (n.leaf.is_some() || n.children > 0))
            .filter(|(_, n)| !matches!(n.leaf, Some(LeafState::Falling { .. })))
            .collect();
        let selected = |n: &Node| sel != 0 && n.pid == sel;
        let negative = |n: &Node| matches!(n.leaf, Some(LeafState::NxDomain | LeafState::Error));
        let new = |n: &Node| now - n.born < NEW_S;
        let tunnel_domain = |k: &str| self.tunnel(k).is_some_and(|t| t.domain == k);
        let mut extra: Vec<(&String, &Node)> = visible
            .iter()
            .copied()
            .filter(|(k, n)| {
                // Of a tunnel's names only the domain is labelled: the rest
                // is encoded data.
                if tunnel_domain(k) {
                    return true;
                }
                selected(n)
                    || (n.leaf.is_some() && (negative(n) || new(n)) && self.tunnel(k).is_none())
            })
            .collect();
        extra.sort_by(|a, b| {
            (selected(b.1), tunnel_domain(b.0), negative(b.1))
                .cmp(&(selected(a.1), tunnel_domain(a.0), negative(a.1)))
                .then(b.1.born.total_cmp(&a.1.born))
                .then(a.0.cmp(b.0))
        });
        extra.truncate(LABELS_EXTRA);
        let tlds: Vec<(&String, &Node)> = visible
            .iter()
            .copied()
            .filter(|(_, n)| n.depth == 1)
            .filter(|kv| !extra.iter().any(|e| e.0 == kv.0))
            .collect();
        let mut top: Vec<(&String, &Node)> = visible
            .iter()
            .copied()
            .filter(|(k, n)| n.depth >= 2 && n.sub > 0.0 && self.tunnel(k).is_none())
            .filter(|kv| !extra.iter().any(|e| e.0 == kv.0))
            .collect();
        top.sort_by(|a, b| b.1.sub.total_cmp(&a.1.sub).then(a.0.cmp(b.0)));
        top.truncate(Self::label_count(cx.h));
        let items: Vec<(&String, &Node, f32, f32, f32)> = extra
            .into_iter()
            .chain(tlds)
            .chain(top)
            .filter_map(|(k, n)| {
                let p = self.leaf_pos(n);
                let (px, py) = cx.project(p)?;
                let r = cx
                    .project(p + Vec3::new(0.0, n.size, 0.0))
                    .map(|(_, y)| (py - y).abs())
                    .unwrap_or(3.0)
                    .max(3.0);
                Some((k, n, px, py, r))
            })
            .collect();
        for &(_, _, px, py, r) in &items {
            placer.reserve([px - r, py - r, 2.0 * r, 2.0 * r]);
        }
        let name_c = [0.93, 1.0, 0.95, 0.96];
        let tld_c = [0.95, 0.85, 0.62, 0.95];
        let red = [1.0, 0.55, 0.5, 0.98];
        let gold = [1.0, 0.88, 0.5, 0.98];
        let info_c = [0.62, 0.82, 0.72, 0.9];
        for (k, n, px, py, r) in items {
            let Some(text) = self.label_text(k, n, ui) else {
                continue;
            };
            let tunnel = self.tunnel(k).filter(|t| &t.domain == k);
            let head = if selected(n) {
                gold
            } else if negative(n) || tunnel.is_some() {
                red
            } else if n.depth == 1 {
                tld_c
            } else {
                name_c
            };
            let mut lines: Vec<(String, [f32; 4])> = vec![(text, head)];
            let state = match n.leaf {
                Some(LeafState::NxDomain) => Some(ui.t("yg-nx")),
                Some(LeafState::Empty) => Some(ui.t("yg-empty")),
                Some(LeafState::Error) => Some(ui.t("yg-error")),
                Some(LeafState::Unanswered) => Some(ui.t("yg-unanswered")),
                Some(LeafState::Answered { expires, .. }) if n.depth >= 2 => Some(ui.ta(
                    "yg-ttl",
                    &[("s", ((expires - now).max(0.0).ceil() as u32).into())],
                )),
                _ => None,
            };
            if let Some(s) = state {
                lines.push((s, info_c));
            }
            if let Some(t) = tunnel {
                lines.push((ui.t("yg-tunnel"), red));
                let client = ui.render(&t.client_text);
                lines.push((
                    ui.ta("yg-tunnel-client", &[("client", client.as_str().into())]),
                    red,
                ));
            }
            let ls: Vec<labelstyle::Line<'_>> =
                lines.iter().map(|(t, c)| (t.as_str(), *c)).collect();
            let (bw, bh) = labelstyle::measure(&ls, fs);
            let Some((x, y, far)) = placer.around(px, py, bw, bh, r + 4.0) else {
                continue;
            };
            if far {
                labelstyle::leader(out, px, py, [x, y, bw, bh]);
            }
            labelstyle::draw(out, cx.atlas, x, y, &ls, fs);
        }
    }

    /// The caption under the root while no plain DNS arrives (rc9).
    pub fn caption(&self, ui: &Ui) -> Vec<String> {
        if !self.quiet() {
            return Vec::new();
        }
        let mut v = vec![
            ui.ta("yg-no-plain", &[("s", (QUIET_S as u32).into())]),
            ui.t("yg-encrypted-note"),
        ];
        if self.encrypted > 0 {
            v.push(ui.ta("yg-encrypted", &[("n", self.encrypted.into())]));
        }
        v
    }

    /// HUD line.
    pub fn status(&self, ui: &Ui) -> String {
        let names = self.nodes.values().filter(|n| n.leaf.is_some()).count();
        let nx = self
            .nodes
            .values()
            .filter(|n| matches!(n.leaf, Some(LeafState::NxDomain)))
            .count();
        let b = (self.now.floor() as i64).div_euclid(BUCKET_S);
        let per_min: u32 = self
            .rate
            .iter()
            .filter(|(s, _)| *s > b - 6 && *s <= b)
            .map(|(_, c)| *c)
            .sum();
        ui.ta(
            "yg-status",
            &[
                ("names", (names as u32).into()),
                ("rate", per_min.into()),
                ("nx", (nx as u32).into()),
                ("n", self.sampler.n().into()),
                ("ln", (self.leaf_n as u32).into()),
            ],
        )
    }

    pub fn sampling(&self) -> u32 {
        self.sampler.n()
    }

    /// (name, state) of every leaf (tests).
    pub fn leaves(&self) -> Vec<(String, LeafState)> {
        self.nodes
            .iter()
            .filter_map(|(k, n)| n.leaf.map(|l| (k.clone(), l)))
            .collect()
    }

    /// Names in the tree, branches included (tests).
    pub fn names(&self) -> Vec<String> {
        self.nodes
            .keys()
            .filter(|k| !k.is_empty())
            .cloned()
            .collect()
    }

    /// Graft (alias → target) pairs (tests).
    pub fn grafts(&self) -> Vec<(String, String)> {
        self.nodes
            .iter()
            .filter_map(|(k, n)| n.graft.clone().map(|g| (k.clone(), g)))
            .collect()
    }

    /// Questions in the window for a branch (tests).
    pub fn branch_questions(&self, name: &str) -> f32 {
        self.nodes.get(name).map_or(0.0, |n| n.sub)
    }

    /// Whether the scene came to rest: no pulse, no flash, no growth, no
    /// falling leaf (tests).
    pub fn at_rest(&self) -> bool {
        self.pulses.is_empty()
            && self.nodes.values().all(|n| {
                self.now - n.flash > FLASH_S
                    && self.now - n.born > GROW_S
                    && !matches!(n.leaf, Some(LeafState::Falling { .. }))
            })
    }

    /// Local (mDNS / LLMNR) names in the tree (tests).
    pub fn local_names(&self) -> usize {
        self.nodes.values().filter(|n| n.local).count()
    }

    /// Where the leaf of a flow's name hangs now, for the kiosk director
    /// camera (the tree has names, not hosts); None when the name has no
    /// leaf drawn.
    pub fn locate(&self, s: &crate::kiosk_cam::Subject) -> Option<Vec3> {
        // The client of a tunnel: where its domain grows.
        if let crate::kiosk_cam::Subject::Host { ip: Some(ip), .. } = s {
            return self
                .tunnels
                .iter()
                .rev()
                .filter(|t| self.now - t.seen < TUNNEL_HOLD_S && t.client == Some(*ip))
                .find_map(|t| self.nodes.get(&t.domain))
                .map(|n| n.pos);
        }
        let crate::kiosk_cam::Subject::Flow {
            name: Some(name), ..
        } = s
        else {
            return None;
        };
        let name = path(name).pop()?;
        self.drawn_leaves()
            .find(|(k, _)| **k == name)
            .map(|(_, n)| self.leaf_pos(n))
            .filter(|p| p.is_finite())
    }

    /// Hash of a node (tests: layout is a function of the name).
    pub fn position(&self, name: &str) -> Option<Vec3> {
        self.nodes.get(name).map(|n| {
            let _ = n.hash;
            n.pos
        })
    }
}

/// Top-level suffixes that identify nobody: country codes and the short
/// generic ones, the special-use and the usual home-network suffixes.
pub fn generic_tld(t: &str) -> bool {
    t.len() <= 3
        || matches!(
            t,
            "example"
                | "test"
                | "invalid"
                | "localhost"
                | "local"
                | "home"
                | "arpa"
                | "internal"
                | "localdomain"
                | "corp"
                | "intranet"
                | "private"
                | "info"
                | "mobi"
                | "name"
                | "online"
                | "site"
                | "shop"
                | "cloud"
                | "tech"
                | "store"
                | "app"
                | "dev"
        )
}

/// The address of a reverse lookup name (`4.3.2.1.in-addr.arpa`).
pub fn reverse_ip(name: &str) -> Option<std::net::IpAddr> {
    if let Some(h) = name.strip_suffix(".in-addr.arpa") {
        let o: Vec<u8> = h.split('.').rev().filter_map(|x| x.parse().ok()).collect();
        if o.len() == 4 {
            return Some(std::net::Ipv4Addr::new(o[0], o[1], o[2], o[3]).into());
        }
    }
    if let Some(h) = name.strip_suffix(".ip6.arpa") {
        let nib: Vec<u8> = h
            .split('.')
            .rev()
            .filter_map(|x| u8::from_str_radix(x, 16).ok())
            .collect();
        if nib.len() == 32 {
            let mut a = [0u8; 16];
            for (i, b) in a.iter_mut().enumerate() {
                *b = nib[2 * i] << 4 | nib[2 * i + 1];
            }
            return Some(std::net::Ipv6Addr::from(a).into());
        }
    }
    None
}

impl Draw3d for Yggdrasil {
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

pub fn yggdrasil_hint() -> CameraHint {
    CameraHint {
        yaw: 0.35,
        pitch: 0.22,
        dist: 7.4,
        target: Vec3::new(0.0, 1.55, 0.0),
    }
}

impl Scene for Yggdrasil {
    fn name_key(&self) -> &'static str {
        "scene-yggdrasil"
    }

    fn legend(&self) -> Vec<LegendItem> {
        yggdrasil_legend()
    }

    fn camera_hint(&self) -> Option<CameraHint> {
        Some(yggdrasil_hint())
    }
}

pub fn yggdrasil_legend() -> Vec<LegendItem> {
    let fx = |e: YggElem| Element::Effect(e as u8);
    let item = |id: &str, icon, covers: Vec<Element>| LegendItem {
        section: Section::Yggdrasil,
        title_key: format!("legend-yg-{id}-title"),
        body_key: format!("legend-yg-{id}-body"),
        icon,
        covers,
    };
    let mut v = vec![
        item(
            "root",
            Icon::Sphere(VisualClass::Plain, true),
            vec![fx(YggElem::Root)],
        ),
        item(
            "branch",
            Icon::Branch,
            vec![
                fx(YggElem::Branch),
                fx(YggElem::Thickness),
                fx(YggElem::Growth),
            ],
        ),
        item(
            "leaf",
            Icon::Leaf(LeafIcon::Answered),
            vec![fx(YggElem::Leaf), fx(YggElem::LeafSize), fx(YggElem::Flash)],
        ),
        item(
            "pending",
            Icon::Leaf(LeafIcon::Pending),
            vec![fx(YggElem::Pending), fx(YggElem::Unanswered)],
        ),
        item(
            "nx",
            Icon::Leaf(LeafIcon::NxDomain),
            vec![fx(YggElem::NxDomain)],
        ),
        item(
            "empty",
            Icon::Leaf(LeafIcon::Empty),
            vec![fx(YggElem::Empty), fx(YggElem::Error)],
        ),
        item(
            "ttl",
            Icon::Leaf(LeafIcon::Yellow),
            vec![fx(YggElem::Yellowing), fx(YggElem::Falling)],
        ),
        item("graft", Icon::Graft, vec![fx(YggElem::Graft)]),
        item(
            "pulse",
            Icon::Comet(VisualClass::Plain),
            vec![fx(YggElem::Pulse)],
        ),
        item(
            "tunnel",
            Icon::Sphere(VisualClass::Anomaly, false),
            vec![fx(YggElem::Tunnel)],
        ),
        item("labels", Icon::Labels, vec![fx(YggElem::Labels)]),
        item("sampling", Icon::Badge("1:N"), vec![fx(YggElem::Sampling)]),
    ];
    v.extend(hud_items());
    v.extend(panel_items());
    v
}

#[cfg(test)]
mod tests {
    use super::*;
    use bitfrost_core::DnsAnswer;

    fn q(name: &str) -> DnsSample {
        DnsSample {
            l7: l7::DNS,
            qname: name.into(),
            qtype: 1,
            ..Default::default()
        }
    }

    fn a(name: &str, ttl: u32) -> DnsSample {
        DnsSample {
            l7: l7::DNS,
            response: true,
            qname: name.into(),
            qtype: 1,
            an_count: 1,
            answers: vec![DnsAnswer {
                name: name.into(),
                rtype: 1,
                ttl,
                target: None,
                addr: Some(std::net::Ipv4Addr::new(198, 51, 100, 7).into()),
            }],
            ..Default::default()
        }
    }

    #[test]
    fn paths_follow_the_hierarchy() {
        assert_eq!(
            path("api.github.com"),
            vec!["com", "github.com", "api.github.com"]
        );
        assert_eq!(path("wpad"), vec!["wpad"]);
        assert_eq!(
            path("5.1.168.192.in-addr.arpa"),
            vec!["arpa", "in-addr.arpa", "5.1.168.192.in-addr.arpa"]
        );
        let deep = path("a.b.c.d.e.f.g.h.i.example.com");
        assert_eq!(deep.len(), MAX_DEPTH);
        assert_eq!(deep.last().unwrap(), "a.b.c.d.e.f.g.h.i.example.com");
        assert!(path("").is_empty());
        assert_eq!(
            reverse_ip("5.1.168.192.in-addr.arpa"),
            Some(std::net::Ipv4Addr::new(192, 168, 1, 5).into())
        );
    }

    /// A tunnel note marks its domain and everything under it, not the
    /// parent or a neighbour, names the client and ends after its hold.
    #[test]
    fn a_dns_tunnel_marks_its_branch_and_client() {
        use bitfrost_core::markup::{domain, ip, meta};
        let note = format!(
            "x{}{}{}{}{}",
            meta("v1|w|n|1|1|1|0|0|dns-tunnel|dns-tunnel"),
            meta("f|client"),
            ip("192.168.1.77"),
            meta("f|domain"),
            domain("example.net"),
        );
        let mut y = Yggdrasil::model();
        for n in ["a1.example.net", "b2.example.net", "www.example.com"] {
            y.ingest(&q(n), 7, 1.0);
        }
        y.tick(1.0);
        assert!(y.tunnel_names().is_empty());
        y.on_note("not a note", 2.0);
        y.on_note(&note, 2.0);
        y.tick(2.0);
        assert_eq!(
            y.tunnel_names(),
            ["a1.example.net", "b2.example.net", "example.net"]
        );
        // The director camera finds the client where its domain grows.
        let host = |last: u8| {
            let mut a = [0u8; 16];
            a[..4].copy_from_slice(&[192, 168, 1, last]);
            crate::kiosk_cam::Subject::Host {
                ip: Some((a, false)),
                mac: None,
            }
        };
        assert_eq!(y.locate(&host(77)), Some(y.nodes["example.net"].pos));
        assert_eq!(y.locate(&host(78)), None);
        // A second note keeps it red; it ends TUNNEL_HOLD_S later.
        y.on_note(&note, 30.0);
        assert_eq!(y.tunnels.len(), 1);
        y.tick(30.0 + TUNNEL_HOLD_S - 1.0);
        assert!(!y.tunnel_names().is_empty());
        y.tick(30.0 + TUNNEL_HOLD_S);
        assert!(y.tunnel_names().is_empty());
        assert_eq!(y.locate(&host(77)), None);
    }

    #[test]
    fn question_grows_branch_answer_lights_leaf_ttl_drops_it() {
        let mut y = Yggdrasil::model();
        y.ingest(&q("api.github.com"), 7, 1.0);
        y.tick(1.0);
        assert_eq!(y.names(), vec!["api.github.com", "com", "github.com"]);
        assert_eq!(
            y.leaves(),
            vec![("api.github.com".into(), LeafState::Pending)]
        );
        y.ingest(&a("api.github.com", 20), 7, 1.1);
        y.tick(1.1);
        assert!(matches!(
            y.leaves()[0].1,
            LeafState::Answered { ttl, .. } if ttl == 20.0
        ));
        // Branch questions add up the tree.
        y.ingest(&q("github.com"), 8, 2.0);
        y.tick(2.0);
        assert_eq!(y.branch_questions("com"), 2.0);
        assert_eq!(y.branch_questions("api.github.com"), 1.0);
        // TTL over: the leaf falls, then the bare branch goes with it.
        y.tick(21.2);
        assert!(matches!(
            y.leaves()
                .iter()
                .find(|l| l.0 == "api.github.com")
                .unwrap()
                .1,
            LeafState::Falling { .. }
        ));
        y.tick(21.2 + FALL_S + 0.1);
        assert!(!y.names().contains(&"api.github.com".to_string()));
        // github.com was asked without an answer: unanswered, then falls a
        // minute after its question.
        assert!(
            y.leaves()
                .contains(&("github.com".into(), LeafState::Unanswered))
        );
        y.tick(2.0 + NEG_HOLD_S + FALL_S + 0.5);
        y.tick(2.0 + NEG_HOLD_S + FALL_S + 1.0);
        assert!(y.names().is_empty(), "{:?}", y.names());
        assert!(y.at_rest());
    }

    #[test]
    fn negative_answers_look_different_and_cnames_graft() {
        let mut y = Yggdrasil::model();
        let mut nx = q("githbu.com");
        nx.response = true;
        nx.rcode = 3;
        y.ingest(&nx, 1, 1.0);
        let mut empty = q("nas.corp.local");
        empty.response = true;
        empty.qtype = 28;
        y.ingest(&empty, 2, 1.0);
        let mut c = q("cdn.jsdelivr.net");
        c.response = true;
        c.an_count = 2;
        c.answers = vec![
            DnsAnswer {
                name: "cdn.jsdelivr.net".into(),
                rtype: 5,
                ttl: 300,
                target: Some("cdn.jsdelivr.net.cdn.cloudflare.net".into()),
                addr: None,
            },
            DnsAnswer {
                name: "cdn.jsdelivr.net.cdn.cloudflare.net".into(),
                rtype: 1,
                ttl: 60,
                target: None,
                addr: Some(std::net::Ipv4Addr::new(198, 51, 100, 9).into()),
            },
        ];
        y.ingest(&c, 3, 1.0);
        y.tick(1.0);
        let leaves = y.leaves();
        let st = |n: &str| leaves.iter().find(|l| l.0 == n).map(|l| l.1);
        assert_eq!(st("githbu.com"), Some(LeafState::NxDomain));
        assert_eq!(st("nas.corp.local"), Some(LeafState::Empty));
        // The alias lives as long as the shortest record of its chain.
        assert!(
            matches!(st("cdn.jsdelivr.net"), Some(LeafState::Answered { ttl, .. }) if ttl == 60.0)
        );
        assert!(matches!(
            st("cdn.jsdelivr.net.cdn.cloudflare.net"),
            Some(LeafState::Answered { .. })
        ));
        assert_eq!(
            y.grafts(),
            vec![(
                "cdn.jsdelivr.net".into(),
                "cdn.jsdelivr.net.cdn.cloudflare.net".into()
            )]
        );
    }

    #[test]
    fn announcements_without_a_question_grow_nothing() {
        let mut y = Yggdrasil::model();
        let mut ann = a("printer._ipp._tcp.local", 120);
        ann.qname.clear();
        ann.l7 = l7::MDNS;
        y.ingest(&ann, 1, 1.0);
        y.tick(1.0);
        assert!(y.names().is_empty(), "no branch without a question");
        // Service browsing: the question, then the instances it names.
        let mut b = q("_ipp._tcp.local");
        b.l7 = l7::MDNS;
        b.qtype = 12;
        y.ingest(&b, 2, 2.0);
        let mut r = DnsSample {
            l7: l7::MDNS,
            response: true,
            an_count: 1,
            ..Default::default()
        };
        r.answers.push(DnsAnswer {
            name: "_ipp._tcp.local".into(),
            rtype: 12,
            ttl: 4500,
            target: Some("printer._ipp._tcp.local".into()),
            addr: None,
        });
        y.ingest(&r, 3, 2.1);
        y.tick(2.1);
        assert!(y.names().contains(&"printer._ipp._tcp.local".to_string()));
        assert!(y.local_names() > 0);
    }

    #[test]
    fn layout_is_a_function_of_the_name() {
        let mut a1 = Yggdrasil::model();
        a1.ingest(&q("www.example.com"), 1, 1.0);
        a1.ingest(&q("mail.example.org"), 2, 1.0);
        let mut b1 = Yggdrasil::model();
        b1.ingest(&q("mail.example.org"), 9, 5.0);
        b1.ingest(&q("www.example.com"), 9, 7.0);
        for n in ["com", "example.com", "www.example.com", "mail.example.org"] {
            assert_eq!(a1.position(n), b1.position(n), "{n}");
        }
    }

    /// The tree is never empty on screen (rc9): the root is framed, and a
    /// caption explains a quiet tree, with the encrypted DNS flows.
    #[test]
    fn a_quiet_tree_shows_the_root_and_says_why() {
        let ui = crate::ui::Ui::new(
            crate::i18n::Lang::En,
            crate::ui::Privacy::Lab,
            Default::default(),
        );
        let mut y = Yggdrasil::model();
        y.tick(1.0);
        let b = y.content_bounds().expect("the root is framed");
        assert!(b.0.is_finite() && b.1.is_finite());
        assert!(y.quiet());
        let c = y.caption(&ui);
        assert!(c[0].contains("no plain DNS seen in the last 60 s"), "{c:?}");
        assert!(c[1].contains("encrypted and cannot be shown"), "{c:?}");
        assert_eq!(c.len(), 2, "no count without encrypted flows");
        y.set_encrypted(3);
        assert!(y.caption(&ui)[2].contains("(DoH / DoT): 3"));
        // A plain question ends the caption; a minute of quiet brings it back.
        y.ingest(&q("www.example.org"), 1, 2.0);
        y.tick(2.0);
        assert!(!y.quiet() && y.caption(&ui).is_empty());
        y.tick(61.9);
        assert!(!y.quiet());
        y.tick(62.0);
        assert!(y.quiet());
        // mDNS is not plain DNS.
        let mut m = q("printer.local");
        m.l7 = l7::MDNS;
        y.ingest(&m, 1, 63.0);
        y.tick(63.0);
        assert!(y.quiet());
    }

    #[test]
    fn encrypted_dns_is_dot_or_a_known_doh_server() {
        let mut r = bitfrost_core::FlowRecord {
            l7: l7::DOT,
            ..Default::default()
        };
        assert!(encrypted_dns(&r));
        r.l7 = l7::TLS;
        assert!(!encrypted_dns(&r));
        for (name, doh) in [
            ("dns.google", true),
            ("mozilla.cloudflare-dns.com", true),
            ("chrome.cloudflare-dns.com.", true),
            ("DNS.Quad9.net", true),
            ("notdns.google", false),
            ("www.example.org", false),
        ] {
            r.set_name(bitfrost_core::NameKind::Sni, name);
            assert_eq!(encrypted_dns(&r), doh, "{name}");
        }
        r.set_name(bitfrost_core::NameKind::Dns, "dns.google");
        assert!(!encrypted_dns(&r), "a DNS name is a plain question");
    }

    #[test]
    fn legend_covers_every_object_and_effect() {
        let all: Vec<Element> = YggElem::ALL
            .iter()
            .map(|&e| Element::Effect(e as u8))
            .collect();
        crate::scene::assert_legend(&yggdrasil_legend(), &all);
    }
}
