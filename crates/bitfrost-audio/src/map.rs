//! Event -> sound mapping (SPEC 4 table), on the render thread.
//!
//! Two kinds of sound, both bound only to real events (SCENES 0.1):
//!
//! - **Steady flows** (a running stream, a backup, a download) become soft
//!   sustained tones ([`Msg::Drone`]) whose level follows the flow's
//!   throughput – not a stream of fast notes. The strongest [`DRONES`]
//!   flows above [`STEADY_ON`] get one; it fades when the flow falls below
//!   [`STEADY_OFF`].
//! - **Discrete events** (new flow, FIN, RST, DNS and mDNS names, broadcast,
//!   burst) are sparse notes. Every category has a budget of notes per
//!   second; above it the mapper plays deterministically every N-th one
//!   (`bitfrost_core::sampling`) and the HUD shows "sound 1:N".
//!
//! An anomaly gets its own motif (the earcon), never sampled away. Disk
//! operations are summed into one hit per window, throughput goes to the
//! pad ten times a second, and silence is marked by the cricket.

use bitfrost_core::event::{class, flags, kind, l7};
use bitfrost_core::sampling::nice_at_least;
use bitfrost_core::{Event, StrKind, StringEvent};

use bitfrost_core::markup as mk;

use crate::music::{hash_str, mix32};
use crate::{CATEGORIES, Category, DRONES, Hit, Msg, NO_CATEGORY, Scheme, Side, Sound};

/// Packets of one flow within `BURST_WINDOW_NS` that make a burst (trill).
pub const BURST_PKTS: u32 = 24;
pub const BURST_WINDOW_NS: u64 = 30_000_000;
/// Silence after which the cricket chirps (and then every 5 s).
pub const SILENCE_S: f64 = 5.0;
/// Shortest spacing of the disk sounds (seconds).
pub const DISK_HAT_S: f64 = 0.12;
pub const DISK_TOM_S: f64 = 0.5;
pub const DISK_CYMBAL_S: f64 = 3.0;
/// A flow becomes a sustained tone above this throughput (bytes/s, smoothed
/// over ~3 s) and lets it go below `STEADY_OFF`.
pub const STEADY_ON: f32 = 40_000.0;
pub const STEADY_OFF: f32 = 15_000.0;
/// Time constant of the flow throughput estimate (s).
pub const STEADY_TAU_S: f32 = 3.0;
/// Notes per second per category before sampling (1:N) starts.
pub const BUDGET_NEW_FLOW: f32 = 0.8;
pub const BUDGET_FIN: f32 = 0.35;
pub const BUDGET_RST: f32 = 0.25;
pub const BUDGET_NAME: f32 = 0.6;
pub const BUDGET_BCAST: f32 = 0.2;
pub const BUDGET_BURST: f32 = 0.2;
pub const BUDGET_FILE: f32 = 0.1;
/// A flow must carry data for this long before it may become a tone (a
/// page load or a photo is a burst, not a stream).
pub const STEADY_MIN_S: f64 = 5.0;
/// Window over which a category's rate is measured for its 1:N (seconds).
pub const GATE_WINDOW_S: usize = 5;
/// Shortest spacing of two earcons (one motif per anomaly burst).
pub const EARCON_GAP_S: f64 = 2.0;
const BURST_SLOTS: usize = 1024;
const RATE_SLOTS: usize = 512;
const RECENT: usize = 64;

const PAN_IN: f32 = -0.7;
const PAN_OUT: f32 = 0.7;
/// Traffic phase thresholds (Mbit/s, all traffic): up into calm, normal,
/// busy; a phase is left only below 60 % of its threshold.
pub const PHASE_MBPS: [f32; 3] = [0.02, 0.5, 5.0];

#[derive(Clone, Copy, Default)]
struct BurstSlot {
    flow: u32,
    t0: u64,
    count: u32,
    last_trill: u64,
}

/// Throughput of one flow (for the sustained tones).
#[derive(Clone, Copy, Default)]
struct RateSlot {
    flow: u32,
    acc: u64,
    rate: f32,
    first: f64,
    last: f64,
    out: bool,
}

#[derive(Clone, Copy, Default, PartialEq)]
struct DroneSlot {
    flow: u32,
    level: f32,
    sent: f32,
    sent_at: f64,
}

/// Deterministic sampling of one category of notes: every N-th event, N
/// from the rate over the last few seconds so that about `budget` notes per
/// second remain (SCENES 0.1/5; the HUD shows "sound 1:N").
#[derive(Clone, Debug)]
pub struct NoteGate {
    budget: f32,
    buckets: [(i64, u32); GATE_WINDOW_S],
    n: u32,
    k: u32,
    sec: i64,
}

impl NoteGate {
    pub fn new(budget: f32) -> NoteGate {
        NoteGate {
            budget: budget.max(0.01),
            buckets: [(i64::MIN, 0); GATE_WINDOW_S],
            n: 1,
            k: 0,
            sec: i64::MIN,
        }
    }

    pub fn n(&self) -> u32 {
        self.n
    }

    fn count(&self, sec: i64) -> u32 {
        self.buckets
            .iter()
            .filter(|(s, _)| *s > sec - GATE_WINDOW_S as i64 && *s <= sec)
            .map(|b| b.1)
            .sum()
    }

    fn update(&mut self, now: f64) {
        let sec = now.floor() as i64;
        if sec != self.sec {
            self.sec = sec;
            let rate = self.count(sec) as f32 / GATE_WINDOW_S as f32;
            // The counter keeps running across changes of N, so a change
            // never lets an extra note through.
            self.n = nice_at_least(rate / self.budget).max(1);
        }
    }

    /// One candidate note at `now`; true = play it.
    pub fn take(&mut self, now: f64) -> bool {
        self.update(now);
        let sec = now.floor() as i64;
        let slot = sec.rem_euclid(GATE_WINDOW_S as i64) as usize;
        if self.buckets[slot].0 != sec {
            self.buckets[slot] = (sec, 0);
        }
        self.buckets[slot].1 += 1;
        self.k = self.k.wrapping_add(1);
        self.k.is_multiple_of(self.n)
    }

    /// Once per frame: the ratio relaxes as the rate falls.
    pub fn idle(&mut self, now: f64) {
        self.update(now);
    }
}

/// Per-category gates of the discrete notes.
struct Gates {
    new_flow: NoteGate,
    fin: NoteGate,
    rst: NoteGate,
    name: NoteGate,
    bcast: NoteGate,
    burst: NoteGate,
    file: NoteGate,
}

impl Gates {
    fn new() -> Gates {
        Gates {
            new_flow: NoteGate::new(BUDGET_NEW_FLOW),
            fin: NoteGate::new(BUDGET_FIN),
            rst: NoteGate::new(BUDGET_RST),
            name: NoteGate::new(BUDGET_NAME),
            bcast: NoteGate::new(BUDGET_BCAST),
            burst: NoteGate::new(BUDGET_BURST),
            file: NoteGate::new(BUDGET_FILE),
        }
    }

    fn all(&mut self) -> [&mut NoteGate; 7] {
        [
            &mut self.new_flow,
            &mut self.fin,
            &mut self.rst,
            &mut self.name,
            &mut self.bcast,
            &mut self.burst,
            &mut self.file,
        ]
    }
}

pub struct Mapper {
    burst: Box<[BurstSlot]>,
    rates: Box<[RateSlot]>,
    drones: [DroneSlot; DRONES],
    gates: Gates,
    recent_fin: [u32; RECENT],
    fin_pos: usize,
    recent_name: [(u32, f64); 16],
    name_pos: usize,
    enc_bytes: u64,
    plain_bytes: u64,
    cat_bytes: [u64; CATEGORIES],
    cat_rate: [f32; CATEGORIES],
    dominant: u8,
    last_level: f64,
    last_rates: f64,
    enc_mbps: f32,
    plain_mbps: f32,
    total_bytes: u64,
    total_mbps: f32,
    phase: u8,
    second: u8,
    scheme: Scheme,
    last_activity: Option<f64>,
    last_cricket: f64,
    last_earcon: f64,
    last_hat: f64,
    last_tom: f64,
    last_cymbal: f64,
    disk_r: u32,
    disk_w: u32,
    flush: bool,
    /// Messages produced (statistics).
    pub sent: u64,
    /// Discrete notes passed / sampled away (statistics, tests).
    pub notes: u64,
    pub sampled_out: u64,
}

impl Default for Mapper {
    fn default() -> Self {
        Mapper::new()
    }
}

/// Stereo position of an event: from the far side of its flow (LAN left,
/// Internet right, multicast / broadcast centre), from the direction when
/// the side is unknown.
fn pan(e: &Event, side: Side) -> f32 {
    let side = if e.has(flags::BCAST) || e.kind == kind::ARP {
        Side::Multicast
    } else {
        side
    };
    side.pan(e.is_outbound())
}

fn category(e: &Event) -> Option<Category> {
    if e.is_disk() {
        return Some(Category::Disk);
    }
    match e.l7 {
        l7::WIREGUARD | l7::IPSEC | l7::OPENVPN | l7::SSH => return Some(Category::Tunnel),
        l7::TLS | l7::QUIC | l7::DOT => return Some(Category::Web),
        _ => {}
    }
    match e.class {
        class::ENCRYPTED => Some(Category::Web),
        class::PLAIN_TEXT | class::PLAIN_BINARY => Some(Category::Plain),
        class::MEDIA | class::COMPRESSED => Some(Category::Media),
        _ => None,
    }
}

fn encrypted(e: &Event) -> bool {
    e.class == class::ENCRYPTED
        || matches!(
            e.l7,
            l7::TLS | l7::QUIC | l7::SSH | l7::WIREGUARD | l7::IPSEC | l7::OPENVPN | l7::DOT
        )
}

/// Level of a sustained tone for a throughput (bytes/s): logarithmic,
/// 15 kB/s -> ~0.1, 1 MB/s -> ~0.7, 10 MB/s and more -> 1.
pub fn drone_level(rate: f32) -> f32 {
    if rate <= 0.0 {
        return 0.0;
    }
    ((rate.log10() - 4.0) / 3.0).clamp(0.0, 1.0) * 0.9 + 0.1
}

impl Mapper {
    pub fn new() -> Mapper {
        Mapper {
            burst: vec![BurstSlot::default(); BURST_SLOTS].into_boxed_slice(),
            rates: vec![RateSlot::default(); RATE_SLOTS].into_boxed_slice(),
            drones: [DroneSlot::default(); DRONES],
            gates: Gates::new(),
            recent_fin: [0; RECENT],
            fin_pos: 0,
            recent_name: [(0, f64::NEG_INFINITY); 16],
            name_pos: 0,
            enc_bytes: 0,
            plain_bytes: 0,
            cat_bytes: [0; CATEGORIES],
            cat_rate: [0.0; CATEGORIES],
            dominant: NO_CATEGORY,
            last_level: 0.0,
            last_rates: 0.0,
            enc_mbps: 0.0,
            plain_mbps: 0.0,
            total_bytes: 0,
            total_mbps: 0.0,
            phase: 0,
            second: NO_CATEGORY,
            scheme: Scheme::Ambient,
            last_activity: None,
            last_cricket: f64::NEG_INFINITY,
            last_earcon: f64::NEG_INFINITY,
            last_hat: f64::NEG_INFINITY,
            last_tom: f64::NEG_INFINITY,
            last_cymbal: f64::NEG_INFINITY,
            disk_r: 0,
            disk_w: 0,
            flush: false,
            sent: 0,
            notes: 0,
            sampled_out: 0,
        }
    }

    /// Sound scheme: which hits are sent at all.
    pub fn set_scheme(&mut self, s: Scheme) {
        self.scheme = s;
    }

    pub fn scheme(&self) -> Scheme {
        self.scheme
    }

    /// Traffic phase (0 idle .. 3 busy) and the second category (tests).
    pub fn phase(&self) -> (u8, u8, u8) {
        (self.phase, self.dominant, self.second)
    }

    fn emit(&mut self, out: &mut dyn FnMut(Msg), sound: Sound, key: u32, pan: f32, gain: f32) {
        if !self.scheme.plays(sound) {
            return;
        }
        self.sent += 1;
        out(Msg::Hit(Hit {
            sound,
            key,
            pan,
            gain,
        }));
    }

    /// A discrete note through its category's sampler.
    #[allow(clippy::too_many_arguments)]
    fn note(
        &mut self,
        out: &mut dyn FnMut(Msg),
        gate: fn(&mut Gates) -> &mut NoteGate,
        now: f64,
        sound: Sound,
        key: u32,
        pan: f32,
        gain: f32,
    ) {
        if gate(&mut self.gates).take(now) {
            self.notes += 1;
            self.emit(out, sound, key, pan, gain);
        } else {
            self.sampled_out += 1;
        }
    }

    /// Current sound sampling 1:N (the strictest category; 1 = every note).
    pub fn sampling(&self) -> u32 {
        let g = &self.gates;
        [
            &g.new_flow,
            &g.fin,
            &g.rst,
            &g.name,
            &g.bcast,
            &g.burst,
            &g.file,
        ]
        .iter()
        .map(|s| s.n())
        .max()
        .unwrap_or(1)
    }

    /// Flows sounding as sustained tones now.
    pub fn drones(&self) -> usize {
        self.drones.iter().filter(|d| d.flow != 0).count()
    }

    fn is_drone(&self, flow: u32) -> bool {
        flow != 0 && self.drones.iter().any(|d| d.flow == flow)
    }

    fn count_rate(&mut self, e: &Event, now: f64) {
        let s = &mut self.rates[(mix32(e.flow_id) as usize) & (RATE_SLOTS - 1)];
        if s.flow != e.flow_id {
            // A slot belongs to a flow until it goes quiet.
            if s.rate > STEADY_OFF && now - s.last < 3.0 {
                return;
            }
            *s = RateSlot {
                flow: e.flow_id,
                first: now,
                ..Default::default()
            };
        }
        s.acc += e.bytes();
        s.last = now;
        s.out = e.is_outbound();
    }

    /// One packet / disk operation.
    pub fn event(&mut self, e: &Event, now: f64, side: Side, out: &mut dyn FnMut(Msg)) {
        self.last_activity = Some(now);
        if !e.is_disk() {
            self.total_bytes += e.bytes();
        }
        if let Some(c) = category(e) {
            self.cat_bytes[c as usize] += e.bytes();
        }
        match e.kind {
            kind::DISK_R => {
                self.disk_r += 1;
                return;
            }
            kind::DISK_W => {
                self.disk_w += 1;
                return;
            }
            kind::DISK_FLUSH => {
                self.flush = true;
                return;
            }
            kind::WIFI_BEACON | kind::WIFI_MGMT => return,
            _ => {}
        }
        if e.has(flags::ANOMALY) && now - self.last_earcon > EARCON_GAP_S {
            self.last_earcon = now;
            self.emit(out, Sound::Earcon, e.flow_id, pan(e, side), 0.9);
        }
        if e.kind == kind::ARP || e.has(flags::BCAST) {
            self.note(
                out,
                |g| &mut g.bcast,
                now,
                Sound::Splash,
                e.flow_id,
                pan(e, side),
                0.6,
            );
            return;
        }
        if encrypted(e) {
            self.enc_bytes += e.bytes();
        } else if matches!(e.class, class::PLAIN_TEXT | class::PLAIN_BINARY) {
            self.plain_bytes += e.bytes();
        }
        if matches!(e.kind, kind::TCP | kind::UDP) && e.flow_id != 0 {
            self.count_rate(e, now);
        }
        // The service port is almost always the lower one.
        let port = e.src_port.min(e.dst_port) as u32;
        if e.kind == kind::TCP {
            if e.has(flags::SYN) && !e.has(flags::ACK) {
                self.note(
                    out,
                    |g| &mut g.new_flow,
                    now,
                    Sound::Pluck,
                    port,
                    pan(e, side),
                    0.7,
                );
            }
            if e.has(flags::FIN) && !self.recent_fin.contains(&e.flow_id) {
                self.recent_fin[self.fin_pos] = e.flow_id;
                self.fin_pos = (self.fin_pos + 1) % RECENT;
                self.note(
                    out,
                    |g| &mut g.fin,
                    now,
                    Sound::Fin,
                    port,
                    pan(e, side),
                    0.7,
                );
            }
            if e.has(flags::RST) {
                self.note(
                    out,
                    |g| &mut g.rst,
                    now,
                    Sound::Rst,
                    port,
                    pan(e, side),
                    0.75,
                );
            }
        }
        if matches!(e.kind, kind::TCP | kind::UDP) && !self.is_drone(e.flow_id) {
            self.burst(e, now, side, out);
        }
    }

    fn burst(&mut self, e: &Event, now: f64, side: Side, out: &mut dyn FnMut(Msg)) {
        let t = e.ts_ns;
        let s = &mut self.burst[(e.flow_id as usize) & (BURST_SLOTS - 1)];
        if s.flow != e.flow_id || t.wrapping_sub(s.t0) > BURST_WINDOW_NS {
            let last = if s.flow == e.flow_id { s.last_trill } else { 0 };
            *s = BurstSlot {
                flow: e.flow_id,
                t0: t,
                count: 1,
                last_trill: last,
            };
            return;
        }
        s.count += 1;
        // One trill per flow per two seconds; the sampler thins the rest.
        if s.count == BURST_PKTS + 1
            && (s.last_trill == 0 || t.wrapping_sub(s.last_trill) > 2_000_000_000)
        {
            s.last_trill = t;
            self.note(
                out,
                |g| &mut g.burst,
                now,
                Sound::Trill,
                e.flow_id,
                pan(e, side),
                0.6,
            );
        }
    }

    /// One ticker string (DNS, mDNS, files, anomalies).
    pub fn string(&mut self, s: &StringEvent, now: f64, out: &mut dyn FnMut(Msg)) {
        match s.kind {
            StrKind::Dns | StrKind::Device => {
                let name = s.text.split([' ', '›']).next().unwrap_or("");
                let key = hash_str(name);
                // The same name again within a second is the same note.
                if self
                    .recent_name
                    .iter()
                    .any(|&(k, t)| k == key && now - t < 1.0)
                {
                    return;
                }
                self.recent_name[self.name_pos] = (key, now);
                self.name_pos = (self.name_pos + 1) % self.recent_name.len();
                self.note(out, |g| &mut g.name, now, Sound::Bell, key, 0.0, 0.6);
            }
            StrKind::File => {
                let (sound, pan) = if mk::has_word(&s.text, "to-us") {
                    (Sound::FileIn, PAN_IN)
                } else if mk::has_word(&s.text, "from-us") {
                    (Sound::FileOut, PAN_OUT)
                } else {
                    return;
                };
                self.note(
                    out,
                    |g| &mut g.file,
                    now,
                    sound,
                    hash_str(&s.text),
                    pan * 0.6,
                    0.8,
                );
            }
            // The earcon sounds for a new warning or alert (SPEC 2.7: an
            // info stays in the anomaly box, an update is no new event).
            StrKind::Anomaly
                if now - self.last_earcon > EARCON_GAP_S
                    && bitfrost_core::watch::peek(&s.text).is_none_or(|(sev, new)| {
                        new && sev >= bitfrost_core::watch::Severity::Warn
                    }) =>
            {
                self.last_earcon = now;
                self.emit(out, Sound::Earcon, hash_str(&s.text), 0.0, 0.9);
            }
            // A notice (a device came back): the soft chime, never the
            // alarm.
            StrKind::Anomaly
                if bitfrost_core::watch::peek(&s.text).is_some_and(|(sev, new)| {
                    new && sev == bitfrost_core::watch::Severity::Notice
                }) =>
            {
                self.emit(out, Sound::Chime, hash_str(&s.text), 0.0, 0.7);
            }
            _ => {}
        }
    }

    /// Throughput of the flows (every 0.1 s) and the sustained tones.
    fn steady(&mut self, now: f64, out: &mut dyn FnMut(Msg)) {
        let dt = (now - self.last_rates) as f32;
        if dt < 0.1 {
            return;
        }
        self.last_rates = now;
        let a = (dt / STEADY_TAU_S).min(1.0);
        let mut best: [(f32, u32); DRONES] = [(0.0, 0); DRONES];
        for s in self.rates.iter_mut() {
            if s.flow == 0 {
                continue;
            }
            let r = s.acc as f32 / dt.max(1e-3);
            s.acc = 0;
            s.rate += (r - s.rate) * a;
            if s.rate < 1.0 && now - s.last > 10.0 {
                *s = RateSlot::default();
                continue;
            }
            if s.rate >= STEADY_ON && s.last - s.first >= STEADY_MIN_S && now - s.last < 1.0 {
                // Keep the strongest few (ties: lower flow id).
                let c = (s.rate, s.flow);
                if let Some(i) = best
                    .iter()
                    .position(|b| b.1 == 0 || c.0 > b.0 || (c.0 == b.0 && c.1 < b.1))
                {
                    best[i..].rotate_right(1);
                    best[i] = c;
                }
            }
        }
        let rate_of = |rates: &[RateSlot], flow: u32| {
            let s = &rates[(mix32(flow) as usize) & (RATE_SLOTS - 1)];
            if s.flow == flow { s.rate } else { 0.0 }
        };
        // Tones that keep their flow; freed ones fade out.
        for d in self.drones.iter_mut() {
            if d.flow == 0 {
                continue;
            }
            let r = rate_of(&self.rates, d.flow);
            if r < STEADY_OFF {
                d.flow = 0;
                d.level = 0.0;
            } else {
                d.level = drone_level(r);
            }
        }
        for (r, flow) in best {
            if flow == 0 || self.drones.iter().any(|d| d.flow == flow) {
                continue;
            }
            if let Some(d) = self
                .drones
                .iter_mut()
                .find(|d| d.flow == 0 && d.sent == 0.0)
            {
                d.flow = flow;
                d.level = drone_level(r);
            }
        }
        for i in 0..DRONES {
            let d = self.drones[i];
            let changed = (d.level - d.sent).abs() > 0.03 || (d.level == 0.0 && d.sent != 0.0);
            if changed || (d.flow != 0 && now - d.sent_at > 1.0) {
                self.drones[i].sent = d.level;
                self.drones[i].sent_at = now;
                self.sent += 1;
                out(Msg::Drone {
                    slot: i as u8,
                    key: mix32(d.flow),
                    level: d.level,
                });
            }
        }
    }

    /// End of a frame: disk hits, throughput, sustained tones, the cricket.
    pub fn tick(&mut self, now: f64, out: &mut dyn FnMut(Msg)) {
        // Disk operations are summed: at most a hi-hat per sixteenth-ish,
        // a tom per half second and a cymbal per three seconds, louder with
        // more operations. Counts keep accumulating while waiting.
        let level = |n: u32| (0.35 + 0.1 * (n as f32).log2()).min(1.0);
        if self.disk_r > 0 && now - self.last_hat >= DISK_HAT_S {
            let g = level(self.disk_r);
            self.last_hat = now;
            self.disk_r = 0;
            self.emit(out, Sound::HiHat, 0, -0.3, g);
        }
        if self.disk_w > 0 && now - self.last_tom >= DISK_TOM_S {
            let g = level(self.disk_w);
            self.last_tom = now;
            self.disk_w = 0;
            self.emit(out, Sound::Tom, 0, 0.3, g);
        }
        if self.flush && now - self.last_cymbal >= DISK_CYMBAL_S {
            self.last_cymbal = now;
            self.flush = false;
            self.emit(out, Sound::Cymbal, 0, 0.0, 0.7);
        }
        for g in self.gates.all() {
            g.idle(now);
        }
        self.steady(now, out);

        let dt = now - self.last_level;
        if dt >= 0.1 {
            let mbps = |b: u64| (b as f64 * 8.0 / dt / 1e6) as f32;
            let a = (dt / 0.5).min(1.0) as f32;
            self.enc_mbps += (mbps(self.enc_bytes) - self.enc_mbps) * a;
            self.plain_mbps += (mbps(self.plain_bytes) - self.plain_mbps) * a;
            self.total_mbps += (mbps(self.total_bytes) - self.total_mbps) * a;
            self.enc_bytes = 0;
            self.plain_bytes = 0;
            self.total_bytes = 0;
            // Traffic phase with hysteresis.
            let t = self.total_mbps;
            let mut ph = self.phase as usize;
            while ph < 3 && t >= PHASE_MBPS[ph] {
                ph += 1;
            }
            while ph > 0 && t < PHASE_MBPS[ph - 1] * 0.6 {
                ph -= 1;
            }
            self.phase = ph as u8;
            // Dominant category over ~2 s, with hysteresis: a new one must
            // carry clearly more (30 %) than the current one; idle keeps it.
            let a2 = (dt / 2.0).min(1.0) as f32;
            for (r, b) in self.cat_rate.iter_mut().zip(self.cat_bytes.iter_mut()) {
                *r += (mbps(*b) - *r) * a2;
                *b = 0;
            }
            let (best, &rate) = self
                .cat_rate
                .iter()
                .enumerate()
                .max_by(|a, b| a.1.total_cmp(b.1).then(b.0.cmp(&a.0)))
                .unwrap_or((0, &0.0));
            if rate > 0.001 {
                let cur = (self.dominant as usize) < CATEGORIES;
                if !cur
                    || (best as u8 != self.dominant
                        && rate > 1.3 * self.cat_rate[self.dominant as usize])
                {
                    self.dominant = best as u8;
                }
            }
            // The second category colours the chord when it carries at
            // least a quarter of the dominant one's bytes.
            self.second = NO_CATEGORY;
            if (self.dominant as usize) < CATEGORIES {
                let d = self.cat_rate[self.dominant as usize];
                let sec = self
                    .cat_rate
                    .iter()
                    .enumerate()
                    .filter(|(i, _)| *i != self.dominant as usize)
                    .max_by(|a, b| a.1.total_cmp(b.1).then(b.0.cmp(&a.0)));
                if let Some((i, &r)) = sec
                    && r > 0.001
                    && r >= 0.25 * d
                {
                    self.second = i as u8;
                }
            }
            self.last_level = now;
            self.sent += 1;
            out(Msg::Level {
                total_mbps: self.total_mbps,
                plain_mbps: self.plain_mbps,
                dominant: self.dominant,
                second: self.second,
                phase: self.phase,
            });
        }

        let last = *self.last_activity.get_or_insert(now);
        if now - last > SILENCE_S
            && now - self.last_cricket > SILENCE_S
            && self.scheme.plays(Sound::Cricket)
        {
            self.last_cricket = now;
            // Always the same chirp: it means "nothing happens".
            self.emit(out, Sound::Cricket, 0, 0.0, 0.8);
        }
    }

    /// Current throughput estimate (Mbit/s): encrypted, plaintext.
    pub fn levels(&self) -> (f32, f32) {
        (self.enc_mbps, self.plain_mbps)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bitfrost_core::VisualClass;

    fn tcp(fl: u8, flow: u32, ts: u64) -> Event {
        Event {
            ts_ns: ts,
            flow_id: flow,
            len: 1400,
            src_port: 51_000,
            dst_port: 443,
            kind: kind::TCP,
            l7: l7::TLS,
            class: class::ENCRYPTED,
            flags: fl,
            ..Default::default()
        }
    }

    fn collect(f: impl FnOnce(&mut Mapper, &mut dyn FnMut(Msg))) -> Vec<Msg> {
        let mut m = Mapper::new();
        let mut v = Vec::new();
        f(&mut m, &mut |x| v.push(x));
        v
    }

    fn sounds(v: &[Msg]) -> Vec<(Sound, f32)> {
        v.iter()
            .filter_map(|m| match m {
                Msg::Hit(h) => Some((h.sound, h.pan)),
                _ => None,
            })
            .collect()
    }

    #[test]
    fn stereo_follows_the_origin() {
        let pans = |side: Side| {
            let mut m = Mapper::new();
            let mut v = Vec::new();
            m.event(&tcp(flags::SYN | flags::OUT, 1, 0), 0.0, side, &mut |x| {
                v.push(x)
            });
            m.event(&tcp(flags::SYN, 2, 1), 0.5, side, &mut |x| v.push(x));
            v.into_iter()
                .filter_map(|x| match x {
                    Msg::Hit(h) => Some(h.pan),
                    _ => None,
                })
                .collect::<Vec<f32>>()
        };
        assert!(pans(Side::Lan).iter().all(|&p| p < -0.5));
        assert!(pans(Side::Internet).iter().all(|&p| p > 0.5));
        assert!(pans(Side::Multicast).iter().all(|&p| p == 0.0));
        // Unknown: the direction, near the centre.
        let u = pans(Side::Unknown);
        assert!(u[0] > 0.0 && u[0] < 0.5 && u[1] < 0.0, "{u:?}");
        // Broadcast is always the centre.
        let mut m = Mapper::new();
        let mut v = Vec::new();
        let mut b = tcp(0, 3, 0);
        b.flags = flags::BCAST;
        b.kind = kind::UDP;
        m.event(&b, 0.0, Side::Lan, &mut |x| v.push(x));
        assert!(v.iter().any(|x| matches!(x, Msg::Hit(h) if h.pan == 0.0)));
    }

    #[test]
    fn phase_rises_with_throughput_and_falls_with_hysteresis() {
        let mut m = Mapper::new();
        let mut sink = |_: Msg| {};
        let mut t = 0.0;
        let mut feed = |m: &mut Mapper, pkts: u32, secs: f64, t: &mut f64| {
            let n = (secs * 10.0) as u32;
            for _ in 0..n {
                for k in 0..pkts {
                    m.event(
                        &tcp(flags::ACK, 1 + k % 4, 0),
                        *t,
                        Side::Internet,
                        &mut sink,
                    );
                }
                *t += 0.1;
                m.tick(*t, &mut sink);
            }
        };
        // ~1 Mbit/s: normal.
        feed(&mut m, 9, 5.0, &mut t);
        assert_eq!(m.phase().0, 2);
        // ~10 Mbit/s: busy.
        feed(&mut m, 90, 5.0, &mut t);
        assert_eq!(m.phase().0, 3);
        // Slightly below the busy threshold: stays busy (hysteresis).
        feed(&mut m, 40, 5.0, &mut t);
        assert_eq!(m.phase().0, 3);
        // Silence: back to idle.
        feed(&mut m, 0, 6.0, &mut t);
        assert_eq!(m.phase().0, 0);
    }

    #[test]
    fn schemes_filter_the_hits() {
        let mut m = Mapper::new();
        m.set_scheme(Scheme::Minimal);
        let mut v = Vec::new();
        m.event(
            &tcp(flags::SYN | flags::OUT, 1, 0),
            0.0,
            Side::Lan,
            &mut |x| v.push(x),
        );
        let mut a = tcp(flags::ACK, 2, 1);
        a.flags |= flags::ANOMALY;
        m.event(&a, 3.0, Side::Lan, &mut |x| v.push(x));
        let s: Vec<Sound> = sounds(&v).into_iter().map(|x| x.0).collect();
        assert_eq!(s, [Sound::Earcon]);
        m.set_scheme(Scheme::Off);
        v.clear();
        m.event(&a, 9.0, Side::Lan, &mut |x| v.push(x));
        assert!(sounds(&v).is_empty());
    }

    #[test]
    fn tcp_lifecycle_sounds_with_direction() {
        let v = collect(|m, out| {
            m.event(&tcp(flags::SYN | flags::OUT, 1, 0), 0.0, Side::Unknown, out);
            m.event(&tcp(flags::SYN | flags::ACK, 1, 1), 0.0, Side::Unknown, out);
            m.event(&tcp(flags::FIN | flags::ACK, 1, 2), 0.0, Side::Unknown, out);
            m.event(
                &tcp(flags::FIN | flags::ACK | flags::OUT, 1, 3),
                0.0,
                Side::Unknown,
                out,
            );
            m.event(&tcp(flags::RST, 2, 4), 0.0, Side::Unknown, out);
        });
        assert_eq!(
            sounds(&v),
            [
                (Sound::Pluck, Side::Unknown.pan(true)),
                (Sound::Fin, Side::Unknown.pan(false)),
                (Sound::Rst, Side::Unknown.pan(false))
            ]
        );
        // SYN and FIN of the same port share the pitch key.
        let keys: Vec<u32> = v
            .iter()
            .filter_map(|m| {
                if let Msg::Hit(h) = m {
                    Some(h.key)
                } else {
                    None
                }
            })
            .collect();
        assert_eq!(keys[0], keys[1]);
    }

    #[test]
    fn burst_makes_one_trill() {
        let v = collect(|m, out| {
            for i in 0..200u64 {
                m.event(&tcp(flags::ACK, 9, i * 100_000), 0.0, Side::Unknown, out);
            }
        });
        assert_eq!(sounds(&v), [(Sound::Trill, Side::Unknown.pan(false))]);
        let slow = collect(|m, out| {
            for i in 0..200u64 {
                m.event(&tcp(flags::ACK, 9, i * 5_000_000), 0.0, Side::Unknown, out);
            }
        });
        assert!(sounds(&slow).is_empty());
    }

    #[test]
    fn disk_throughput_and_silence() {
        let v = collect(|m, out| {
            for k in [kind::DISK_R, kind::DISK_R, kind::DISK_W, kind::DISK_FLUSH] {
                let e = Event {
                    kind: k,
                    len: 8,
                    ..Default::default()
                };
                m.event(&e, 0.0, Side::Unknown, out);
            }
            for i in 0..100 {
                m.event(
                    &tcp(flags::ACK, 3, i * 50_000_000),
                    0.05 * i as f64,
                    Side::Unknown,
                    out,
                );
            }
            m.tick(5.0, out);
            m.tick(5.05, out);
            m.tick(11.0, out);
            m.tick(12.0, out);
            m.tick(17.0, out);
        });
        let s: Vec<Sound> = sounds(&v).into_iter().map(|x| x.0).collect();
        assert_eq!(
            s,
            [
                Sound::HiHat,
                Sound::Tom,
                Sound::Cymbal,
                Sound::Cricket,
                Sound::Cricket
            ]
        );
        let Some(Msg::Level { total_mbps, .. }) = v.iter().find(|m| matches!(m, Msg::Level { .. }))
        else {
            panic!("no level")
        };
        assert!(*total_mbps > 0.1, "{total_mbps}");
    }

    #[test]
    fn strings_bells_files_anomalies() {
        let st = |kind, text: &str| StringEvent {
            ts_ns: 0,
            flow_id: 0,
            source_id: 0,
            kind,
            vclass: VisualClass::Plain,
            text: text.into(),
        };
        let v = collect(|m, out| {
            m.string(&st(StrKind::Dns, "github.com A 140.82.121.4"), 0.0, out);
            m.string(&st(StrKind::Dns, "github.com A 140.82.121.4"), 0.1, out);
            m.string(&st(StrKind::Device, "Printer (ipp)"), 0.1, out);
            m.string(
                &st(
                    StrKind::File,
                    &bitfrost_core::app::file_line_path(true, "192.168.1.5", "\\\\nas\\a.pdf"),
                ),
                0.1,
                out,
            );
            m.string(
                &st(
                    StrKind::File,
                    &bitfrost_core::app::file_line_path(false, "192.168.1.5", "/b.txt"),
                ),
                0.1,
                out,
            );
            m.string(&st(StrKind::File, "SMB encrypted · 192.168.1.5"), 0.1, out);
            m.string(&st(StrKind::Anomaly, "scan"), 0.1, out);
            m.string(&st(StrKind::Anomaly, "scan"), 0.2, out);
        });
        let s: Vec<Sound> = sounds(&v).into_iter().map(|x| x.0).collect();
        assert_eq!(
            s,
            [
                Sound::Bell,
                Sound::Bell,
                Sound::FileIn,
                Sound::FileOut,
                Sound::Earcon
            ]
        );
    }
}
