//! Planetarium (SCENES 1.1): this host / our LAN is the star, every remote
//! host is a planet.
//!
//! - Orbit radius = the lowest RTT the probe measured to the host, on a
//!   logarithmic scale (0.1 ms … 1 s). A host without an RTT sample sits on
//!   the dashed outer ring "RTT not measured" – never at a guessed distance.
//! - Planet size = bytes exchanged with the host in the last minute.
//! - Position on the orbit = all bytes ever exchanged: the planet advances
//!   in proportion to the data, an idle host stands still.
//! - Colour = the class with the most bytes in the last minute; encrypted
//!   hosts wear an icy ring.
//! - Moons = flows to the host active in the last 10 s; a moon advances a
//!   fixed angle per packet (its speed is the flow's pps).
//! - Comets = packets between the star and the planet, in the direction of
//!   the traffic (every N-th above the budget, HUD "1:N").
//! - The star's size and brightness = total throughput of the last second.
//! - A new host forms out of a dust ring; a host silent for a minute fades
//!   out. A scanner (many ports in a short time, or an anomaly) leaves its
//!   orbit and flies straight through the system dragging red comets; it
//!   moves only with its probes.
//!
//! Everything is a function of the received events and flow records; the
//! only free motion is interpolation between two real states.

use std::collections::{BTreeMap, VecDeque};

use bitfrost_core::{
    Event, FlowRecord, NameKind, Palette, RttStats, VisualClass, classify, flags, kind,
};
use glam::Vec3;

use crate::camera::OrbitCam;
use crate::gpu::GpuCtx;
use crate::hosts::HostName;
use crate::hud::TextBatch;
use crate::infocard::ms;
use crate::labels;
use crate::labelstyle::{self, LabelCtx, Placer};
use crate::prims::{PrimGpu, Prims, Style};
use crate::renderer::{Draw3d, GpuShared};
use crate::sampling::Sampler;
use crate::scene::{
    CameraHint, Element, Icon, LegendItem, Scene, Section, class_items, hud_items, panel_items,
};
use crate::ui::Ui;

/// Seconds of the volume window (planet size, colour).
/// Longest swept streak of the rogue body (world units, one frame).
pub const STREAK_MAX: f32 = 0.35;
pub const WINDOW_S: usize = 60;
/// Orbit radius of the shortest (0.1 ms) and the longest (1 s) RTT.
pub const R_MIN: f32 = 0.38;
pub const R_MAX: f32 = 1.75;
/// Ring of the hosts without an RTT sample.
pub const R_NONE: f32 = 2.05;
pub const RTT_LO_MS: f32 = 0.1;
pub const RTT_HI_MS: f32 = 1000.0;
/// A full turn of a planet per this many bytes.
pub const BYTES_PER_TURN: f64 = 8e6;
/// Angle a moon advances per packet of its flow.
pub const MOON_RAD_PER_PACKET: f32 = 0.12;
/// A flow is a moon while it had a packet in the last this many seconds.
pub const MOON_ACTIVE_S: f64 = 10.0;
/// Moons drawn per planet at most (the busiest ones).
pub const MOONS_MAX: usize = 12;
/// A flow is forgotten after this long without packets.
pub const FLOW_FORGET_S: f64 = 120.0;
pub const FORM_S: f64 = 1.5;
pub const FADE_S: f64 = 5.0;
pub const COMET_S: f32 = 0.9;
/// Comets per second before sampling.
pub const COMET_BUDGET: f32 = 240.0;
/// Planets drawn at most; beyond, every N-th in address order.
pub const PLANETS_MAX: usize = 200;
/// Scanner: this many distinct ports with a bare SYN within the window.
pub const SCAN_PORTS: usize = 16;
pub const SCAN_WINDOW_S: f64 = 5.0;
/// A scanner stays a rogue body this long after its last probe.
pub const SCAN_HOLD_S: f64 = 10.0;
/// Rogue body: fraction of its path per probe.
pub const ROGUE_STEP: f32 = 0.000_35;
/// Labels for the busiest planets: one per this many px of panel height,
/// within these bounds (about 13 at 720 p, 20 at 1080 p).
pub const LABEL_PX: f32 = 54.0;
pub const LABELS_MIN: usize = 3;
pub const LABELS_MAX: usize = 20;
/// Selected, new and anomalous bodies are labelled on top of the busiest
/// ones, at most this many.
pub const LABELS_EXTRA: usize = 6;
/// A body this young (s) counts as new.
pub const NEW_S: f64 = 10.0;
/// Records (2 × vec4) in the GPU buffer.
pub const PRIM_CAP: usize = 131_072;
const SUN_R: f32 = 0.07;
const MOON_R: f32 = 0.0065;
const COMET_R: f32 = 0.009;
/// Interpolation time constant toward a new real state.
const EASE_S: f64 = 0.2;
const FOV_Y: f32 = 40.0;

/// Objects and effects (legend coverage).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PlanElem {
    Sun,
    Planet,
    Orbit,
    NoRtt,
    Motion,
    Color,
    Ice,
    Moon,
    Comet,
    Formation,
    Fade,
    Scanner,
    Decades,
    Labels,
    Sampling,
}

impl PlanElem {
    pub const ALL: [PlanElem; 15] = [
        PlanElem::Sun,
        PlanElem::Planet,
        PlanElem::Orbit,
        PlanElem::NoRtt,
        PlanElem::Motion,
        PlanElem::Color,
        PlanElem::Ice,
        PlanElem::Moon,
        PlanElem::Comet,
        PlanElem::Formation,
        PlanElem::Fade,
        PlanElem::Scanner,
        PlanElem::Decades,
        PlanElem::Labels,
        PlanElem::Sampling,
    ];
}

/// Orbit radius for an RTT (None: the "not measured" ring).
pub fn orbit_radius(rtt_us: Option<u32>) -> f32 {
    match rtt_us {
        Some(us) => {
            let m = (us as f32 / 1000.0).clamp(RTT_LO_MS, RTT_HI_MS);
            let t = (m.log10() - RTT_LO_MS.log10()) / (RTT_HI_MS.log10() - RTT_LO_MS.log10());
            R_MIN + t * (R_MAX - R_MIN)
        }
        None => R_NONE,
    }
}

/// Planet radius for the bytes of the last minute.
pub fn planet_size(bytes: f64) -> f32 {
    if bytes <= 0.0 {
        0.0
    } else {
        (0.014 + 0.011 * (1.0 + bytes / 1e3).log10() as f32).min(0.085)
    }
}

/// Deterministic hash (identity -> angle, never randomness).
pub fn mix(mut x: u32) -> u32 {
    x ^= x >> 16;
    x = x.wrapping_mul(0x7feb_352d);
    x ^= x >> 15;
    x = x.wrapping_mul(0x846c_a68b);
    x ^ (x >> 16)
}

fn ip_hash(ip: &[u8; 16]) -> u32 {
    ip.chunks(4).fold(0x811c_9dc5u32, |h, c| {
        mix(h ^ u32::from_be_bytes([c[0], c[1], c[2], c[3]]))
    })
}

fn unit(h: u32) -> f32 {
    (h >> 8) as f32 / (1u32 << 24) as f32
}

/// Encrypted classes wear the icy ring.
pub fn icy(vc: VisualClass) -> bool {
    matches!(
        vc,
        VisualClass::Tls | VisualClass::Quic | VisualClass::Vpn | VisualClass::Ssh
    )
}

/// Not a host: multicast, broadcast, unspecified.
fn not_a_host(r: &FlowRecord) -> bool {
    let ip = &r.remote_ip;
    if r.v6 {
        ip[0] == 0xff || ip.iter().all(|&b| b == 0)
    } else {
        ip[0] >= 224 || ip[..4] == [0, 0, 0, 0] || ip[3] == 255
    }
}

fn ease(dt: f64) -> f32 {
    if dt <= 0.0 {
        0.0
    } else {
        (1.0 - (-dt / EASE_S).exp()) as f32
    }
}

/// Move `v` toward `target`; snaps when close, so a still state is exact.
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

#[derive(Clone, Copy, Default)]
struct Bucket {
    sec: i64,
    bytes: f64,
    class: [f32; VisualClass::COUNT],
}

#[derive(Clone, Debug)]
struct Moon {
    pid: u32,
    packets: u64,
    bytes: u64,
    last: f64,
    phase: f32,
    vclass: VisualClass,
    rtt: RttStats,
}

struct Peer {
    hash: u32,
    born: f64,
    last: f64,
    buckets: [Bucket; WINDOW_S],
    total: f64,
    angle: f32,
    radius: f32,
    size: f32,
    /// Volume and colour of the last minute (computed in `tick`).
    volume: f64,
    vclass: VisualClass,
    moons: Vec<Moon>,
    /// RTT of flows already forgotten.
    rtt_gone: RttStats,
    rtt: RttStats,
    rec: FlowRecord,
    probes: VecDeque<(f64, u16)>,
    scanner_until: f64,
    scan_count: u64,
    rogue: f32,
    /// 0..1 on the rogue path, eased (1 = on its orbit).
    orbit_mix: f32,
    pos: Vec3,
    /// Position in the previous frame: a fast body is drawn as a streak
    /// from there, so trails show one line instead of separate copies.
    prev: Vec3,
    pid: u32,
}

struct Comet {
    peer: ([u8; 16], bool),
    born: f64,
    outbound: bool,
    vclass: VisualClass,
    pid: u32,
}

pub struct Planetarium {
    pub cam: OrbitCam,
    peers: BTreeMap<([u8; 16], bool), Peer>,
    comets: VecDeque<Comet>,
    sampler: Sampler,
    budget: f32,
    /// Network bytes per second of the panel (star).
    sun_buckets: [(i64, f64); 2],
    sun_rate: f64,
    sun_level: f32,
    now: f64,
    last_tick: f64,
    /// Length of the last frame step (comet tails cover at least it).
    frame_dt: f64,
    palette: Palette,
    prims: Prims,
    gpu: Option<PrimGpu>,
    /// Planets drawn 1:N (HUD).
    planet_n: usize,
}

/// The label of the centre. Host mode: this host's addresses from the
/// system (or inferred). Mirror mode: there is no this host – the centre is
/// the inferred gateway, or a neutral "observed network" that says no
/// gateway could be inferred.
pub fn centre_label(hosts: &crate::hosts::HostDir, ui: &Ui) -> String {
    if hosts.net.mirror() {
        return match hosts.gateways_text(ui) {
            Some(g) => format!("{} · {g}", ui.t("pl-gateway")),
            None => format!("{} · {}", ui.t("pl-observed"), ui.t("pl-no-gateway")),
        };
    }
    match hosts.this_host_text(ui) {
        Some(a) => format!("{} · {a}", ui.t("pl-sun")),
        None => ui.t("pl-sun"),
    }
}

impl Planetarium {
    /// Sampling budget (per second) of the quality preset; the sampler
    /// starts over when it changes.
    pub fn set_budget(&mut self, per_s: f32) {
        if (per_s - self.budget).abs() > 1e-3 {
            self.budget = per_s;
            self.sampler = Sampler::new(per_s);
        }
    }

    pub fn new(ctx: &GpuCtx, shared: &GpuShared) -> Planetarium {
        let mut p = Planetarium::model(shared.palette.clone());
        p.gpu = Some(PrimGpu::new(ctx, shared, "planetarium", PRIM_CAP));
        p
    }

    /// The simulation without a GPU (tests).
    pub fn model(palette: bitfrost_core::Palette) -> Planetarium {
        Planetarium {
            cam: planetarium_hint().cam(),
            peers: BTreeMap::new(),
            comets: VecDeque::new(),
            sampler: Sampler::new(COMET_BUDGET),
            budget: COMET_BUDGET,
            sun_buckets: [(i64::MIN, 0.0); 2],
            sun_rate: 0.0,
            sun_level: 0.0,
            now: 0.0,
            last_tick: 0.0,
            frame_dt: 0.0,
            palette,
            prims: Prims::new(PRIM_CAP),
            gpu: None,
            planet_n: 1,
        }
    }

    fn rgb(&self, vc: VisualClass) -> [f32; 3] {
        self.palette.color(vc).linear()
    }

    /// One event of the panel; `rec` is the probe's record of its flow.
    pub fn ingest(&mut self, e: &Event, pid: u32, rec: Option<&FlowRecord>, now: f64) {
        if e.is_disk()
            || matches!(
                e.kind,
                kind::WIFI_BEACON | kind::WIFI_DATA | kind::WIFI_MGMT
            )
        {
            return;
        }
        let sec = now.floor() as i64;
        let slot = (sec.rem_euclid(2)) as usize;
        if self.sun_buckets[slot].0 != sec {
            self.sun_buckets[slot] = (sec, 0.0);
        }
        self.sun_buckets[slot].1 += e.bytes() as f64;
        let Some(rec) = rec else { return };
        // An anomaly belongs to whoever caused it: the sender of the marked
        // packet (every detector marks only its culprit's packets). When
        // that is the flow's "local" side (a LAN device scanning another,
        // a new device talking to this host on a flow this host opened),
        // the marked packet goes to the sender's planet (record turned
        // around), never to the bystander at the other end.
        let turned;
        let rec = if e.has(flags::ANOMALY) && e.is_outbound() {
            let mut r = *rec;
            std::mem::swap(&mut r.local_ip, &mut r.remote_ip);
            std::mem::swap(&mut r.local_port, &mut r.remote_port);
            std::mem::swap(&mut r.local_mac, &mut r.remote_mac);
            r.local_initiated = false;
            r.name_len = 0;
            r.name_kind = NameKind::default();
            turned = r;
            &turned
        } else {
            rec
        };
        if not_a_host(rec) {
            return;
        }
        let key = (rec.remote_ip, rec.v6);
        let vc = classify(e);
        let peer = self.peers.entry(key).or_insert_with(|| {
            let hash = ip_hash(&rec.remote_ip);
            Peer {
                hash,
                born: now,
                last: now,
                buckets: [Bucket::default(); WINDOW_S],
                total: 0.0,
                angle: unit(hash) * std::f32::consts::TAU,
                radius: 0.0,
                size: 0.0,
                volume: 0.0,
                vclass: vc,
                moons: Vec::new(),
                rtt_gone: RttStats::default(),
                rtt: RttStats::default(),
                rec: *rec,
                probes: VecDeque::new(),
                scanner_until: f64::NEG_INFINITY,
                scan_count: 0,
                rogue: 0.0,
                orbit_mix: 1.0,
                prev: Vec3::ZERO,
                pos: Vec3::ZERO,
                pid,
            }
        });
        let b = e.bytes() as f64;
        let bk = &mut peer.buckets[sec.rem_euclid(WINDOW_S as i64) as usize];
        if bk.sec != sec {
            *bk = Bucket {
                sec,
                ..Default::default()
            };
        }
        bk.bytes += b;
        bk.class[vc.index()] += b as f32;
        peer.total += b;
        peer.last = now;
        // Keep a record with the server name (SNI) once one was seen.
        if rec.name_kind == NameKind::Sni || peer.rec.name_kind != NameKind::Sni {
            peer.rec = *rec;
        }
        match peer.moons.binary_search_by_key(&pid, |m| m.pid) {
            Ok(i) => {
                let m = &mut peer.moons[i];
                m.packets += 1;
                m.bytes += e.bytes();
                m.last = now;
                m.vclass = vc;
                m.rtt = rec.rtt;
            }
            Err(i) => peer.moons.insert(
                i,
                Moon {
                    pid,
                    packets: 1,
                    bytes: e.bytes(),
                    last: now,
                    phase: unit(mix(pid)) * std::f32::consts::TAU,
                    vclass: vc,
                    rtt: rec.rtt,
                },
            ),
        }
        // Scanner: many ports with a bare SYN sent by the peer, or an
        // anomaly.
        let bare_syn = e.kind == kind::TCP && e.has(flags::SYN) && !e.has(flags::ACK);
        if bare_syn && !rec.local_initiated {
            peer.probes.push_back((now, e.dst_port));
            while peer
                .probes
                .front()
                .is_some_and(|(t, _)| now - t > SCAN_WINDOW_S)
            {
                peer.probes.pop_front();
            }
            if peer.probes.len() >= SCAN_PORTS {
                let mut ports: Vec<u16> = peer.probes.iter().map(|p| p.1).collect();
                ports.sort_unstable();
                ports.dedup();
                if ports.len() >= SCAN_PORTS {
                    peer.scanner_until = now + SCAN_HOLD_S;
                }
            }
        }
        if e.has(flags::ANOMALY) {
            peer.scanner_until = now + SCAN_HOLD_S;
        }
        let scanner = now < peer.scanner_until;
        if scanner && (bare_syn || e.has(flags::ANOMALY)) {
            peer.scan_count += 1;
        }
        if self.sampler.take(now) {
            self.comets.push_back(Comet {
                peer: key,
                born: now,
                outbound: e.is_outbound(),
                vclass: if scanner { VisualClass::Anomaly } else { vc },
                pid,
            });
        }
    }

    /// Advance to `now` (panel simulation time).
    pub fn tick(&mut self, now: f64) {
        let dt = (now - self.last_tick).max(0.0);
        self.last_tick = now;
        self.frame_dt = dt.min(0.5);
        self.now = now;
        self.sampler.idle(now);
        let k = ease(dt);
        let sec = now.floor() as i64;
        // Star: bytes of the last complete second.
        let prev = sec - 1;
        self.sun_rate = self
            .sun_buckets
            .iter()
            .find(|(s, _)| *s == prev)
            .map_or(0.0, |(_, b)| *b);
        let target = (1.0 + self.sun_rate * 8.0).log10() as f32 / 9.0;
        approach(&mut self.sun_level, target.clamp(0.0, 1.0), k, 1e-4);

        for p in self.peers.values_mut() {
            let mut vol = 0.0;
            let mut cls = [0f32; VisualClass::COUNT];
            for b in &p.buckets {
                if b.sec > sec - WINDOW_S as i64 && b.sec <= sec {
                    vol += b.bytes;
                    for (c, v) in cls.iter_mut().zip(&b.class) {
                        *c += v;
                    }
                }
            }
            p.volume = vol;
            if vol > 0.0 {
                let mut best = 0;
                for i in 1..cls.len() {
                    if cls[i] > cls[best] {
                        best = i;
                    }
                }
                p.vclass = VisualClass::from_index(best);
            }
            // Forget idle flows (their RTT stays with the host).
            let (gone, keep): (Vec<Moon>, Vec<Moon>) = std::mem::take(&mut p.moons)
                .into_iter()
                .partition(|m| now - m.last > FLOW_FORGET_S);
            for m in &gone {
                p.rtt_gone.merge(&m.rtt);
            }
            p.moons = keep;
            let mut rtt = p.rtt_gone;
            for m in &p.moons {
                rtt.merge(&m.rtt);
            }
            p.rtt = rtt;
            if let Some(m) = p
                .moons
                .iter()
                .filter(|m| now - m.last <= MOON_ACTIVE_S)
                .max_by_key(|m| (m.bytes, std::cmp::Reverse(m.pid)))
                .or(p.moons.last())
            {
                p.pid = m.pid;
            }
            let r_target = orbit_radius(p.rtt.measured().then_some(p.rtt.min_us));
            if p.radius == 0.0 {
                p.radius = r_target;
            }
            approach(&mut p.radius, r_target, k, 1e-5);
            let a_target = unit(p.hash) * std::f32::consts::TAU
                + (p.total / BYTES_PER_TURN * std::f64::consts::TAU) as f32;
            approach(&mut p.angle, a_target, k, 1e-5);
            approach(&mut p.size, planet_size(vol), k, 1e-5);
            for m in p.moons.iter_mut() {
                let t = unit(mix(m.pid)) * std::f32::consts::TAU
                    + m.packets as f32 * MOON_RAD_PER_PACKET;
                approach(&mut m.phase, t, k, 1e-5);
            }
            let scanner = now < p.scanner_until;
            approach(&mut p.orbit_mix, if scanner { 0.0 } else { 1.0 }, k, 1e-4);
            approach(&mut p.rogue, p.scan_count as f32 * ROGUE_STEP, k, 1e-5);
        }
        // A host silent for a minute fades out, then it is gone.
        self.peers
            .retain(|_, p| !(p.volume <= 0.0 && now - p.last > WINDOW_S as f64 + FADE_S));
        while self
            .comets
            .front()
            .is_some_and(|c| now - c.born > COMET_S as f64)
        {
            self.comets.pop_front();
        }
        let n = self.peers.len();
        self.planet_n = n.div_ceil(PLANETS_MAX).max(1);
    }

    /// Opacity of a peer: formation and fade-out.
    fn alpha(&self, p: &Peer) -> f32 {
        let silent = self.now - p.last - WINDOW_S as f64;
        let fade = if p.volume <= 0.0 && silent > 0.0 {
            (1.0 - silent / FADE_S).clamp(0.0, 1.0)
        } else {
            1.0
        };
        fade as f32
    }

    fn rogue_pos(p: &Peer) -> Vec3 {
        let a = unit(mix(p.hash ^ 0x5ca7)) * std::f32::consts::TAU;
        let start = Vec3::new(a.cos(), 0.12, a.sin()) * R_NONE * 1.15;
        let end = -start + Vec3::new(0.0, -0.24, 0.0) * R_NONE;
        let t = p.rogue.fract();
        start.lerp(end, t)
    }

    /// Where a host's (or a flow's far end's) planet is now, for the kiosk
    /// director camera; None when it is not drawn.
    pub fn locate(&self, s: &crate::kiosk_cam::Subject) -> Option<Vec3> {
        use crate::kiosk_cam::Subject;
        let ip = match s {
            Subject::Host { ip, .. } => (*ip)?,
            Subject::Flow { far, .. } => (*far)?,
        };
        self.drawn()
            .find(|(k, p)| **k == ip && self.alpha(p) > 0.0)
            .map(|(_, p)| p.pos)
            .filter(|p| p.is_finite() && *p != Vec3::ZERO)
    }

    fn drawn(&self) -> impl Iterator<Item = (&([u8; 16], bool), &Peer)> {
        let n = self.planet_n;
        self.peers
            .iter()
            .enumerate()
            .filter(move |(i, _)| i % n == 0)
            .map(|(_, kv)| kv)
    }

    /// Build this frame's primitives and upload them.
    pub fn upload(&mut self, ctx: &GpuCtx) {
        // Positions first (comets and labels need them).
        let positions: Vec<(([u8; 16], bool), Vec3)> = self
            .peers
            .iter()
            .map(|(k, p)| {
                let orbit = Vec3::new(p.angle.cos(), 0.0, p.angle.sin()) * p.radius;
                let pos = if p.orbit_mix >= 1.0 {
                    orbit
                } else {
                    Self::rogue_pos(p).lerp(orbit, p.orbit_mix)
                };
                (*k, pos)
            })
            .collect();
        for (k, pos) in &positions {
            if let Some(p) = self.peers.get_mut(k) {
                // A new body has no previous position: no streak.
                p.prev = if p.pos == Vec3::ZERO { *pos } else { p.pos };
                p.pos = *pos;
            }
        }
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
        let (x, z) = (Vec3::X, Vec3::Z);
        // Static scale: decade rings and the "not measured" ring.
        let axis = [0.35, 0.5, 0.42];
        for ms in [1.0f32, 10.0, 100.0] {
            pr.circle(
                Vec3::ZERO,
                orbit_radius(Some((ms * 1000.0) as u32)),
                x,
                z,
                128,
                false,
                axis,
                0.05,
                0,
            );
        }
        pr.circle(
            Vec3::ZERO,
            R_NONE,
            x,
            z,
            160,
            true,
            [0.9, 0.6, 0.25],
            0.12,
            0,
        );
        // The star.
        let l = self.sun_level;
        pr.disc(
            Vec3::ZERO,
            SUN_R * (1.0 + 0.8 * l),
            [1.0, 0.86, 0.6],
            0.6 + 2.6 * l,
            0,
            Style::Sphere,
        );
        let now = self.now;
        for (_, p) in self.drawn() {
            let a = self.alpha(p);
            if a <= 0.0 {
                continue;
            }
            let rgb = self.rgb(p.vclass);
            let scanner = p.orbit_mix < 1.0;
            if !scanner {
                pr.circle(Vec3::ZERO, p.radius, x, z, 96, false, rgb, 0.035 * a, p.pid);
            }
            let size = p.size.max(0.006);
            let col = if scanner {
                self.rgb(VisualClass::Anomaly)
            } else {
                rgb
            };
            pr.disc(p.pos, size, col, 1.3 * a, p.pid, Style::Sphere);
            if icy(p.vclass) && !scanner {
                pr.disc(
                    p.pos,
                    size * 1.75,
                    [0.7, 0.92, 1.0],
                    0.9 * a,
                    p.pid,
                    Style::Ring,
                );
            }
            if scanner {
                pr.disc(p.pos, size * 2.2, col, 1.2 * a, p.pid, Style::Ring);
                // Swept streak from the last frame's position: with trails
                // on the rogue leaves one continuous line, not copies.
                let from = Prims::streak_start(p.prev, p.pos, STREAK_MAX);
                if from.distance(p.pos) > size * 0.5 {
                    pr.line2(from, 0.6 * a, p.pos, 1.3 * a, col, p.pid);
                }
            }
            // Formation from a dust ring.
            let age = now - p.born;
            if age < FORM_S {
                let f = (age / FORM_S) as f32;
                let rr = size * (1.0 + 5.0 * (1.0 - f));
                for i in 0..12 {
                    let ang = i as f32 / 12.0 * std::f32::consts::TAU + unit(p.hash);
                    let q = p.pos + Vec3::new(ang.cos(), 0.0, ang.sin()) * rr;
                    pr.disc(q, 0.004, rgb, 1.5 * f, p.pid, Style::Dot);
                }
            }
            // Moons: active flows, the busiest first.
            let mut moons: Vec<&Moon> = p
                .moons
                .iter()
                .filter(|m| now - m.last <= MOON_ACTIVE_S)
                .collect();
            moons.sort_by_key(|m| (std::cmp::Reverse(m.bytes), m.pid));
            for (i, m) in moons.iter().take(MOONS_MAX).enumerate() {
                let r = size * 1.9 + 0.014 + i as f32 * 0.009;
                let q = p.pos + Vec3::new(m.phase.cos(), 0.0, m.phase.sin()) * r;
                pr.disc(q, MOON_R, self.rgb(m.vclass), 1.4 * a, m.pid, Style::Dot);
            }
        }
        // Comets between the star and the planet.
        for c in &self.comets {
            let Some(p) = self.peers.get(&c.peer) else {
                continue;
            };
            let t = ((now - c.born) as f32 / COMET_S).clamp(0.0, 1.0);
            let lift = if mix(c.pid) & 1 == 0 { 0.18 } else { -0.18 };
            let mid = p.pos * 0.5 + Vec3::new(0.0, lift * p.pos.length().max(0.3), 0.0);
            let at = |t: f32| {
                let t = if c.outbound { t } else { 1.0 - t };
                let u = 1.0 - t;
                Vec3::ZERO * (u * u) + mid * (2.0 * u * t) + p.pos * (t * t)
            };
            let rgb = self.rgb(c.vclass);
            let fade = 1.0 - t * 0.5;
            // The tail covers at least the last frame's step, so trails
            // and low frame rates show a continuous streak.
            let step = (self.frame_dt as f32 / COMET_S).max(0.08);
            pr.line2(at((t - step).max(0.0)), 0.0, at(t), 1.2 * fade, rgb, c.pid);
            pr.disc(at(t), COMET_R, rgb, 2.0 * fade, c.pid, Style::Dot);
        }
    }

    /// Number of planet labels for a panel `h` px tall.
    pub fn label_count(h: f32) -> usize {
        ((h / LABEL_PX).round() as usize).clamp(LABELS_MIN, LABELS_MAX)
    }

    /// Labels: decade rings, the "not measured" ring, the star, then the
    /// planets – selected, anomalous and new ones first, then the busiest
    /// (top N by the last minute's volume). Each label: name (SNI of a
    /// flow to it, the host's announced name, a DNS answer for its address,
    /// or the vendor of a LAN device's MAC), address (through the privacy level)
    /// and RTT. Greedy placement: a label that cannot be placed next to its
    /// body moves out with a leader line; if nothing is free it is left
    /// out, so the least active labels go first.
    pub fn labels(&self, out: &mut TextBatch, cx: &LabelCtx<'_>) {
        let ui = cx.ui;
        let fs = cx.font_size();
        let mut placer = cx.placer();
        let axis = [0.55, 0.75, 0.62, 0.9];
        let fixed =
            |out: &mut TextBatch, placer: &mut Placer, p: Vec3, t: &str, c, centre: bool| {
                let Some((px, py)) = cx.project(p) else {
                    return;
                };
                let lines = [(t, c)];
                let (bw, bh) = labelstyle::measure(&lines, fs);
                let x = if centre { px - bw * 0.5 } else { px + 3.0 };
                if let Some((x, y)) = placer.place([(x, py - bh * 0.5), (x, py + 2.0)], bw, bh) {
                    labelstyle::draw(out, cx.atlas, x, y, &lines, fs);
                }
            };
        for (us, t) in [(1000u32, "1 ms"), (10_000, "10 ms"), (100_000, "100 ms")] {
            let r = orbit_radius(Some(us));
            fixed(out, &mut placer, Vec3::new(0.0, 0.0, r), t, axis, true);
        }
        let none = ui.t("pl-no-rtt");
        fixed(
            out,
            &mut placer,
            Vec3::new(R_NONE, 0.0, 0.0),
            &none,
            [0.95, 0.7, 0.4, 0.92],
            true,
        );
        let sun = centre_label(cx.hosts, ui);
        fixed(
            out,
            &mut placer,
            Vec3::new(0.0, SUN_R * 2.2, 0.0),
            &sun,
            [1.0, 0.9, 0.7, 0.92],
            true,
        );

        let now = self.now;
        let sel = cx.selected;
        let selected =
            |p: &Peer| sel != 0 && (p.pid == sel || p.moons.iter().any(|m| m.pid == sel));
        let anomalous = |p: &Peer| now < p.scanner_until;
        let new = |p: &Peer| now - p.born < NEW_S && p.volume > 0.0;
        let visible: Vec<&Peer> = self
            .drawn()
            .map(|(_, p)| p)
            .filter(|p| self.alpha(p) > 0.05)
            .collect();
        // Extras: selected, then anomalous, then new (youngest first).
        let mut extra: Vec<&Peer> = visible
            .iter()
            .copied()
            .filter(|p| selected(p) || anomalous(p) || new(p))
            .collect();
        extra.sort_by(|a, b| {
            (selected(b), anomalous(b))
                .cmp(&(selected(a), anomalous(a)))
                .then(b.born.total_cmp(&a.born))
                .then(a.hash.cmp(&b.hash))
        });
        extra.truncate(LABELS_EXTRA);
        let mut top: Vec<&Peer> = visible
            .iter()
            .copied()
            .filter(|p| p.volume > 0.0 && !extra.iter().any(|e| std::ptr::eq(*e, *p)))
            .collect();
        top.sort_by(|a, b| b.volume.total_cmp(&a.volume).then(a.hash.cmp(&b.hash)));
        top.truncate(Self::label_count(cx.h));

        let name_c = [0.93, 1.0, 0.95, 0.96];
        let addr_c = [0.62, 0.82, 0.72, 0.9];
        let rtt_c = [0.55, 0.85, 1.0, 0.92];
        let red = [1.0, 0.55, 0.5, 0.98];
        let gold = [1.0, 0.88, 0.5, 0.98];
        // Bodies to label, with their projected centre and radius; their
        // discs are kept free of every label.
        let bodies: Vec<(&Peer, f32, f32, f32)> = extra
            .into_iter()
            .chain(top)
            .filter_map(|p| {
                let (px, py) = cx.project(p.pos)?;
                let r_px = cx
                    .project(p.pos + Vec3::new(0.0, p.size, 0.0))
                    .map(|(_, y)| (py - y).abs())
                    .unwrap_or(4.0)
                    .max(3.0);
                Some((p, px, py, r_px))
            })
            .collect();
        for &(_, px, py, r) in &bodies {
            placer.reserve([px - r, py - r, 2.0 * r, 2.0 * r]);
        }
        for (p, px, py, r_px) in bodies {
            let mut texts: Vec<(String, [f32; 4])> = Vec::with_capacity(3);
            let head = if anomalous(p) {
                red
            } else if selected(p) {
                gold
            } else {
                name_c
            };
            if !ui.privacy.hides() {
                if let Some(n) = self.name_of(p, cx) {
                    texts.push((n.chars().take(labels::NAME_CHARS + 4).collect(), head));
                }
                let addr_color = if texts.is_empty() { head } else { addr_c };
                texts.push((ui.record_ip(&p.rec).to_string(), addr_color));
            }
            texts.push((
                if p.rtt.measured() {
                    ms(p.rtt.min_us)
                } else {
                    ui.t("pl-rtt-none")
                },
                if texts.is_empty() { head } else { rtt_c },
            ));
            let lines: Vec<labelstyle::Line<'_>> =
                texts.iter().map(|(t, c)| (t.as_str(), *c)).collect();
            let (bw, bh) = labelstyle::measure(&lines, fs);
            let Some((x, y, far)) = placer.around(px, py, bw, bh, r_px + 4.0) else {
                continue;
            };
            if far {
                labelstyle::leader(out, px, py, [x, y, bw, bh]);
            }
            labelstyle::draw(out, cx.atlas, x, y, &lines, fs);
        }
    }

    /// Name for a planet's label, through the privacy level: the server
    /// name (SNI) of a flow to it, else what the host directory knows.
    fn name_of(&self, p: &Peer, cx: &LabelCtx<'_>) -> Option<String> {
        let ui = cx.ui;
        // The user's name of a LAN device comes first.
        let mac = crate::infocard::lan_device(&p.rec)
            .or_else(|| cx.hosts.mac(&p.rec.remote_ip, p.rec.v6));
        if let Some(n) = mac.and_then(|m| ui.device_name(&m)) {
            return Some(n);
        }
        // Only the SNI names the remote side: a DNS name in a record is the
        // query sent to a resolver, a host name was announced by the local
        // side (mDNS, DHCP).
        if p.rec.name_kind == NameKind::Sni {
            return Some(ui.record_name(p.rec.name_kind, p.rec.name()));
        }
        match cx.hosts.name(&p.rec.remote_ip, p.rec.v6)? {
            HostName::Host(h) => Some(ui.record_name(NameKind::Host, &h)),
            HostName::Dns(d) => Some(ui.record_name(NameKind::Dns, &d)),
            HostName::Vendor(v) => Some(v.to_string()),
            HostName::Randomized(m) => Some(ui.render(&bitfrost_core::watch::randomized_note(&m))),
        }
    }

    /// HUD line.
    pub fn status(&self, ui: &Ui) -> String {
        let measured = self.peers.values().filter(|p| p.rtt.measured()).count();
        let bits = self.sun_rate * 8.0;
        let rate = if bits >= 1e6 {
            format!("{:.1} Mbit/s", bits / 1e6)
        } else {
            format!("{:.0} kbit/s", bits / 1e3)
        };
        ui.ta(
            "pl-status",
            &[
                ("planets", (self.peers.len() as u32).into()),
                ("measured", (measured as u32).into()),
                ("n", self.sampler.n().into()),
                ("pn", (self.planet_n as u32).into()),
                ("rate", rate.as_str().into()),
            ],
        )
    }

    /// Sampling ratio for the HUD (comets).
    pub fn sampling(&self) -> u32 {
        self.sampler.n()
    }

    pub fn planets(&self) -> usize {
        self.peers.len()
    }

    /// Addresses of the planets currently shown as anomalous (rogue
    /// bodies; tests).
    pub fn rogues(&self) -> Vec<([u8; 16], bool)> {
        self.peers
            .iter()
            .filter(|(_, p)| self.now.max(self.last_tick) < p.scanner_until)
            .map(|(k, _)| *k)
            .collect()
    }

    /// (orbit radius, has RTT) of every planet (tests).
    pub fn orbits(&self) -> Vec<(f32, bool)> {
        self.peers
            .values()
            .map(|p| {
                (
                    orbit_radius(p.rtt.measured().then_some(p.rtt.min_us)),
                    p.rtt.measured(),
                )
            })
            .collect()
    }
}

impl Draw3d for Planetarium {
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

pub fn planetarium_hint() -> CameraHint {
    CameraHint {
        yaw: 0.0,
        pitch: 0.72,
        dist: 5.2,
        target: Vec3::new(0.0, -0.1, 0.0),
    }
}

impl Scene for Planetarium {
    fn name_key(&self) -> &'static str {
        "scene-planetarium"
    }

    fn legend(&self) -> Vec<LegendItem> {
        planetarium_legend()
    }

    fn camera_hint(&self) -> Option<CameraHint> {
        Some(planetarium_hint())
    }
}

pub fn planetarium_legend() -> Vec<LegendItem> {
    let fx = |e: PlanElem| Element::Effect(e as u8);
    let item = |id: &str, icon, covers: Vec<Element>| LegendItem {
        section: Section::Planetarium,
        title_key: format!("legend-pl-{id}-title"),
        body_key: format!("legend-pl-{id}-body"),
        icon,
        covers,
    };
    let mut v = vec![
        item(
            "sun",
            Icon::Sphere(VisualClass::Plain, true),
            vec![fx(PlanElem::Sun)],
        ),
        item(
            "planet",
            Icon::Sphere(VisualClass::Tls, false),
            vec![fx(PlanElem::Planet), fx(PlanElem::Color)],
        ),
        item(
            "orbit",
            Icon::OrbitRing(false),
            vec![fx(PlanElem::Orbit), fx(PlanElem::Decades)],
        ),
        item("no-rtt", Icon::OrbitRing(true), vec![fx(PlanElem::NoRtt)]),
        item("motion", Icon::OrbitRing(false), vec![fx(PlanElem::Motion)]),
        item("ice", Icon::Ice, vec![fx(PlanElem::Ice)]),
        item(
            "moon",
            Icon::Sphere(VisualClass::Quic, false),
            vec![fx(PlanElem::Moon)],
        ),
        item(
            "comet",
            Icon::Comet(VisualClass::Tls),
            vec![fx(PlanElem::Comet)],
        ),
        item(
            "life",
            Icon::Sphere(VisualClass::Plain, false),
            vec![fx(PlanElem::Formation), fx(PlanElem::Fade)],
        ),
        item(
            "scanner",
            Icon::Comet(VisualClass::Anomaly),
            vec![fx(PlanElem::Scanner)],
        ),
        item("labels", Icon::Labels, vec![fx(PlanElem::Labels)]),
        item("sampling", Icon::Badge("1:N"), vec![fx(PlanElem::Sampling)]),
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
    fn orbit_is_logarithmic_and_unmeasured_is_outside() {
        let r1 = orbit_radius(Some(1_000));
        let r10 = orbit_radius(Some(10_000));
        let r100 = orbit_radius(Some(100_000));
        assert!(
            ((r10 - r1) - (r100 - r10)).abs() < 1e-4,
            "equal steps per decade"
        );
        assert_eq!(orbit_radius(Some(1)), R_MIN);
        assert_eq!(orbit_radius(Some(u32::MAX)), R_MAX);
        assert_eq!(orbit_radius(None), R_NONE);
        const { assert!(R_NONE > R_MAX) };
        // Demo distances are ordered: LAN < CZ < EU < US < Asia.
        let rs: Vec<f32> = [300, 8_000, 25_000, 110_000, 250_000]
            .iter()
            .map(|&u| orbit_radius(Some(u)))
            .collect();
        assert!(rs.windows(2).all(|w| w[0] < w[1]), "{rs:?}");
    }

    #[test]
    fn size_grows_with_volume_and_nothing_is_nothing() {
        assert_eq!(planet_size(0.0), 0.0);
        assert!(planet_size(1e3) < planet_size(1e6));
        assert!(planet_size(1e12) <= 0.085);
    }

    #[test]
    fn legend_covers_every_object_and_effect() {
        let mut all: Vec<Element> = PlanElem::ALL
            .iter()
            .map(|&e| Element::Effect(e as u8))
            .collect();
        all.extend(VisualClass::ALL.iter().map(|&c| Element::Class(c)));
        crate::scene::assert_legend(&planetarium_legend(), &all);
    }
}
