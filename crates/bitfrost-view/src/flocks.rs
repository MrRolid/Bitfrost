//! Flocks (SCENES 3.6): every active flow is a bird, flows of the same
//! class form a flock around the class's nest.
//!
//! - A new flow takes off from its source side: a flow this side opened
//!   rises from the LAN in the middle, a flow the far side opened comes in
//!   from the rim (in the direction of its nest).
//! - Flight speed = the flow's packets per second over the last two
//!   seconds (log scale). A flow without packets in that time hovers in
//!   place; motion is never invented.
//! - The direction comes only from deterministic rules on the flock: circle
//!   the class nest (the sense of the circle and the radius from the flow
//!   hash), keep to the flock's centre and heading, keep a distance from
//!   the neighbours. No randomness, no wandering.
//! - Bird size = bytes of the flow (log scale), colour = its class.
//! - A flow that ends (FIN / RST, or 15 s without a packet) lands: its bird
//!   sinks to the ground and disappears.
//! - An anomaly (packets the detectors marked) is a red predator, one per
//!   culprit: the device the incident's evidence names (the scanner, the new
//!   device, the ARP poisoner by its MAC...), which is always the sender of
//!   the marked packets – not whoever opened their flow. It moves with its marked packets toward the nearest
//!   flock; birds near it scatter, as fast as the predator is active.
//! - Above the budget every N-th flow in key order is a bird (HUD "1:N").

use std::collections::{BTreeMap, HashMap, VecDeque};

use bitfrost_core::{Event, FlowRecord, NameKind, Palette, VisualClass, classify, flags, kind};
use glam::Vec3;

use crate::camera::OrbitCam;
use crate::gpu::GpuCtx;
use crate::hud::TextBatch;
use crate::labels;
use crate::labelstyle::{self, LabelCtx};
use crate::planetarium::mix;
use crate::prims::{PrimGpu, Prims, Style};
use crate::renderer::{Draw3d, GpuShared};
use crate::scene::{
    CameraHint, Element, Icon, LegendItem, Scene, Section, class_items, hud_items, panel_items,
};
use crate::ui::Ui;

/// A flow without packets for this long has ended (its bird lands).
/// Longest swept streak of a bird or predator (world units, one frame).
pub const STREAK_MAX: f32 = 0.6;
pub const IDLE_S: f64 = 15.0;
/// Packets per second are counted over this window.
pub const PPS_WINDOW_S: i64 = 2;
pub const LAND_S: f64 = 2.0;
/// A new flow's bird flies from its source side to its place at the nest
/// in this time (a reaction to the new flow, then pps alone moves it).
pub const TAKEOFF_S: f64 = 2.5;
/// Fixed simulation step (the flocking rules are integrated in steps of
/// this length, so the result does not depend on the frame rate pattern
/// beyond the frame times themselves).
pub const STEP_S: f64 = 1.0 / 30.0;
/// Birds simulated at most; beyond, every N-th flow in key order.
pub const BIRDS_MAX: usize = 2_000;
/// Nest ring radius and height.
pub const R_NEST: f32 = 1.65;
pub const NEST_Y: f32 = 0.9;
/// Where a flow opened by the far side enters.
pub const R_RIM: f32 = 3.0;
pub const LAN_R: f32 = 0.32;
/// Speed (units/s) for a flow's pps: `SPEED_K * log2(1 + pps)`.
pub const SPEED_K: f32 = 0.11;
pub const SPEED_MAX: f32 = 0.95;
/// Distance kept to neighbours of the same flock.
pub const SEPARATION: f32 = 0.11;
/// Birds within this distance of a predator scatter.
pub const FEAR_R: f32 = 0.85;
/// A predator stays this long after its last marked packet, then fades.
pub const PREDATOR_HOLD_S: f64 = 10.0;
pub const PREDATOR_FADE_S: f64 = 2.0;
pub const LABEL_PX: f32 = 90.0;
pub const LABELS_MIN: usize = 2;
pub const LABELS_MAX: usize = 10;
pub const PRIM_CAP: usize = 65_536;
const FOV_Y: f32 = 40.0;
/// Turning rate toward the desired velocity (1/s).
const TURN: f32 = 3.0;

/// Objects and effects (legend coverage).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FlockElem {
    Bird,
    Speed,
    Hover,
    Size,
    Flock,
    Nest,
    Lan,
    TakeOffLan,
    TakeOffRim,
    Landing,
    Rules,
    Predator,
    Scatter,
    Labels,
    Sampling,
}

impl FlockElem {
    pub const ALL: [FlockElem; 15] = [
        FlockElem::Bird,
        FlockElem::Speed,
        FlockElem::Hover,
        FlockElem::Size,
        FlockElem::Flock,
        FlockElem::Nest,
        FlockElem::Lan,
        FlockElem::TakeOffLan,
        FlockElem::TakeOffRim,
        FlockElem::Landing,
        FlockElem::Rules,
        FlockElem::Predator,
        FlockElem::Scatter,
        FlockElem::Labels,
        FlockElem::Sampling,
    ];
}

/// Classes that form flocks (disk events are no flows on the wire, the
/// anomaly is the predator).
pub const FLOCK_CLASSES: [VisualClass; 9] = [
    VisualClass::Plain,
    VisualClass::Tls,
    VisualClass::Quic,
    VisualClass::Vpn,
    VisualClass::Ssh,
    VisualClass::Compressed,
    VisualClass::UnknownHigh,
    VisualClass::Broadcast,
    VisualClass::Icmp,
];

/// The nest of a class: fixed places on a ring.
pub fn nest(vc: VisualClass) -> Vec3 {
    let i = FLOCK_CLASSES.iter().position(|&c| c == vc).unwrap_or(0);
    let a = i as f32 / FLOCK_CLASSES.len() as f32 * std::f32::consts::TAU + 0.35;
    Vec3::new(
        a.cos() * R_NEST,
        NEST_Y + if i % 2 == 0 { 0.0 } else { 0.28 },
        a.sin() * R_NEST,
    )
}

/// Flight speed for a flow's packets per second (0 = hover).
pub fn speed(pps: f32) -> f32 {
    if pps <= 0.0 {
        0.0
    } else {
        (SPEED_K * (1.0 + pps).log2()).min(SPEED_MAX)
    }
}

/// Bird length for the bytes of its flow.
pub fn bird_size(bytes: u64) -> f32 {
    (0.032 + 0.011 * (1.0 + bytes as f32 / 1e3).log10()).min(0.085)
}

/// A bird's own place at its nest (where its take-off ends).
fn perch(vc: VisualClass, hash: u32) -> Vec3 {
    let a = unit(mix(hash ^ 0x9e37)) * std::f32::consts::TAU;
    let ring = 0.22 + 0.4 * unit(hash);
    let lift = (unit(mix(hash ^ 0x7a11)) - 0.5) * 0.35;
    nest(vc) + Vec3::new(a.cos() * ring, lift, a.sin() * ring)
}

fn unit(h: u32) -> f32 {
    (h >> 8) as f32 / (1u32 << 24) as f32
}

fn ip_hash(ip: &[u8; 16]) -> u32 {
    ip.chunks(4).fold(0x811c_9dc5u32, |h, c| {
        mix(h ^ u32::from_be_bytes([c[0], c[1], c[2], c[3]]))
    })
}

type Key = (u8, u32);

struct Bird {
    pid: u32,
    hash: u32,
    born: f64,
    /// Where it took off.
    start: Vec3,
    last: f64,
    /// Landing since (flow ended).
    ended: Option<f64>,
    /// Packets per second bucket (second, packets).
    pkts: [(i64, u32); 4],
    bytes: u64,
    class_bytes: [u64; VisualClass::COUNT],
    vclass: VisualClass,
    pos: Vec3,
    prev: Vec3,
    vel: Vec3,
    heading: Vec3,
    /// Ground point and height where landing started.
    land_from: Vec3,
    rec: Option<FlowRecord>,
    pps: f32,
}

/// Who a predator is: an address, or a MAC when the culprit has no
/// address of its own (an ARP poisoner claims someone else's).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum PredKey {
    Ip([u8; 16], bool),
    Mac([u8; 6]),
}

/// Who a predator is shown as: (address, MAC).
pub type PredatorSource = (Option<([u8; 16], bool)>, Option<[u8; 6]>);

/// Culprits of the latest incidents (from their notes) kept for matching.
const CULPRITS: usize = 16;

struct Predator {
    pid: u32,
    ip: Option<([u8; 16], bool)>,
    mac: Option<[u8; 6]>,
    last: f64,
    marks: [(i64, u32); 4],
    rate: f32,
    pos: Vec3,
    prev: Vec3,
    heading: Vec3,
    rec: Option<FlowRecord>,
}

pub struct Flocks {
    pub cam: OrbitCam,
    birds: BTreeMap<Key, Bird>,
    predators: BTreeMap<PredKey, Predator>,
    culprits: VecDeque<bitfrost_core::watch::Culprit>,
    now: f64,
    sim: f64,
    palette: Palette,
    prims: Prims,
    gpu: Option<PrimGpu>,
    /// Flows that are birds 1:N.
    bird_n: usize,
}

impl Flocks {
    /// Content box for automatic framing: every bird and predator. None
    /// while the sky is empty.
    pub fn content_bounds(&self) -> Option<(Vec3, Vec3)> {
        crate::camera::bounds_of(
            self.birds
                .values()
                .map(|b| b.pos)
                .chain(self.predators.values().map(|p| p.pos)),
            0.15,
            1.0,
        )
    }

    pub fn new(ctx: &GpuCtx, shared: &GpuShared) -> Flocks {
        let mut f = Flocks::model(shared.palette.clone());
        f.gpu = Some(PrimGpu::new(ctx, shared, "flocks", PRIM_CAP));
        f
    }

    /// The simulation without a GPU (tests).
    pub fn model(palette: Palette) -> Flocks {
        Flocks {
            cam: flocks_hint().cam(),
            birds: BTreeMap::new(),
            predators: BTreeMap::new(),
            culprits: VecDeque::new(),
            now: 0.0,
            sim: 0.0,
            palette,
            prims: Prims::new(PRIM_CAP),
            gpu: None,
            bird_n: 1,
        }
    }

    fn rgb(&self, vc: VisualClass) -> [f32; 3] {
        self.palette.color(vc).linear()
    }

    /// An anomaly note: remember its culprit (from the evidence) so the
    /// marked packets that follow get the right predator.
    pub fn on_note(&mut self, text: &str) {
        let Some(c) = bitfrost_core::watch::decode(text).and_then(|v| v.culprit()) else {
            return;
        };
        self.culprits.retain(|o| *o != c);
        self.culprits.push_front(c);
        self.culprits.truncate(CULPRITS);
    }

    /// One event of the panel; `rec` is the probe's record of its flow.
    pub fn ingest(&mut self, e: &Event, pid: u32, rec: Option<&FlowRecord>, now: f64) {
        if e.is_disk()
            || matches!(
                e.kind,
                kind::WIFI_BEACON | kind::WIFI_DATA | kind::WIFI_MGMT | kind::DISK_FLUSH
            )
        {
            return;
        }
        let sec = now.floor() as i64;
        if e.has(flags::ANOMALY) {
            // The culprit sent the marked packet (not necessarily the side
            // that opened its flow); its incident names it.
            let Some(sender) = bitfrost_core::watch::sender(e, rec) else {
                return;
            };
            let c = self.culprits.iter().find(|c| c.sent(&sender)).copied();
            let (key, ip, mac) = match c {
                Some(c) => match (c.ip, c.mac) {
                    (Some(ip), mac) => (PredKey::Ip(ip.0, ip.1), Some(ip), mac),
                    (None, Some(m)) => (PredKey::Mac(m), None, Some(m)),
                    (None, None) => (PredKey::Ip(sender.0, sender.1), Some(sender), None),
                },
                None => (PredKey::Ip(sender.0, sender.1), Some(sender), None),
            };
            let p = self.predators.entry(key).or_insert_with(|| {
                let h = match key {
                    PredKey::Ip(a, _) => ip_hash(&a),
                    PredKey::Mac(m) => {
                        let mut a = [0u8; 16];
                        a[..6].copy_from_slice(&m);
                        ip_hash(&a)
                    }
                };
                let a = unit(h) * std::f32::consts::TAU;
                let start = Vec3::new(a.cos() * R_RIM, NEST_Y + 0.5, a.sin() * R_RIM);
                Predator {
                    pid,
                    last: now,
                    marks: [(i64::MIN, 0); 4],
                    rate: 0.0,
                    pos: start,
                    prev: start,
                    heading: -start.normalize_or_zero(),
                    rec: rec.copied(),
                    ip,
                    mac,
                }
            });
            if p.mac.is_none() {
                p.mac = mac;
            }
            p.last = now;
            p.pid = pid;
            if rec.is_some() {
                p.rec = rec.copied();
            }
            let slot = &mut p.marks[sec.rem_euclid(4) as usize];
            if slot.0 != sec {
                *slot = (sec, 0);
            }
            slot.1 += 1;
            return;
        }
        let key = (e.source_id, e.flow_id);
        let vc = classify(e);
        let b = self.birds.entry(key).or_insert_with(|| {
            let hash = mix(e.flow_id ^ (e.source_id as u32) << 24);
            // Source side: the LAN in the middle, or the rim when the far
            // side opened the flow.
            let remote_opened = rec.is_some_and(|r| !r.local_initiated);
            let a = unit(hash) * std::f32::consts::TAU;
            let start = if remote_opened {
                let n = nest(vc);
                let na = n.z.atan2(n.x) + (unit(mix(hash)) - 0.5) * 0.5;
                Vec3::new(na.cos() * R_RIM, NEST_Y * 0.7, na.sin() * R_RIM)
            } else {
                Vec3::new(a.cos() * LAN_R * 0.6, 0.02, a.sin() * LAN_R * 0.6)
            };
            Bird {
                pid,
                hash,
                born: now,
                start,
                last: now,
                ended: None,
                pkts: [(i64::MIN, 0); 4],
                bytes: 0,
                class_bytes: [0; VisualClass::COUNT],
                vclass: vc,
                pos: start,
                prev: start,
                vel: Vec3::ZERO,
                heading: (nest(vc) - start).normalize_or_zero(),
                land_from: start,
                rec: rec.copied(),
                pps: 0.0,
            }
        });
        if b.ended.is_some() {
            // A packet after the end (retransmitted FIN): stays landed.
            return;
        }
        b.last = now;
        b.pid = pid;
        b.bytes += e.bytes();
        b.class_bytes[vc.index()] += e.bytes().max(1);
        let slot = &mut b.pkts[sec.rem_euclid(4) as usize];
        if slot.0 != sec {
            *slot = (sec, 0);
        }
        slot.1 += 1;
        if let Some(r) = rec
            && (r.name_kind == NameKind::Sni || b.rec.is_none_or(|o| o.name_kind != NameKind::Sni))
        {
            b.rec = Some(*r);
        }
        if e.kind == kind::TCP && e.has(flags::FIN | flags::RST) {
            b.ended = Some(now);
            b.land_from = b.pos;
        }
    }

    /// Packets per second of the last full window.
    fn rate(buckets: &[(i64, u32); 4], now: f64) -> f32 {
        let sec = now.floor() as i64;
        let n: u32 = buckets
            .iter()
            .filter(|(s, _)| *s > sec - PPS_WINDOW_S - 1 && *s < sec)
            .map(|(_, c)| *c)
            .sum::<u32>()
            + buckets
                .iter()
                .filter(|(s, _)| *s == sec)
                .map(|(_, c)| *c)
                .sum::<u32>();
        n as f32 / (PPS_WINDOW_S as f32 + 1.0)
    }

    /// Advance to `now` (panel simulation time).
    pub fn tick(&mut self, now: f64) {
        self.now = now;
        for b in self.birds.values_mut() {
            b.prev = b.pos;
            if b.ended.is_none() && now - b.last > IDLE_S {
                b.ended = Some(b.last + IDLE_S);
                b.land_from = b.pos;
            }
            b.pps = if b.ended.is_some() {
                0.0
            } else {
                Self::rate(&b.pkts, now)
            };
            let mut best = 0;
            for i in 1..VisualClass::COUNT {
                if b.class_bytes[i] > b.class_bytes[best] {
                    best = i;
                }
            }
            if b.class_bytes[best] > 0 {
                b.vclass = VisualClass::from_index(best);
            }
        }
        self.birds
            .retain(|_, b| b.ended.is_none_or(|t| now - t < LAND_S));
        for p in self.predators.values_mut() {
            p.prev = p.pos;
            p.rate = Self::rate(&p.marks, now);
        }
        self.predators
            .retain(|_, p| now - p.last < PREDATOR_HOLD_S + PREDATOR_FADE_S);
        self.bird_n = self.birds.len().div_ceil(BIRDS_MAX).max(1);
        // Fixed steps up to `now`.
        if self.sim > now {
            self.sim = now;
        }
        let mut guard = 0;
        while self.sim + STEP_S <= now && guard < 120 {
            self.sim += STEP_S;
            self.step(STEP_S as f32);
            guard += 1;
        }
        if guard == 120 {
            // A long pause (hidden panel): skip the rest, nothing is replayed.
            self.sim = now;
        }
        // Taking-off birds fly a fixed curve from their source side to
        // their place at the nest.
        for b in self.birds.values_mut() {
            if b.ended.is_some() || now - b.born >= TAKEOFF_S {
                continue;
            }
            let f = ((now - b.born) / TAKEOFF_S).clamp(0.0, 1.0) as f32;
            let f = f * f * (3.0 - 2.0 * f);
            let end = perch(b.vclass, b.hash);
            let mid = Vec3::new(
                (b.start.x + end.x) * 0.5,
                end.y.max(b.start.y) + 0.35,
                (b.start.z + end.z) * 0.5,
            );
            let at = |t: f32| {
                let u = 1.0 - t;
                b.start * (u * u) + mid * (2.0 * u * t) + end * (t * t)
            };
            let p = at(f);
            let d = at((f + 0.02).min(1.0)) - at((f - 0.02).max(0.0));
            if d.length() > 1e-5 {
                b.heading = d.normalize();
            }
            b.pos = p;
            b.vel = Vec3::ZERO;
        }
        // Landing birds sink along a fixed curve.
        for b in self.birds.values_mut() {
            if let Some(t) = b.ended {
                let f = ((now - t) / LAND_S).clamp(0.0, 1.0) as f32;
                let g = Vec3::new(b.land_from.x, 0.0, b.land_from.z);
                b.pos = b.land_from.lerp(g, 1.0 - (1.0 - f) * (1.0 - f));
                b.vel = Vec3::ZERO;
            }
        }
    }

    /// One flocking step: deterministic rules on the current state.
    fn step(&mut self, dt: f32) {
        let n = self.bird_n;
        // Flock aggregates (centre, heading) per class.
        let mut centre = [Vec3::ZERO; VisualClass::COUNT];
        let mut heading = [Vec3::ZERO; VisualClass::COUNT];
        let mut count = [0u32; VisualClass::COUNT];
        let keys: Vec<Key> = self
            .birds
            .iter()
            .enumerate()
            .filter(|(i, (_, b))| i % n == 0 && b.ended.is_none() && self.now - b.born >= TAKEOFF_S)
            .map(|(_, (k, _))| *k)
            .collect();
        for k in &keys {
            let b = &self.birds[k];
            let c = b.vclass.index();
            centre[c] += b.pos;
            heading[c] += b.vel;
            count[c] += 1;
        }
        for c in 0..VisualClass::COUNT {
            if count[c] > 0 {
                centre[c] /= count[c] as f32;
                heading[c] /= count[c] as f32;
            }
        }
        // Neighbour grid for the separation rule.
        let cell = SEPARATION * 2.0;
        let cell_of = |p: Vec3| {
            (
                (p.x / cell).floor() as i32,
                (p.y / cell).floor() as i32,
                (p.z / cell).floor() as i32,
            )
        };
        let mut grid: HashMap<(i32, i32, i32), Vec<(Vec3, u8)>> = HashMap::new();
        for k in &keys {
            let b = &self.birds[k];
            grid.entry(cell_of(b.pos))
                .or_default()
                .push((b.pos, b.vclass.index() as u8));
        }
        let preds: Vec<(Vec3, f32)> = self
            .predators
            .values()
            .filter(|p| self.now - p.last < PREDATOR_HOLD_S)
            .map(|p| (p.pos, p.rate))
            .collect();
        for k in &keys {
            let Some(b) = self.birds.get_mut(k) else {
                continue;
            };
            let c = b.vclass.index();
            let home = nest(b.vclass);
            let mut v_speed = speed(b.pps);
            // Rule 1: circle the nest on the flow's own ring.
            let ring = 0.22 + 0.4 * unit(b.hash);
            let lift = (unit(mix(b.hash ^ 0x7a11)) - 0.5) * 0.35;
            let to_home = Vec3::new(home.x - b.pos.x, 0.0, home.z - b.pos.z);
            let dist = to_home.length();
            let radial = if dist > 1e-4 { to_home / dist } else { Vec3::X };
            let sense = if b.hash & 1 == 0 { 1.0 } else { -1.0 };
            let tangent = Vec3::new(-radial.z, 0.0, radial.x) * sense;
            let mut desired = tangent + radial * ((dist - ring) * 2.5).clamp(-1.5, 1.5);
            desired.y = ((home.y + lift - b.pos.y) * 2.0).clamp(-1.0, 1.0);
            // Rules 2 and 3: the flock's centre and heading.
            if count[c] > 1 {
                desired += (centre[c] - b.pos) * 0.35;
                desired += heading[c] * 0.4;
            }
            // Rule 4: distance to neighbours of the same flock.
            let (cx, cy, cz) = cell_of(b.pos);
            for dx in -1..=1 {
                for dy in -1..=1 {
                    for dz in -1..=1 {
                        if let Some(v) = grid.get(&(cx + dx, cy + dy, cz + dz)) {
                            for &(q, qc) in v {
                                if qc as usize != c {
                                    continue;
                                }
                                let d = b.pos - q;
                                let l = d.length();
                                if l > 1e-5 && l < SEPARATION {
                                    desired += d / l * (SEPARATION - l) / SEPARATION * 3.0;
                                }
                            }
                        }
                    }
                }
            }
            // Rule 5: away from predators, as fast as they are active.
            for &(pp, rate) in &preds {
                let d = b.pos - pp;
                let l = d.length();
                if l < FEAR_R && l > 1e-5 {
                    let w = (FEAR_R - l) / FEAR_R;
                    desired += d / l * w * 6.0;
                    v_speed = v_speed.max(speed(rate) * w);
                }
            }
            let target = desired.normalize_or_zero() * v_speed;
            let k = (TURN * dt).min(1.0);
            b.vel += (target - b.vel) * k;
            if v_speed == 0.0 && b.vel.length() < 1e-3 {
                b.vel = Vec3::ZERO;
            }
            b.pos += b.vel * dt;
            if b.vel.length() > 1e-3 {
                b.heading = b.vel.normalize();
            }
        }
        // Predators move with their marked packets toward the nearest flock.
        let centres: Vec<Vec3> = (0..VisualClass::COUNT)
            .filter(|&c| count[c] > 0)
            .map(|c| centre[c])
            .collect();
        for p in self.predators.values_mut() {
            if self.now - p.last >= PREDATOR_HOLD_S {
                continue;
            }
            let target = centres
                .iter()
                .min_by(|a, b| a.distance(p.pos).total_cmp(&b.distance(p.pos)))
                .copied()
                .unwrap_or(Vec3::new(0.0, NEST_Y, 0.0));
            let d = target - p.pos;
            let v = speed(p.rate) * 1.3;
            if d.length() > 0.05 && v > 0.0 {
                let dir = d.normalize();
                p.heading = dir;
                p.pos += dir * v * dt;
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

    fn chevron(pr: &mut Prims, p: Vec3, dir: Vec3, len: f32, rgb: [f32; 3], i: f32, pid: u32) {
        let f = if dir.length() > 1e-4 {
            dir.normalize()
        } else {
            Vec3::X
        };
        let side = f.cross(Vec3::Y).normalize_or(Vec3::Z);
        let w = len * 0.55;
        let up = Vec3::Y * w * 0.45;
        let tip = p + f * len * 0.6;
        let l = p - f * len * 0.4 + side * w + up;
        let r = p - f * len * 0.4 - side * w + up;
        let notch = p - f * len * 0.12;
        pr.tri(tip, l, notch, rgb, i, pid);
        pr.tri(tip, notch, r, rgb, i, pid);
    }

    fn build(&self, pr: &mut Prims) {
        if self.birds.is_empty() && self.predators.is_empty() {
            return;
        }
        let x = Vec3::X;
        let z = Vec3::Z;
        // The LAN on the ground and the nests of the flocks present.
        pr.circle(
            Vec3::ZERO,
            LAN_R,
            x,
            z,
            48,
            false,
            [0.45, 0.65, 0.55],
            0.5,
            0,
        );
        let mut present = [0u32; VisualClass::COUNT];
        for b in self.birds.values() {
            present[b.vclass.index()] += 1;
        }
        for &vc in &FLOCK_CLASSES {
            if present[vc.index()] == 0 {
                continue;
            }
            let n = nest(vc);
            let rgb = self.rgb(vc);
            pr.circle(n, 0.07, x, z, 24, false, rgb, 0.7, 0);
            pr.line(Vec3::new(n.x, 0.0, n.z), n - Vec3::Y * 0.07, rgb, 0.12, 0);
        }
        let n = self.bird_n;
        for (i, (_, b)) in self.birds.iter().enumerate() {
            if i % n != 0 {
                continue;
            }
            let rgb = self.rgb(b.vclass);
            let alpha = match b.ended {
                Some(t) => (1.0 - ((self.now - t) / LAND_S) as f32 * 0.8).clamp(0.0, 1.0),
                None => 1.0,
            };
            let len = bird_size(b.bytes);
            // Swept streak from the last frame's position: a continuous
            // line with trails on, not separate copies.
            let from = Prims::streak_start(b.prev, b.pos, STREAK_MAX);
            if from.distance(b.pos) > 1e-4 {
                pr.line2(from, 0.2 * alpha, b.pos, 0.9 * alpha, rgb, b.pid);
            }
            Self::chevron(pr, b.pos, b.heading, len, rgb, 1.2 * alpha, b.pid);
            pr.disc(b.pos, len * 0.18, rgb, 1.4 * alpha, b.pid, Style::Dot);
        }
        let red = self.rgb(VisualClass::Anomaly);
        for p in self.predators.values() {
            let gone = self.now - p.last - PREDATOR_HOLD_S;
            let a = if gone > 0.0 {
                (1.0 - gone / PREDATOR_FADE_S).clamp(0.0, 1.0) as f32
            } else {
                1.0
            };
            let from = Prims::streak_start(p.prev, p.pos, STREAK_MAX);
            if from.distance(p.pos) > 1e-4 {
                pr.line2(from, 0.3 * a, p.pos, 1.4 * a, red, p.pid);
            }
            Self::chevron(pr, p.pos, p.heading, 0.16, red, 1.6 * a, p.pid);
            pr.disc(p.pos, 0.05, red, 1.4 * a, p.pid, Style::Ring);
            pr.circle(p.pos, FEAR_R, x, z, 48, true, red, 0.15 * a, p.pid);
        }
    }

    pub fn label_count(h: f32) -> usize {
        ((h / LABEL_PX).round() as usize).clamp(LABELS_MIN, LABELS_MAX)
    }

    /// Name of a bird's flow through the privacy level.
    fn flow_name(rec: &FlowRecord, ui: &Ui) -> Vec<String> {
        let mut v = Vec::new();
        if ui.privacy.hides() {
            return v;
        }
        v.extend(labels::device_lines(rec, ui));
        if rec.name_kind == NameKind::Sni || rec.name_kind == NameKind::Dns {
            v.push(labels::short_name(
                &ui.record_name(rec.name_kind, rec.name()),
            ));
        }
        v.push(ui.record_ip(rec).to_string());
        v
    }

    /// Labels: the LAN, every nest present (class and bird count), the
    /// predators (attacker address), the selected bird and the fastest
    /// birds (name or address, pps).
    pub fn labels(&self, out: &mut TextBatch, cx: &LabelCtx<'_>) {
        if self.birds.is_empty() && self.predators.is_empty() {
            return;
        }
        let ui = cx.ui;
        let fs = cx.font_size();
        let mut placer = cx.placer();
        let fixed = |out: &mut TextBatch,
                     placer: &mut labelstyle::Placer,
                     p: Vec3,
                     lines: &[labelstyle::Line<'_>]| {
            let Some((px, py)) = cx.project(p) else {
                return;
            };
            let (bw, bh) = labelstyle::measure(lines, fs);
            if let Some((x, y, far)) = placer.around(px, py, bw, bh, 6.0) {
                if far {
                    labelstyle::leader(out, px, py, [x, y, bw, bh]);
                }
                labelstyle::draw(out, cx.atlas, x, y, lines, fs);
            }
        };
        let lan = ui.t("fl-lan");
        fixed(
            out,
            &mut placer,
            Vec3::ZERO,
            &[(lan.as_str(), [0.7, 0.9, 0.8, 0.92])],
        );
        let mut present = [0u32; VisualClass::COUNT];
        for b in self.birds.values().filter(|b| b.ended.is_none()) {
            present[b.vclass.index()] += 1;
        }
        for &vc in &FLOCK_CLASSES {
            let k = present[vc.index()];
            if k == 0 {
                continue;
            }
            let t = ui.ta(
                "fl-nest",
                &[("class", ui.class(vc).as_str().into()), ("n", k.into())],
            );
            let c = self.rgb(vc);
            fixed(
                out,
                &mut placer,
                nest(vc) + Vec3::Y * 0.12,
                &[(
                    t.as_str(),
                    [c[0].max(0.5), c[1].max(0.5), c[2].max(0.5), 0.95],
                )],
            );
        }
        let red = [1.0, 0.55, 0.5, 0.98];
        let info = [0.62, 0.82, 0.72, 0.9];
        for p in self.predators.values() {
            let mut lines: Vec<String> = vec![ui.t("fl-predator")];
            if !ui.privacy.hides() {
                if let Some((a, v6)) = p.ip {
                    let a = if v6 {
                        std::net::Ipv6Addr::from(a).to_string()
                    } else {
                        format!("{}.{}.{}.{}", a[0], a[1], a[2], a[3])
                    };
                    lines.push(ui.render(&bitfrost_core::markup::ip(&a)));
                }
                if let Some(m) = p.mac {
                    // MAC with the user's name and the vendor (the name
                    // is a local-name span: promo fakes it).
                    lines.push(ui.render(&bitfrost_core::watch::mac_vendor(&m)));
                }
            }
            let _ = p.rec;
            let ls: Vec<labelstyle::Line<'_>> = lines
                .iter()
                .enumerate()
                .map(|(i, t)| (t.as_str(), if i == 0 { red } else { info }))
                .collect();
            fixed(out, &mut placer, p.pos, &ls);
        }
        let sel = cx.selected;
        let mut birds: Vec<&Bird> = self
            .birds
            .values()
            .filter(|b| b.ended.is_none() && (b.pps > 0.0 || (sel != 0 && b.pid == sel)))
            .collect();
        birds.sort_by(|a, b| {
            (sel != 0 && b.pid == sel)
                .cmp(&(sel != 0 && a.pid == sel))
                .then(b.pps.total_cmp(&a.pps))
                .then(a.hash.cmp(&b.hash))
        });
        birds.truncate(Self::label_count(cx.h));
        let items: Vec<(&Bird, f32, f32)> = birds
            .into_iter()
            .filter_map(|b| cx.project(b.pos).map(|(x, y)| (b, x, y)))
            .collect();
        for &(_, px, py) in &items {
            placer.reserve([px - 4.0, py - 4.0, 8.0, 8.0]);
        }
        let gold = [1.0, 0.88, 0.5, 0.98];
        let name_c = [0.93, 1.0, 0.95, 0.96];
        for (b, px, py) in items {
            let head = if sel != 0 && b.pid == sel {
                gold
            } else {
                name_c
            };
            let mut lines: Vec<(String, [f32; 4])> = b
                .rec
                .as_ref()
                .map(|r| Self::flow_name(r, ui))
                .unwrap_or_default()
                .into_iter()
                .enumerate()
                .map(|(i, t)| (t, if i == 0 { head } else { info }))
                .collect();
            let pps = ui.ta(
                "fl-pps",
                &[("pps", format!("{:.1}", b.pps).as_str().into())],
            );
            let c = if lines.is_empty() { head } else { info };
            lines.push((pps, c));
            let ls: Vec<labelstyle::Line<'_>> =
                lines.iter().map(|(t, c)| (t.as_str(), *c)).collect();
            let (bw, bh) = labelstyle::measure(&ls, fs);
            let Some((x, y, far)) = placer.around(px, py, bw, bh, 8.0) else {
                continue;
            };
            if far {
                labelstyle::leader(out, px, py, [x, y, bw, bh]);
            }
            labelstyle::draw(out, cx.atlas, x, y, &ls, fs);
        }
    }

    /// HUD line.
    pub fn status(&self, ui: &Ui) -> String {
        let flying = self.birds.values().filter(|b| b.ended.is_none()).count();
        let mut flocks = [false; VisualClass::COUNT];
        for b in self.birds.values().filter(|b| b.ended.is_none()) {
            flocks[b.vclass.index()] = true;
        }
        let preds = self
            .predators
            .values()
            .filter(|p| self.now - p.last < PREDATOR_HOLD_S)
            .count();
        ui.ta(
            "fl-status",
            &[
                ("birds", (flying as u32).into()),
                (
                    "flocks",
                    (flocks.iter().filter(|f| **f).count() as u32).into(),
                ),
                ("predators", (preds as u32).into()),
                ("n", (self.bird_n as u32).into()),
            ],
        )
    }

    pub fn sampling(&self) -> u32 {
        self.bird_n as u32
    }

    /// Where a flow's bird or a host's predator flies now, for the kiosk
    /// director camera; None when it is not in the sky or sampled out.
    pub fn locate(&self, s: &crate::kiosk_cam::Subject) -> Option<Vec3> {
        use crate::kiosk_cam::Subject;
        let n = self.bird_n.max(1);
        let bird = |key: &Key| -> Option<Vec3> {
            let i = self.birds.keys().position(|k| k == key)?;
            let b = &self.birds[key];
            (i % n == 0 && b.ended.is_none() && b.pos.is_finite()).then_some(b.pos)
        };
        let predator = |ip: &Option<([u8; 16], bool)>, mac: &Option<[u8; 6]>| {
            ip.and_then(|(a, v6)| self.predators.get(&PredKey::Ip(a, v6)))
                .or_else(|| mac.and_then(|m| self.predators.get(&PredKey::Mac(m))))
                .map(|p| p.pos)
                .filter(|p| p.is_finite())
        };
        match s {
            Subject::Flow { key, far, near, .. } => bird(key)
                .or_else(|| predator(far, &None))
                .or_else(|| predator(near, &None)),
            Subject::Host { ip, mac } => predator(ip, mac),
        }
    }

    /// (position, velocity, class, landing) of every bird (tests).
    pub fn birds(&self) -> Vec<(Vec3, Vec3, VisualClass, bool)> {
        self.birds
            .values()
            .map(|b| (b.pos, b.vel, b.vclass, b.ended.is_some()))
            .collect()
    }

    /// Predator positions (tests).
    pub fn predators(&self) -> Vec<Vec3> {
        self.predators.values().map(|p| p.pos).collect()
    }

    /// Who the predators are: (address, MAC) each (tests).
    pub fn predator_sources(&self) -> Vec<PredatorSource> {
        self.predators.values().map(|p| (p.ip, p.mac)).collect()
    }
}

impl Draw3d for Flocks {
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

pub fn flocks_hint() -> CameraHint {
    CameraHint {
        yaw: 0.2,
        pitch: 0.55,
        dist: 6.2,
        target: Vec3::new(0.0, 0.6, 0.0),
    }
}

impl Scene for Flocks {
    fn name_key(&self) -> &'static str {
        "scene-flocks"
    }

    fn legend(&self) -> Vec<LegendItem> {
        flocks_legend()
    }

    fn camera_hint(&self) -> Option<CameraHint> {
        Some(flocks_hint())
    }
}

pub fn flocks_legend() -> Vec<LegendItem> {
    let fx = |e: FlockElem| Element::Effect(e as u8);
    let item = |id: &str, icon, covers: Vec<Element>| LegendItem {
        section: Section::Flocks,
        title_key: format!("legend-fl-{id}-title"),
        body_key: format!("legend-fl-{id}-body"),
        icon,
        covers,
    };
    let mut v = vec![
        item(
            "bird",
            Icon::Bird(VisualClass::Tls, false),
            vec![fx(FlockElem::Bird), fx(FlockElem::Size)],
        ),
        item(
            "speed",
            Icon::Bird(VisualClass::Quic, false),
            vec![fx(FlockElem::Speed), fx(FlockElem::Hover)],
        ),
        item(
            "flock",
            Icon::Nest,
            vec![
                fx(FlockElem::Flock),
                fx(FlockElem::Nest),
                fx(FlockElem::Rules),
            ],
        ),
        item(
            "takeoff",
            Icon::OrbitRing(false),
            vec![
                fx(FlockElem::Lan),
                fx(FlockElem::TakeOffLan),
                fx(FlockElem::TakeOffRim),
            ],
        ),
        item(
            "landing",
            Icon::Bird(VisualClass::Plain, false),
            vec![fx(FlockElem::Landing)],
        ),
        item(
            "predator",
            Icon::Bird(VisualClass::Anomaly, true),
            vec![fx(FlockElem::Predator), fx(FlockElem::Scatter)],
        ),
        item("labels", Icon::Labels, vec![fx(FlockElem::Labels)]),
        item(
            "sampling",
            Icon::Badge("1:N"),
            vec![fx(FlockElem::Sampling)],
        ),
    ];
    v.extend(class_items());
    v.extend(hud_items());
    v.extend(panel_items());
    v
}

#[cfg(test)]
mod tests {
    use super::*;
    use bitfrost_core::l7;

    fn ev(flow: u32, t: f64, fl: u8, l7v: u8) -> Event {
        Event {
            ts_ns: (t * 1e9) as u64,
            flow_id: flow,
            len: 1200,
            kind: kind::TCP,
            l7: l7v,
            flags: fl,
            ..Default::default()
        }
    }

    fn rec(flow: u32, local: bool) -> FlowRecord {
        FlowRecord {
            flow_id: flow,
            local_initiated: local,
            remote_ip: [203, 0, 113, flow as u8, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0],
            local_ip: [192, 168, 1, 5, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0],
            ..Default::default()
        }
    }

    fn run(f: &mut Flocks, from: f64, to: f64, mut feed: impl FnMut(&mut Flocks, f64)) {
        let mut t = from;
        while t < to {
            t += 0.05;
            feed(f, t);
            f.tick(t);
        }
    }

    #[test]
    fn take_off_fly_hover_and_land() {
        let mut f = Flocks::model(Palette::default());
        let r = rec(1, true);
        // 20 pps for 4 s: the bird rises from the LAN and flies.
        run(&mut f, 0.0, 4.0, |f, t| {
            f.ingest(&ev(1, t, flags::ACK, l7::TLS), 1, Some(&r), t)
        });
        let (p, v, vc, landing) = f.birds()[0];
        assert_eq!(vc, VisualClass::Tls);
        assert!(!landing && v.length() > 0.05, "{v:?}");
        assert!(p.y > 0.3, "rose from the LAN: {p:?}");
        // No packets: once the packet window is empty it slows to a hover
        // and stands still.
        run(&mut f, 4.0, 10.0, |_, _| {});
        let a = f.birds()[0];
        run(&mut f, 10.0, 11.0, |_, _| {});
        let b = f.birds()[0];
        assert_eq!(a.0, b.0, "an idle flow hovers in place");
        assert_eq!(b.1, Vec3::ZERO);
        // FIN: it lands and is gone.
        f.ingest(
            &ev(1, 11.1, flags::FIN | flags::ACK, l7::TLS),
            1,
            Some(&r),
            11.1,
        );
        run(&mut f, 11.1, 11.1 + LAND_S * 0.5, |_, _| {});
        assert!(f.birds()[0].3, "landing");
        run(&mut f, 11.1 + LAND_S * 0.5, 11.1 + LAND_S + 0.2, |_, _| {});
        assert!(f.birds().is_empty());
    }

    #[test]
    fn far_side_flows_come_from_the_rim_and_flocks_form_by_class() {
        let mut f = Flocks::model(Palette::default());
        let inbound = rec(2, false);
        f.ingest(&ev(2, 0.0, flags::SYN, l7::UNKNOWN), 2, Some(&inbound), 0.0);
        let p = f.birds()[0].0;
        assert!(Vec3::new(p.x, 0.0, p.z).length() > R_RIM * 0.9, "{p:?}");
        // Several TLS and QUIC flows: after a while each class gathers
        // around its own nest.
        let mut f = Flocks::model(Palette::default());
        let recs: Vec<FlowRecord> = (10..22).map(|i| rec(i, true)).collect();
        run(&mut f, 0.0, 20.0, |f, t| {
            for r in &recs {
                let l = if r.flow_id % 2 == 0 {
                    l7::TLS
                } else {
                    l7::QUIC
                };
                f.ingest(&ev(r.flow_id, t, flags::ACK, l), r.flow_id, Some(r), t);
            }
        });
        for (p, _, vc, _) in f.birds() {
            let n = nest(vc);
            let d = Vec3::new(p.x - n.x, 0.0, p.z - n.z).length();
            assert!(d < 0.9, "{vc:?} bird {d} from its nest");
        }
    }

    #[test]
    fn same_input_same_flight() {
        let go = || {
            let mut f = Flocks::model(Palette::default());
            let recs: Vec<FlowRecord> = (1..9).map(|i| rec(i, i % 3 != 0)).collect();
            run(&mut f, 0.0, 6.0, |f, t| {
                for r in &recs {
                    if ((t * 20.0) as u32).is_multiple_of(r.flow_id) {
                        f.ingest(
                            &ev(r.flow_id, t, flags::ACK, l7::TLS),
                            r.flow_id,
                            Some(r),
                            t,
                        );
                    }
                }
            });
            f.birds()
        };
        assert_eq!(go(), go());
    }

    #[test]
    fn predators_are_marked_packets_and_flocks_scatter() {
        let mut f = Flocks::model(Palette::default());
        let recs: Vec<FlowRecord> = (1..7).map(|i| rec(i, true)).collect();
        run(&mut f, 0.0, 8.0, |f, t| {
            for r in &recs {
                f.ingest(
                    &ev(r.flow_id, t, flags::ACK, l7::TLS),
                    r.flow_id,
                    Some(r),
                    t,
                );
            }
        });
        assert!(f.predators().is_empty(), "no predator without an anomaly");
        let mut scan = rec(100, false);
        scan.remote_ip[3] = 66;
        run(&mut f, 8.0, 14.0, |f, t| {
            let mut e = ev(100, t, flags::SYN | flags::ANOMALY, l7::UNKNOWN);
            for _ in 0..5 {
                e.dst_port += 1;
                f.ingest(&e, 100, Some(&scan), t);
            }
        });
        assert_eq!(f.predators().len(), 1, "one predator per attacker");
        assert!(
            f.birds().iter().all(|b| b.2 != VisualClass::Anomaly),
            "marked packets are no birds"
        );
        // It hunted toward the TLS flock.
        let p = f.predators()[0];
        let n = nest(VisualClass::Tls);
        assert!(p.distance(n) < 1.5, "{p:?}");
    }

    #[test]
    fn legend_covers_every_object_and_effect() {
        let mut all: Vec<Element> = FlockElem::ALL
            .iter()
            .map(|&e| Element::Effect(e as u8))
            .collect();
        all.extend(VisualClass::ALL.iter().map(|&c| Element::Class(c)));
        crate::scene::assert_legend(&flocks_legend(), &all);
    }
}
