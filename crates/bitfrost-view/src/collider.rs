//! Collision detector (SCENES 2.1): an event display of a particle
//! accelerator. Every new connection is a collision in the centre of the
//! detector; its packets fly out as tracks.
//!
//! - Track = one real packet: the first [`FIRST_TRACKS`] packets of a
//!   connection, then every [`EVERY_NTH`]-th (and above the budget every N-th
//!   of those, HUD "1:N"). The tracks of one connection form a jet around
//!   an angle derived from the flow hash.
//! - Curvature: the side it bends to = direction (toward us / away from
//!   us, like the charge in a magnetic field), radius = packet size: large
//!   packets fly almost straight, small ones curl into a loop.
//! - Colour = class. Tracks are drawn progressively and fade within
//!   [`TRACK_LIFE_S`].
//! - Detector layers = network layers: the tracking chamber (L2/L3: every
//!   packet leaves hits where it crosses a layer), the calorimeter (L4: a
//!   ring of towers by port that collects the bytes and lets them decay),
//!   the muon chambers (L7: a connection whose protocol is identified
//!   leaves a hit at its jet angle).
//! - TRIGGER on interesting events: new SNI, new file, anomaly.
//!
//! The detector frame is static; without packets nothing moves.

use std::collections::{HashMap, HashSet, VecDeque};

use bitfrost_core::{
    Event, FlowRecord, Palette, StrKind, StringEvent, VisualClass, classify, flags, kind, l7,
};
use glam::{Vec2, Vec3};

use crate::camera::OrbitCam;
use crate::gpu::GpuCtx;
use crate::hud::TextBatch;
use crate::labelstyle::{self, LabelCtx};
use crate::planetarium::mix;
use crate::prims::{PrimGpu, Prims, Style};
use crate::renderer::{Draw3d, GpuShared};
use crate::sampling::Sampler;
use crate::scene::{
    CameraHint, Element, Icon, LegendItem, Scene, Section, class_items, hud_items, panel_items,
};
use crate::ui::Ui;
use crate::waterfall::{COLS, port_column, service_port};

/// Every connection shows its first packets as tracks…
pub const FIRST_TRACKS: u64 = 8;
/// …then every n-th packet.
pub const EVERY_NTH: u64 = 16;
/// Tracks per second before sampling.
pub const TRACK_BUDGET: f32 = 300.0;
pub const TRACK_LIFE_S: f32 = 2.5;
/// A track is drawn out over this time (progressive drawing).
pub const GROW_S: f32 = 0.35;
pub const SEGMENTS: usize = 28;
/// Radii of the layers.
pub const R_TRACKER: f32 = 0.5;
pub const TRACKER_LAYERS: [f32; 3] = [0.16, 0.32, 0.48];
pub const R_CALO: f32 = 0.58;
pub const CALO_DEPTH: f32 = 0.36;
pub const R_MUON: f32 = 1.12;
pub const HALF_LEN: f32 = 0.95;
/// Calorimeter energy decays with this time constant…
pub const CALO_TAU_S: f64 = 2.0;
/// …and is gone below this many bytes.
pub const CALO_FLOOR: f64 = 64.0;
/// Bytes of a full tower (log scale).
pub const CALO_FULL: f64 = 1e7;
pub const FLASH_S: f32 = 0.4;
pub const MUON_S: f32 = 3.0;
pub const TRIGGER_S: f64 = 4.0;
/// A connection is forgotten after this long without packets.
pub const FLOW_FORGET_S: f64 = 60.0;
pub const PRIM_CAP: usize = 196_608;
const FOV_Y: f32 = 40.0;
/// Golden angle: spreads the tracks of a jet evenly, deterministically.
const GOLDEN: f32 = 2.399_963;
const JET_SPREAD: f32 = 0.24;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ColElem {
    Collision,
    Track,
    Curvature,
    Charge,
    Jet,
    Color,
    Hits,
    Calorimeter,
    TowerColor,
    Muon,
    Trigger,
    Layers,
    Fade,
    Sampling,
}

impl ColElem {
    pub const ALL: [ColElem; 14] = [
        ColElem::Collision,
        ColElem::Track,
        ColElem::Curvature,
        ColElem::Charge,
        ColElem::Jet,
        ColElem::Color,
        ColElem::Hits,
        ColElem::Calorimeter,
        ColElem::TowerColor,
        ColElem::Muon,
        ColElem::Trigger,
        ColElem::Layers,
        ColElem::Fade,
        ColElem::Sampling,
    ];
}

/// Radius of curvature of a packet of `len` bytes (world units).
pub fn curvature_radius(len: u16) -> f32 {
    0.05 + 1.25 * (len.min(1500) as f32 / 1500.0)
}

fn unit(h: u32) -> f32 {
    (h >> 8) as f32 / (1u32 << 24) as f32
}

/// Geometry of one track (pure function of the packet and its flow).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Helix {
    pub phi: f32,
    pub cot_theta: f32,
    pub radius: f32,
    /// +1 = toward us (inbound), -1 = away from us.
    pub charge: f32,
    /// Transverse path length until it leaves the tracker or loops 1.5×.
    pub length: f32,
}

impl Helix {
    pub fn new(pid: u32, k: u64, len: u16, inbound: bool) -> Helix {
        let h = mix(pid);
        let phi_j = unit(h) * std::f32::consts::TAU;
        let theta_j = 0.55 + unit(mix(h ^ 0x9e37)) * 2.0;
        let a = k as f32 * GOLDEN;
        let s = JET_SPREAD * (0.35 + 0.65 * ((k % 7) as f32 / 6.0));
        let phi = phi_j + s * a.cos();
        let theta = (theta_j + s * a.sin()).clamp(0.3, std::f32::consts::PI - 0.3);
        let radius = curvature_radius(len);
        let charge = if inbound { 1.0 } else { -1.0 };
        let cot_theta = theta.cos() / theta.sin();
        let mut hx = Helix {
            phi,
            cot_theta,
            radius,
            charge,
            length: 0.0,
        };
        // Leave the tracker (transverse) or the barrel (z), at most 1.5 turns.
        let max_s = 1.5 * std::f32::consts::TAU * radius;
        let mut s_end = max_s;
        let steps = 200;
        for i in 1..=steps {
            let si = max_s * i as f32 / steps as f32;
            let p = hx.at(si);
            if Vec2::new(p.x, p.y).length() >= R_TRACKER || p.z.abs() >= HALF_LEN {
                s_end = si;
                break;
            }
        }
        hx.length = s_end;
        hx
    }

    /// Point at transverse path length `s` (beam axis = z).
    pub fn at(&self, s: f32) -> Vec3 {
        let (r, q) = (self.radius, self.charge);
        let c = Vec2::new(-self.phi.sin(), self.phi.cos()) * (r * q);
        let a = self.phi + q * s / r;
        let xy = c + Vec2::new(a.sin(), -a.cos()) * (r * q);
        Vec3::new(xy.x, xy.y, s * self.cot_theta)
    }
}

struct Track {
    born: f64,
    helix: Helix,
    vclass: VisualClass,
    pid: u32,
    /// Part of a triggered connection (drawn brighter).
    boost: bool,
}

struct FlowState {
    packets: u64,
    last: f64,
    l7_hit: bool,
}

struct Flash {
    born: f64,
    size: f32,
    vclass: VisualClass,
    pid: u32,
}

struct MuonHit {
    born: f64,
    phi: f32,
    z: f32,
    l7: u8,
    pid: u32,
}

struct Trigger {
    born: f64,
    text: String,
    phi: f32,
    pid: u32,
}

#[derive(Clone, Copy, Default)]
struct Tower {
    energy: f64,
    class: [f32; VisualClass::COUNT],
    top_pid: u32,
    top_bytes: f64,
}

pub struct Collider {
    pub cam: OrbitCam,
    flows: HashMap<u32, FlowState>,
    tracks: VecDeque<Track>,
    flashes: VecDeque<Flash>,
    muons: VecDeque<MuonHit>,
    triggers: VecDeque<Trigger>,
    towers: Vec<Tower>,
    seen_names: HashSet<String>,
    sampler: Sampler,
    budget: f32,
    /// Collisions per second (last complete second).
    coll_bucket: (i64, u32),
    coll_rate: u32,
    /// Packets eligible / drawn in the last complete second (HUD ratio).
    pkt_bucket: (i64, u64, u64),
    ratio: u32,
    triggered: u64,
    now: f64,
    last_tick: f64,
    palette: Palette,
    prims: Prims,
    gpu: PrimGpu,
}

impl Collider {
    /// Sampling budget (per second) of the quality preset; the sampler
    /// starts over when it changes.
    pub fn set_budget(&mut self, per_s: f32) {
        if (per_s - self.budget).abs() > 1e-3 {
            self.budget = per_s;
            self.sampler = Sampler::new(per_s);
        }
    }

    pub fn new(ctx: &GpuCtx, shared: &GpuShared) -> Collider {
        Collider {
            cam: collider_hint().cam(),
            flows: HashMap::new(),
            tracks: VecDeque::new(),
            flashes: VecDeque::new(),
            muons: VecDeque::new(),
            triggers: VecDeque::new(),
            towers: vec![Tower::default(); COLS],
            seen_names: HashSet::new(),
            sampler: Sampler::new(TRACK_BUDGET),
            budget: TRACK_BUDGET,
            coll_bucket: (i64::MIN, 0),
            coll_rate: 0,
            pkt_bucket: (i64::MIN, 0, 0),
            ratio: 1,
            triggered: 0,
            now: 0.0,
            last_tick: 0.0,
            palette: shared.palette.clone(),
            prims: Prims::new(PRIM_CAP),
            gpu: PrimGpu::new(ctx, shared, "collider", PRIM_CAP),
        }
    }

    fn rgb(&self, vc: VisualClass) -> [f32; 3] {
        self.palette.color(vc).linear()
    }

    fn jet_phi(pid: u32) -> f32 {
        unit(mix(pid)) * std::f32::consts::TAU
    }

    pub fn ingest(&mut self, e: &Event, pid: u32, rec: Option<&FlowRecord>, now: f64) {
        if e.is_disk() || !matches!(e.kind, kind::TCP | kind::UDP | kind::ICMP) {
            return;
        }
        let vc = classify(e);
        let sec = now.floor() as i64;
        if self.pkt_bucket.0 != sec {
            if self.pkt_bucket.0 == sec - 1 {
                let (_, seen, drawn) = self.pkt_bucket;
                self.ratio = (seen as f64 / drawn.max(1) as f64).round().max(1.0) as u32;
            } else {
                self.ratio = 1;
            }
            self.pkt_bucket = (sec, 0, 0);
        }
        self.pkt_bucket.1 += 1;
        // Calorimeter: bytes by port.
        if let Some(port) = service_port(e) {
            let t = &mut self.towers[port_column(port)];
            let b = e.bytes() as f64;
            t.energy += b;
            t.class[vc.index()] += b as f32;
            if b > t.top_bytes || t.top_pid == 0 {
                t.top_bytes = b;
                t.top_pid = pid;
            }
        }
        let new = !self.flows.contains_key(&pid);
        let st = self.flows.entry(pid).or_insert(FlowState {
            packets: 0,
            last: now,
            l7_hit: false,
        });
        st.packets += 1;
        st.last = now;
        let k = st.packets - 1;
        let l7v = rec.map_or(e.l7, |r| r.l7.max(e.l7));
        let muon = l7v != l7::UNKNOWN && !st.l7_hit;
        if muon {
            st.l7_hit = true;
        }
        if new {
            if self.coll_bucket.0 != sec {
                self.coll_rate = if self.coll_bucket.0 == sec - 1 {
                    self.coll_bucket.1
                } else {
                    0
                };
                self.coll_bucket = (sec, 0);
            }
            self.coll_bucket.1 += 1;
            self.flashes.push_back(Flash {
                born: now,
                size: 0.02 + 0.03 * (e.bytes().max(1) as f32).log10() / 3.2,
                vclass: vc,
                pid,
            });
        }
        if muon {
            let hx = Helix::new(pid, 0, 1500, true);
            self.muons.push_back(MuonHit {
                born: now,
                phi: Self::jet_phi(pid),
                z: (R_MUON * hx.cot_theta).clamp(-HALF_LEN * 1.2, HALF_LEN * 1.2),
                l7: l7v,
                pid,
            });
        }
        if e.has(flags::ANOMALY) {
            self.trigger(pid, "ANOMALY".to_string(), now);
        }
        let eligible = k < FIRST_TRACKS || k.is_multiple_of(EVERY_NTH);
        if eligible && self.sampler.take(now) {
            self.pkt_bucket.2 += 1;
            let boost = self.triggers.iter().any(|t| t.pid == pid);
            self.tracks.push_back(Track {
                born: now,
                helix: Helix::new(pid, k, e.len, !e.is_outbound()),
                vclass: vc,
                pid,
                boost,
            });
        }
    }

    fn trigger(&mut self, pid: u32, text: String, now: f64) {
        self.triggered += 1;
        self.triggers.push_back(Trigger {
            born: now,
            text,
            phi: Self::jet_phi(pid),
            pid,
        });
        while self.triggers.len() > 6 {
            self.triggers.pop_front();
        }
    }

    /// Decoded strings: a new SNI, a new file or an anomaly is a TRIGGER.
    /// `text` is already rendered for the current privacy level.
    pub fn on_string(&mut self, s: &StringEvent, pid: u32, text: &str, now: f64) {
        let tag = match s.kind {
            StrKind::Sni => "SNI",
            StrKind::File => "FILE",
            StrKind::Anomaly => "ANOMALY",
            _ => return,
        };
        if s.kind != StrKind::Anomaly {
            if self.seen_names.len() > 4096 {
                self.seen_names.clear();
            }
            if !self.seen_names.insert(s.text.clone()) {
                return;
            }
        }
        let short: String = text.chars().take(40).collect();
        self.trigger(pid, format!("{tag} {short}"), now);
    }

    pub fn tick(&mut self, now: f64) {
        let dt = (now - self.last_tick).max(0.0);
        self.last_tick = now;
        self.now = now;
        self.sampler.idle(now);
        let sec = now.floor() as i64;
        if self.coll_bucket.0 < sec - 1 {
            self.coll_rate = 0;
        }
        if self.pkt_bucket.0 < sec - 1 {
            self.ratio = 1;
        }
        if dt > 0.0 {
            let k = (-dt / CALO_TAU_S).exp();
            for t in self.towers.iter_mut() {
                if t.energy <= 0.0 {
                    continue;
                }
                t.energy *= k;
                t.top_bytes *= k;
                for c in t.class.iter_mut() {
                    *c *= k as f32;
                }
                if t.energy < CALO_FLOOR {
                    *t = Tower::default();
                }
            }
        }
        let life = TRACK_LIFE_S as f64;
        while self.tracks.front().is_some_and(|t| now - t.born > life) {
            self.tracks.pop_front();
        }
        while self
            .flashes
            .front()
            .is_some_and(|f| now - f.born > FLASH_S as f64)
        {
            self.flashes.pop_front();
        }
        while self
            .muons
            .front()
            .is_some_and(|m| now - m.born > MUON_S as f64)
        {
            self.muons.pop_front();
        }
        while self
            .triggers
            .front()
            .is_some_and(|t| now - t.born > TRIGGER_S)
        {
            self.triggers.pop_front();
        }
        if self.flows.len() > 4096 || sec % 5 == 0 {
            self.flows.retain(|_, f| now - f.last < FLOW_FORGET_S);
        }
    }

    pub fn upload(&mut self, ctx: &GpuCtx) {
        let mut pr = std::mem::take(&mut self.prims);
        pr.clear();
        self.build(&mut pr);
        let focal = 1.0 / (FOV_Y.to_radians() * 0.5).tan();
        self.gpu.upload(ctx, &pr, focal);
        self.prims = pr;
    }

    fn build(&self, pr: &mut Prims) {
        let (x, y) = (Vec3::X, Vec3::Y);
        // Static detector: tracker layers, calorimeter and muon barrel.
        let frame = [0.3, 0.45, 0.4];
        for z in [-HALF_LEN, HALF_LEN] {
            for r in TRACKER_LAYERS {
                pr.circle(Vec3::new(0.0, 0.0, z), r, x, y, 64, false, frame, 0.05, 0);
            }
            pr.circle(
                Vec3::new(0.0, 0.0, z),
                R_CALO,
                x,
                y,
                96,
                false,
                frame,
                0.07,
                0,
            );
            pr.circle(
                Vec3::new(0.0, 0.0, z),
                R_CALO + CALO_DEPTH,
                x,
                y,
                96,
                false,
                frame,
                0.04,
                0,
            );
            pr.circle(
                Vec3::new(0.0, 0.0, z * 1.2),
                R_MUON,
                x,
                y,
                8,
                false,
                frame,
                0.09,
                0,
            );
        }
        for i in 0..8 {
            let a = i as f32 / 8.0 * std::f32::consts::TAU;
            let v = Vec3::new(a.cos(), a.sin(), 0.0) * R_MUON;
            pr.line(
                v + Vec3::Z * (-HALF_LEN * 1.2),
                v + Vec3::Z * (HALF_LEN * 1.2),
                frame,
                0.05,
                0,
            );
        }
        pr.line(
            Vec3::new(0.0, 0.0, -HALF_LEN * 1.4),
            Vec3::new(0.0, 0.0, HALF_LEN * 1.4),
            frame,
            0.06,
            0,
        );
        let now = self.now;
        // Calorimeter towers.
        let n = COLS as f32;
        for (i, t) in self.towers.iter().enumerate() {
            if t.energy <= 0.0 {
                continue;
            }
            let hgt = ((1.0 + t.energy).log10() / (1.0 + CALO_FULL).log10()).clamp(0.03, 1.0)
                as f32
                * CALO_DEPTH;
            let a0 = (i as f32 + 0.1) / n * std::f32::consts::TAU;
            let a1 = (i as f32 + 0.9) / n * std::f32::consts::TAU;
            let mut best = 0;
            for c in 1..t.class.len() {
                if t.class[c] > t.class[best] {
                    best = c;
                }
            }
            let rgb = self.rgb(VisualClass::from_index(best));
            let hz = 0.22;
            let p = |a: f32, r: f32, z: f32| Vec3::new(a.cos() * r, a.sin() * r, z);
            let (r0, r1) = (R_CALO, R_CALO + hgt);
            for z in [-hz, hz] {
                pr.quad(
                    [p(a0, r0, z), p(a1, r0, z), p(a1, r1, z), p(a0, r1, z)],
                    rgb,
                    0.5,
                    t.top_pid,
                );
            }
            pr.quad(
                [p(a0, r1, -hz), p(a1, r1, -hz), p(a1, r1, hz), p(a0, r1, hz)],
                rgb,
                0.7,
                t.top_pid,
            );
        }
        // Collisions in the centre.
        for f in &self.flashes {
            let t = ((now - f.born) as f32 / FLASH_S).clamp(0.0, 1.0);
            let rgb = self.rgb(f.vclass);
            pr.disc(
                Vec3::ZERO,
                f.size * (1.0 + 2.0 * t),
                rgb,
                3.0 * (1.0 - t),
                f.pid,
                Style::Dot,
            );
        }
        // Tracks: drawn out progressively, then fading.
        for tr in &self.tracks {
            let age = (now - tr.born) as f32;
            let grow = (age / GROW_S).clamp(0.0, 1.0);
            let fade = (1.0 - age / TRACK_LIFE_S).clamp(0.0, 1.0);
            let bright = fade * fade * if tr.boost { 2.2 } else { 1.0 };
            if bright <= 0.0 || grow <= 0.0 {
                continue;
            }
            let rgb = self.rgb(tr.vclass);
            let len = tr.helix.length * grow;
            let segs = ((SEGMENTS as f32 * grow).ceil() as usize).max(1);
            let mut prev = tr.helix.at(0.0);
            for sgm in 1..=segs {
                let p = tr.helix.at(len * sgm as f32 / segs as f32);
                pr.line(prev, p, rgb, 0.9 * bright, tr.pid);
                prev = p;
            }
            // Hits where the track crosses a tracker layer.
            for r in TRACKER_LAYERS {
                if let Some(s) = self.crossing(&tr.helix, r, len) {
                    pr.disc(tr.helix.at(s), 0.006, rgb, 1.4 * bright, tr.pid, Style::Dot);
                }
            }
        }
        // Muon chamber hits (L7 identified).
        for m in &self.muons {
            let t = ((now - m.born) as f32 / MUON_S).clamp(0.0, 1.0);
            let p = Vec3::new(m.phi.cos() * R_MUON, m.phi.sin() * R_MUON, m.z);
            pr.disc(
                p,
                0.022,
                [0.95, 0.85, 0.4],
                2.0 * (1.0 - t),
                m.pid,
                Style::Ring,
            );
            pr.disc(
                p,
                0.008,
                [0.95, 0.85, 0.4],
                2.0 * (1.0 - t),
                m.pid,
                Style::Dot,
            );
        }
        // Triggers: a marker at the jet angle outside the muon barrel.
        for t in &self.triggers {
            let k = (1.0 - (now - t.born) / TRIGGER_S).clamp(0.0, 1.0) as f32;
            let p = Vec3::new(t.phi.cos(), t.phi.sin(), 0.0) * (R_MUON * 1.08);
            let rgb = self.rgb(VisualClass::Anomaly);
            pr.line(Vec3::ZERO, p, rgb, 0.25 * k, t.pid);
            pr.disc(p, 0.03, rgb, 1.6 * k, t.pid, Style::Ring);
        }
    }

    /// Path length where the helix first reaches transverse radius `r`
    /// within `len` (tracker hits).
    fn crossing(&self, h: &Helix, r: f32, len: f32) -> Option<f32> {
        let steps = 48;
        let mut prev = 0.0;
        for i in 1..=steps {
            let s = len * i as f32 / steps as f32;
            let p = h.at(s);
            if Vec2::new(p.x, p.y).length() >= r {
                return Some((prev + s) * 0.5);
            }
            prev = s;
        }
        None
    }

    pub fn labels(&self, out: &mut TextBatch, cx: &LabelCtx<'_>) {
        let fs = cx.font_size();
        let ui = cx.ui;
        let mut placer = cx.placer();
        // Every label in one style and size; the line colour carries the
        // meaning.
        let mut put = |out: &mut TextBatch, p: Vec3, lines: &[(&str, [f32; 4], f32)]| {
            let Some((px, py)) = cx.project(p) else {
                return;
            };
            let lines: Vec<labelstyle::Line<'_>> = lines.iter().map(|l| (l.0, l.1)).collect();
            let (bw, bh) = labelstyle::measure(&lines, fs);
            let Some((x, y, far)) = placer.around(px, py, bw, bh, 4.0) else {
                return;
            };
            if far {
                labelstyle::leader(out, px, py, [x, y, bw, bh]);
            }
            labelstyle::draw(out, cx.atlas, x, y, &lines, fs);
        };
        let dim = [0.5, 0.7, 0.6, 0.8];
        let small = fs * 0.8;
        let red = [1.0, 0.45, 0.4, 1.0];
        let pink = [1.0, 0.8, 0.75, 0.95];
        // Triggers first: they matter most.
        for t in self.triggers.iter().rev() {
            let p = Vec3::new(t.phi.cos(), t.phi.sin(), 0.0) * (R_MUON * 1.12);
            put(
                out,
                p,
                &[("TRIGGER", red, fs), (t.text.as_str(), pink, fs * 0.85)],
            );
        }
        let gold = [1.0, 0.88, 0.45, 0.95];
        let now = self.now;
        for m in self.muons.iter().rev().take(8) {
            if now - m.born > 1.5 {
                continue;
            }
            let p = Vec3::new(m.phi.cos() * R_MUON, m.phi.sin() * R_MUON, m.z);
            put(out, p, &[(l7::name(m.l7), gold, small)]);
        }
        let tracker = ui.t("col-layer-tracker");
        let calo = ui.t("col-layer-calo");
        let muon = ui.t("col-layer-muon");
        put(
            out,
            Vec3::new(0.0, TRACKER_LAYERS[2], HALF_LEN),
            &[(tracker.as_str(), dim, small)],
        );
        put(
            out,
            Vec3::new(0.0, R_CALO + CALO_DEPTH, HALF_LEN),
            &[(calo.as_str(), dim, small)],
        );
        put(
            out,
            Vec3::new(0.0, R_MUON, HALF_LEN * 1.2),
            &[(muon.as_str(), dim, small)],
        );
    }

    pub fn status(&self, ui: &Ui) -> String {
        ui.ta(
            "col-status",
            &[
                ("rate", self.coll_rate.into()),
                ("n", (self.ratio.max(1) * self.sampler.n().max(1)).into()),
                ("triggers", (self.triggered as u32).into()),
            ],
        )
    }

    pub fn sampling(&self) -> u32 {
        self.sampler.n()
    }

    pub fn live_tracks(&self) -> usize {
        self.tracks.len()
    }
}

impl Draw3d for Collider {
    fn draw(&self, rp: &mut wgpu::RenderPass<'_>, s: &GpuShared) {
        self.gpu.draw(rp, s);
    }

    fn draw_pick(&self, rp: &mut wgpu::RenderPass<'_>, s: &GpuShared) {
        self.gpu.draw_pick(rp, s);
    }
}

pub fn collider_hint() -> CameraHint {
    CameraHint {
        yaw: 0.95,
        pitch: 0.3,
        dist: 5.0,
        target: Vec3::ZERO,
    }
}

impl Scene for Collider {
    fn name_key(&self) -> &'static str {
        "scene-collider"
    }

    fn legend(&self) -> Vec<LegendItem> {
        collider_legend()
    }

    fn camera_hint(&self) -> Option<CameraHint> {
        Some(collider_hint())
    }
}

pub fn collider_legend() -> Vec<LegendItem> {
    let fx = |e: ColElem| Element::Effect(e as u8);
    let item = |id: &str, icon, covers: Vec<Element>| LegendItem {
        section: Section::Collider,
        title_key: format!("legend-col-{id}-title"),
        body_key: format!("legend-col-{id}-body"),
        icon,
        covers,
    };
    let mut v = vec![
        item(
            "collision",
            Icon::Comet(VisualClass::Plain),
            vec![fx(ColElem::Collision)],
        ),
        item(
            "track",
            Icon::Track(VisualClass::Tls, false),
            vec![fx(ColElem::Track), fx(ColElem::Color), fx(ColElem::Fade)],
        ),
        item(
            "curvature",
            Icon::Track(VisualClass::Quic, true),
            vec![fx(ColElem::Curvature)],
        ),
        item(
            "charge",
            Icon::Track(VisualClass::Plain, true),
            vec![fx(ColElem::Charge)],
        ),
        item(
            "jet",
            Icon::Track(VisualClass::Tls, false),
            vec![fx(ColElem::Jet)],
        ),
        item(
            "hits",
            Icon::Sphere(VisualClass::Tls, false),
            vec![fx(ColElem::Hits)],
        ),
        item(
            "calo",
            Icon::Bars,
            vec![fx(ColElem::Calorimeter), fx(ColElem::TowerColor)],
        ),
        item("muon", Icon::Ice, vec![fx(ColElem::Muon)]),
        item("trigger", Icon::Badge("TRIG"), vec![fx(ColElem::Trigger)]),
        item("layers", Icon::OrbitRing(false), vec![fx(ColElem::Layers)]),
        item("sampling", Icon::Badge("1:N"), vec![fx(ColElem::Sampling)]),
    ];
    v.extend(class_items());
    v.extend(hud_items());
    v.extend(panel_items());
    v
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn big_packets_fly_straight_small_ones_curl() {
        let big = Helix::new(7, 0, 1500, true);
        let small = Helix::new(7, 0, 60, true);
        // A big packet leaves the tracker before turning far; a small one
        // loops (its circle fits inside the tracker).
        assert!(2.0 * small.radius < R_TRACKER);
        assert!(big.radius > R_TRACKER);
        let end = big.at(big.length);
        assert!(
            Vec2::new(end.x, end.y).length() >= R_TRACKER * 0.98 || end.z.abs() >= HALF_LEN * 0.98
        );
        // Direction decides the side it bends to.
        let a = Helix::new(7, 0, 300, true).at(0.2);
        let b = Helix::new(7, 0, 300, false).at(0.2);
        assert!((a - b).length() > 0.01);
        // Deterministic: same packet, same track.
        assert_eq!(Helix::new(9, 3, 500, false), Helix::new(9, 3, 500, false));
        // Starts in the collision point.
        assert!(small.at(0.0).length() < 1e-6);
    }

    #[test]
    fn legend_covers_every_object_and_effect() {
        let mut all: Vec<Element> = ColElem::ALL
            .iter()
            .map(|&e| Element::Effect(e as u8))
            .collect();
        all.extend(VisualClass::ALL.iter().map(|&c| Element::Class(c)));
        crate::scene::assert_legend(&collider_legend(), &all);
    }
}
