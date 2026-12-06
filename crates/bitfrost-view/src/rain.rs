//! Rain scene logic (SPEC 3.3/1): a column is a flow, not a packet. Glyphs
//! are the real payload sample bytes mapped to ASCII (readable text), hex
//! (binary structure) or mirrored katakana (encrypted / high entropy). Fall
//! speed follows the flow's throughput. Decoded strings fall as readable
//! text. Packet shapes (SPEC 3.2) fly between the columns.
//!
//! Truthfulness (SCENES 0.1): nothing here is random. Speed, trail, size,
//! brightness and spin come from the data (throughput, packet counts,
//! lengths); what only needs to tell flows apart (column, rotation, start
//! offset, angles) comes from a hash of the flow id, so the same flow always
//! looks the same. Shapes are drawn for every N-th packet (`Sampler`), never
//! for a random choice.

use std::collections::{HashMap, VecDeque};
use std::f32::consts::TAU;

use bitfrost_core::{Event, StringEvent, VisualClass, classify, flags, kind, l7};

use crate::font::Atlas;
use crate::hud::TextBatch;
use crate::labels::{self, FlowInfoMap};
use crate::labelstyle::{self, LabelCtx};
use crate::renderer::{GLYPH_RING, Renderer};
use crate::sampling::Sampler;
use crate::scene::{
    Common, Element, GlyphSample, Icon, LegendItem, Scene, Section, class_items, panel_items,
};
use crate::types::*;
use crate::ui::Privacy;

/// Identity hash (flow id, text): decides only what tells objects apart.
pub fn ident(x: u32) -> u32 {
    let mut x = x ^ 0x9e37_79b9;
    x ^= x >> 16;
    x = x.wrapping_mul(0x7feb_352d);
    x ^= x >> 15;
    x = x.wrapping_mul(0x846c_a68b);
    x ^= x >> 16;
    x
}

/// [0, 1) from a hash.
#[inline]
fn unit(h: u32) -> f32 {
    (h >> 8) as f32 * (1.0 / 16_777_216.0)
}

/// 0..1 on a log scale: `x` from `lo` (0) to `hi` (1).
#[inline]
fn log_t(x: f32, lo: f32, hi: f32) -> f32 {
    ((x.max(lo) / lo).ln() / (hi / lo).ln()).clamp(0.0, 1.0)
}

/// Shapes per second the panel shows before sampling kicks in.
pub const SHAPE_BUDGET: f32 = 16.0;
pub const CTRL_BUDGET: f32 = 14.0;
pub const RING_BUDGET: f32 = 2.5;
pub const ANOMALY_BUDGET: f32 = 6.0;

struct Column {
    flow: u32,
    next_drop: f64,
    last_active: f64,
}

/// The last travelling shape of a flow, for its label. Shapes of this kind
/// move without drag, so the position is `y0 + vy * age`.
#[derive(Clone, Copy, Debug)]
struct Track {
    t0: f64,
    x: f32,
    y0: f32,
    vy: f32,
    life: f32,
    size: f32,
}

/// Label candidate: (rate, flow id, shape position, shape size, flow).
type Candidate<'a> = (f32, u32, (f32, f32), f32, &'a FlowViz);

impl Track {
    fn pos(&self, now: f64) -> Option<(f32, f32)> {
        let age = (now - self.t0) as f32;
        (age >= 0.0 && age < self.life).then_some((self.x, self.y0 + self.vy * age))
    }
}

struct FlowViz {
    source: u8,
    /// Pick id (info card) of the flow, drawn into the ID buffer.
    pid: u32,
    track: Option<Track>,
    col: Option<u32>,
    vclass: VisualClass,
    first_seen: f64,
    last_seen: f64,
    pkts_acc: u32,
    bytes_tick: f64,
    rate: f32,
    samples: [u8; 32],
    sample_n: usize,
    total_pkts: u64,
    total_bytes: u64,
    pkts_tick: u32,
    /// Packets per second (smoothed).
    pps: f32,
    /// `samples` holds header fields, not payload (no payload seen yet).
    header_only: bool,
    entropy: u8,
}

pub struct RainSim {
    width: f32,
    height: f32,
    cell: [f32; 2],
    rows: u32,
    cols: u32,
    columns: Vec<Column>,
    flows: HashMap<u32, FlowViz>,
    glyph_cursor: u32,
    glyph_start: u32,
    glyph_buf: Vec<u16>,
    shapes: Sampler,
    ctrl: Sampler,
    rings: Sampler,
    anomalies: Sampler,
    /// Times of broadcast packets in the last second (wave amplitude).
    bcast: VecDeque<f64>,
    last_wave: f64,
    waves: Vec<[f32; 4]>,
    pub glitch: f32,
    /// Identity of the anomaly behind the glitch (its band pattern).
    pub glitch_seed: u32,
    pub privacy: Privacy,
    scratch: Vec<u16>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum GlyphMode {
    Ascii,
    Hex,
    Kana,
}

impl GlyphMode {
    #[cfg(test)]
    const ALL: [GlyphMode; 3] = [GlyphMode::Ascii, GlyphMode::Hex, GlyphMode::Kana];
}

/// Objects and effects of the rain scene besides shapes, classes, glyph
/// modes and flags (each needs a legend entry).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RainEffect {
    Column,
    Drop,
    TextDrop,
    Sparks,
    Wave,
    Glitch,
    Labels,
    Ticker,
    ClassBars,
    AnomalyPanel,
    Sampling,
    Demo,
    Promo,
}

impl RainEffect {
    pub const ALL: [RainEffect; 13] = [
        RainEffect::Column,
        RainEffect::Drop,
        RainEffect::TextDrop,
        RainEffect::Sparks,
        RainEffect::Wave,
        RainEffect::Glitch,
        RainEffect::Labels,
        RainEffect::Ticker,
        RainEffect::ClassBars,
        RainEffect::AnomalyPanel,
        RainEffect::Sampling,
        RainEffect::Demo,
        RainEffect::Promo,
    ];
}

impl Scene for RainSim {
    fn name_key(&self) -> &'static str {
        "scene-rain"
    }

    fn legend(&self) -> Vec<LegendItem> {
        rain_legend()
    }
}

/// Legend of the rain scene (SCENES 0.1/11 + M3c).
pub fn rain_legend() -> Vec<LegendItem> {
    use Element as E;
    use Section as S;
    let fx = |e: RainEffect| E::Effect(e as u8);
    let g = |m: GlyphMode| E::Glyph(m as u8);
    let item = |section, id: &str, icon, covers: Vec<Element>| LegendItem {
        section,
        title_key: format!("legend-rain-{id}-title"),
        body_key: format!("legend-rain-{id}-body"),
        icon,
        covers,
    };
    let shape = |kind: ShapeKind, vc: VisualClass, mode: f32| Icon::Shape(kind, vc, mode, false);
    let mut v = vec![
        item(
            S::Rain,
            "column",
            Icon::Column,
            vec![fx(RainEffect::Column)],
        ),
        item(
            S::Rain,
            "drop",
            Icon::Glyphs(GlyphSample::Hex, VisualClass::Tls),
            vec![fx(RainEffect::Drop)],
        ),
        item(
            S::Rain,
            "glyph-text",
            Icon::Glyphs(GlyphSample::Text, VisualClass::Plain),
            vec![g(GlyphMode::Ascii)],
        ),
        item(
            S::Rain,
            "glyph-hex",
            Icon::Glyphs(GlyphSample::Hex, VisualClass::Broadcast),
            vec![g(GlyphMode::Hex)],
        ),
        item(
            S::Rain,
            "glyph-kana",
            Icon::Glyphs(GlyphSample::Kana, VisualClass::Tls),
            vec![g(GlyphMode::Kana)],
        ),
        item(
            S::Rain,
            "text-drop",
            Icon::Glyphs(GlyphSample::Word, VisualClass::Plain),
            vec![fx(RainEffect::TextDrop), E::DropFlag(drop_flags::TEXT)],
        ),
        item(
            S::Rain,
            "white-head",
            Icon::Glyphs(GlyphSample::WhiteHead, VisualClass::Plain),
            vec![E::DropFlag(drop_flags::WHITE_HEAD)],
        ),
        item(
            S::Shapes,
            "shape-cube-solid",
            shape(ShapeKind::CubeSolid, VisualClass::Plain, scale_mode::CONST),
            vec![
                E::Shape(ShapeKind::CubeSolid),
                E::ScaleMode(scale_mode::CONST),
            ],
        ),
        item(
            S::Shapes,
            "shape-cube-wire",
            shape(ShapeKind::CubeWire, VisualClass::Tls, scale_mode::CONST),
            vec![E::Shape(ShapeKind::CubeWire)],
        ),
        item(
            S::Shapes,
            "shape-sphere",
            shape(ShapeKind::Sphere, VisualClass::Plain, scale_mode::CONST),
            vec![E::Shape(ShapeKind::Sphere)],
        ),
        item(
            S::Shapes,
            "shape-needle",
            shape(ShapeKind::Needle, VisualClass::Quic, scale_mode::CONST),
            vec![E::Shape(ShapeKind::Needle)],
        ),
        item(
            S::Shapes,
            "shape-crystal",
            shape(ShapeKind::Crystal, VisualClass::Tls, scale_mode::CONST),
            vec![E::Shape(ShapeKind::Crystal)],
        ),
        item(
            S::Shapes,
            "shape-hex",
            shape(ShapeKind::Hex, VisualClass::Vpn, scale_mode::CONST),
            vec![
                E::Shape(ShapeKind::Hex),
                E::ScaleMode(scale_mode::POP),
                E::ScaleMode(scale_mode::SWALLOW),
            ],
        ),
        item(
            S::Shapes,
            "shape-ring",
            shape(ShapeKind::Ring, VisualClass::Icmp, scale_mode::RING),
            vec![
                E::Shape(ShapeKind::Ring),
                E::ScaleMode(scale_mode::RING),
                E::ScaleMode(scale_mode::RING_IN),
            ],
        ),
        item(
            S::Shapes,
            "fin",
            Icon::Sparks(VisualClass::Tls),
            vec![fx(RainEffect::Sparks), E::ScaleMode(scale_mode::SHRINK)],
        ),
        item(
            S::Shapes,
            "rst",
            Icon::Shape(
                ShapeKind::CubeSolid,
                VisualClass::Anomaly,
                scale_mode::CONST,
                true,
            ),
            vec![E::ShapeFlag(shape_flags::FLASH)],
        ),
        item(S::Shapes, "wave", Icon::Wave, vec![fx(RainEffect::Wave)]),
        item(
            S::Shapes,
            "glitch",
            Icon::Glitch,
            vec![fx(RainEffect::Glitch)],
        ),
    ];
    v.extend(class_items());
    v.extend([
        item(S::Hud, "labels", Icon::Labels, vec![fx(RainEffect::Labels)]),
        item(
            S::Hud,
            "ticker",
            Icon::Ticker,
            vec![fx(RainEffect::Ticker), E::Common(Common::Ticker as u8)],
        ),
        item(
            S::Hud,
            "bars",
            Icon::Bars,
            vec![
                fx(RainEffect::ClassBars),
                E::Common(Common::ClassBars as u8),
            ],
        ),
        item(
            S::Hud,
            "anomaly-panel",
            Icon::Badge("!!"),
            vec![
                fx(RainEffect::AnomalyPanel),
                E::Common(Common::AnomalyPanel as u8),
            ],
        ),
        item(
            S::Hud,
            "notice",
            Icon::Badge(crate::hud::NOTICE_MARK),
            vec![E::Common(Common::Notice as u8)],
        ),
        item(
            S::Hud,
            "sampling",
            Icon::Badge("1:N"),
            vec![fx(RainEffect::Sampling)],
        ),
        item(
            S::Hud,
            "demo",
            Icon::Badge("DEMO"),
            vec![fx(RainEffect::Demo), E::Common(Common::Demo as u8)],
        ),
        item(
            S::Hud,
            "promo",
            Icon::Badge("PROMO"),
            vec![fx(RainEffect::Promo), E::Common(Common::Promo as u8)],
        ),
        crate::scene::common_item(S::Hud, "quality", Icon::Badge("Q"), Common::Quality),
    ]);
    v.extend(panel_items());
    v
}

impl Default for RainSim {
    fn default() -> Self {
        Self::new()
    }
}

impl RainSim {
    pub fn new() -> RainSim {
        RainSim {
            width: 1.0,
            height: 1.0,
            cell: [10.0, 16.0],
            rows: 1,
            cols: 1,
            columns: Vec::new(),
            flows: HashMap::new(),
            glyph_cursor: 0,
            glyph_start: 0,
            glyph_buf: Vec::with_capacity(64 * 1024),
            shapes: Sampler::new(SHAPE_BUDGET),
            ctrl: Sampler::new(CTRL_BUDGET),
            rings: Sampler::new(RING_BUDGET),
            anomalies: Sampler::new(ANOMALY_BUDGET),
            bcast: VecDeque::new(),
            last_wave: -10.0,
            waves: Vec::new(),
            glitch: 0.0,
            glitch_seed: 0,
            privacy: Privacy::Office,
            scratch: Vec::with_capacity(128),
        }
    }

    /// Adopt the renderer's grid (call after creation and every resize).
    pub fn layout(&mut self, r: &Renderer) {
        let (w, h) = r.size();
        let cols = r.cols();
        if cols != self.cols || self.columns.is_empty() {
            self.columns = (0..cols)
                .map(|_| Column {
                    flow: 0,
                    next_drop: 0.0,
                    last_active: -100.0,
                })
                .collect();
            for f in self.flows.values_mut() {
                f.col = None;
            }
        }
        self.width = w as f32;
        self.height = h as f32;
        self.cell = r.cell;
        self.rows = r.rows;
        self.cols = cols;
    }

    pub fn active_flows(&self) -> usize {
        self.flows.len()
    }

    /// Sampling ratios 1:N of the packet shapes and of the TCP control
    /// shapes (SYN/FIN/RST), for the HUD.
    pub fn sampling(&self) -> (u32, u32) {
        (self.shapes.n(), self.ctrl.n())
    }

    /// (source, flow id) of every flow seen in the last seconds.
    pub fn active_keys(&self) -> impl Iterator<Item = (u8, u32)> + '_ {
        self.flows.iter().map(|(&fid, f)| (f.source, fid))
    }

    /// Labels next to the shapes of the `n` busiest flows that have one on
    /// screen (SPEC 3.2 + M2): remote address, port, name.
    pub fn labels(
        &self,
        now: f64,
        out: &mut TextBatch,
        cx: &LabelCtx<'_>,
        info: &FlowInfoMap,
        n: usize,
    ) {
        let ui = cx.ui;
        let mut cand: Vec<Candidate<'_>> = self
            .flows
            .iter()
            .filter_map(|(&fid, f)| {
                let t = f.track?;
                let (x, y) = t.pos(now)?;
                let margin = t.size * 2.0;
                (y > margin && y < self.height - margin).then_some((f.rate, fid, (x, y), t.size, f))
            })
            .collect();
        cand.sort_by(|a, b| b.0.total_cmp(&a.0).then(a.1.cmp(&b.1)));
        let fs = cx.font_size();
        let mut placer = cx.placer();
        let mut placed = 0;
        let name_c = [0.95, 1.0, 0.95, 0.95];
        let dim = [0.62, 0.86, 0.7, 0.9];
        for (_, fid, (x, y), size, f) in cand {
            if placed >= n {
                break;
            }
            let Some(rec) = info.get(f.source, fid) else {
                continue;
            };
            let texts = labels::lines(rec, ui);
            let name_line = rec.name_kind != bitfrost_core::NameKind::None && !ui.privacy.hides();
            let lines: Vec<labelstyle::Line<'_>> = texts
                .iter()
                .enumerate()
                .map(|(i, l)| {
                    let last = i + 1 == texts.len();
                    (l.as_str(), if last && name_line { name_c } else { dim })
                })
                .collect();
            let (bw, bh) = labelstyle::measure(&lines, fs);
            // Next to the shape (right, else left); no leaders in the rain,
            // a label that does not fit next to its shape is left out.
            let gap = size * 1.4;
            let Some((lx, ly)) = placer.place(
                [(x + gap, y - bh * 0.5), (x - gap - bw, y - bh * 0.5)],
                bw,
                bh,
            ) else {
                continue;
            };
            labelstyle::draw(out, cx.atlas, lx, ly, &lines, fs);
            placed += 1;
        }
    }

    /// Column of a flow: from the hash of its id; when taken, the next free
    /// one to the right (wrapping), else the least recently active.
    fn free_column(&self, key: u32, now: f64) -> u32 {
        let n = self.cols.max(1);
        let start = ident(key) % n;
        let mut best = start;
        for i in 0..n {
            let c = (start + i) % n;
            let col = &self.columns[c as usize];
            if col.flow == 0
                || col.flow == key
                || now - col.last_active > 2.5
                || !self.flows.contains_key(&col.flow)
            {
                return c;
            }
            if col.last_active < self.columns[best as usize].last_active {
                best = c;
            }
        }
        best
    }

    fn assign_column(&mut self, fid: u32, now: f64) -> u32 {
        let c = self.free_column(fid, now);
        let old = self.columns[c as usize].flow;
        if old != 0
            && old != fid
            && let Some(of) = self.flows.get_mut(&old)
        {
            of.col = None;
        }
        let col = &mut self.columns[c as usize];
        col.flow = fid;
        col.last_active = now;
        if let Some(f) = self.flows.get_mut(&fid) {
            f.col = Some(c);
        }
        c
    }

    /// Process one event.
    pub fn ingest(&mut self, ev: &Event, pid: u32, now: f64, r: &mut Renderer) {
        let vc = classify(ev);
        if ev.kind == kind::DISK_FLUSH {
            return;
        }
        let fid = ev.flow_id.max(1);
        let f = self.flows.entry(fid).or_insert_with(|| FlowViz {
            source: ev.source_id,
            pid,
            track: None,
            col: None,
            vclass: vc,
            first_seen: now,
            last_seen: now,
            pkts_acc: 0,
            bytes_tick: 0.0,
            rate: 0.0,
            samples: [0; 32],
            sample_n: 0,
            total_pkts: 0,
            total_bytes: 0,
            pkts_tick: 0,
            pps: 0.0,
            header_only: false,
            entropy: ev.entropy,
        });
        f.last_seen = now;
        f.pkts_acc += 1;
        f.pkts_tick += 1;
        f.total_pkts += 1;
        f.total_bytes += ev.bytes();
        f.bytes_tick += ev.bytes() as f64;
        f.entropy = ev.entropy;
        // Control packets (SYN/FIN) are tiny; keep the flow's data class.
        if !(ev.has(flags::SYN) || ev.has(flags::FIN)) || f.sample_n == 0 {
            f.vclass = vc;
        }
        if ev.sample != [0u8; 8] {
            // Keep the 32 most recent sample bytes, in order.
            if f.header_only {
                f.sample_n = 0;
                f.header_only = false;
            }
            f.samples.copy_within(8.., 0);
            f.samples[24..].copy_from_slice(&ev.sample);
            f.sample_n = (f.sample_n + 8).min(32);
        } else if f.sample_n == 0 || f.header_only {
            // No payload yet (handshake, scan, pure ACKs): show header
            // fields instead of a column of zeros.
            let [a, b] = ev.src_port.to_be_bytes();
            let [c, d] = ev.dst_port.to_be_bytes();
            let [e, g] = ev.len.to_be_bytes();
            let [h, i, _, _] = ev.flow_id.to_be_bytes();
            f.samples[24..].copy_from_slice(&[c, d, a, b, e, g, h ^ ev.flags, i]);
            f.sample_n = 8;
            f.header_only = true;
        }
        let col = match f.col {
            Some(c) => c,
            None => self.assign_column(fid, now),
        };
        self.columns[col as usize].last_active = now;
        self.maybe_shape(ev, vc, col, fid, pid, now, r);
    }

    /// Per-frame: spawn drops for active flows, expire state.
    pub fn tick(&mut self, now: f64, dt: f64, atlas: &Atlas, r: &mut Renderer) {
        let dt = dt.max(1e-4);
        for s in [
            &mut self.shapes,
            &mut self.ctrl,
            &mut self.rings,
            &mut self.anomalies,
        ] {
            s.idle(now);
        }
        self.glitch = (self.glitch - dt as f32 * 1.8).max(0.0);
        self.waves.retain(|w| now - (w[0] as f64) < 2.8);
        while self.bcast.front().is_some_and(|&t| now - t > 1.0) {
            self.bcast.pop_front();
        }

        let decay = (-dt / 1.0).exp() as f32;
        let mut ready: Vec<u32> = Vec::new();
        for (&fid, f) in self.flows.iter_mut() {
            let inst = (f.bytes_tick / dt) as f32;
            f.rate = f.rate * decay + inst * (1.0 - decay);
            f.bytes_tick = 0.0;
            let inst = f.pkts_tick as f32 / dt as f32;
            f.pps = f.pps * decay + inst * (1.0 - decay);
            f.pkts_tick = 0;
            if f.pkts_acc > 0
                && let Some(c) = f.col
                && self.columns[c as usize].next_drop <= now
                && self.columns[c as usize].flow == fid
            {
                ready.push(fid);
            }
        }
        // Deterministic order (HashMap iteration is not).
        ready.sort_unstable();
        for fid in ready {
            self.spawn_drop(fid, now, atlas, r);
        }
        self.flows.retain(|_, f| now - f.last_seen < 5.0);
    }

    fn mode_for(&self, vc: VisualClass, bytes: &[u8], entropy: u8) -> GlyphMode {
        let printable = bytes.iter().filter(|b| (0x20..0x7f).contains(*b)).count();
        let text_like = !bytes.is_empty() && printable * 4 >= bytes.len() * 3;
        let disk = matches!(vc, VisualClass::DiskRead | VisualClass::DiskWrite);
        if text_like
            && self.privacy.readable_payload()
            && (vc.is_readable() || disk || entropy < 200)
        {
            GlyphMode::Ascii
        } else if vc.is_readable() || disk || text_like || entropy < 200 {
            GlyphMode::Hex
        } else {
            GlyphMode::Kana
        }
    }

    fn push_glyphs(&mut self, glyphs: &[u16]) -> (u32, u32) {
        let off = self.glyph_cursor;
        self.glyph_buf.extend_from_slice(glyphs);
        self.glyph_cursor = self.glyph_cursor.wrapping_add(glyphs.len() as u32) & (GLYPH_RING - 1);
        (off, glyphs.len() as u32)
    }

    /// Bytes to upload this frame: (start offset, data). Padded to 4 bytes.
    pub fn take_glyph_upload(&mut self) -> (u32, &[u16]) {
        while !self.glyph_buf.len().is_multiple_of(2) {
            self.glyph_buf.push(0);
            self.glyph_cursor = (self.glyph_cursor + 1) & (GLYPH_RING - 1);
        }
        (self.glyph_start, &self.glyph_buf)
    }

    pub fn glyphs_uploaded(&mut self) {
        self.glyph_buf.clear();
        self.glyph_start = self.glyph_cursor;
    }

    fn spawn_drop(&mut self, fid: u32, now: f64, atlas: &Atlas, r: &mut Renderer) {
        let Some(f) = self.flows.get(&fid) else {
            return;
        };
        let Some(col) = f.col else { return };
        let vc = f.vclass;
        let pid = f.pid;
        let pkts = f.pkts_acc;
        let rate = f.rate.max(1.0);
        let n = f.sample_n.max(1);
        let mut bytes = [0u8; 32];
        bytes[..n].copy_from_slice(&f.samples[32 - n..]);
        let entropy = f.entropy;
        let bytes = &bytes[..n];

        let mode = self.mode_for(vc, bytes, entropy);
        let mut glyphs = std::mem::take(&mut self.scratch);
        glyphs.clear();
        match mode {
            GlyphMode::Ascii => {
                for &b in bytes {
                    let c = if (0x20..0x7f).contains(&b) {
                        b as char
                    } else {
                        '·'
                    };
                    glyphs.push(atlas.glyph(if c == ' ' { '·' } else { c }));
                }
            }
            GlyphMode::Hex => {
                const HEX: &[u8; 16] = b"0123456789abcdef";
                for &b in bytes.iter().take(16) {
                    glyphs.push(atlas.glyph(HEX[(b >> 4) as usize] as char));
                    glyphs.push(atlas.glyph(HEX[(b & 15) as usize] as char));
                }
            }
            GlyphMode::Kana => {
                let set = &atlas.rain_set;
                for &b in bytes {
                    glyphs.push(set[b as usize % set.len()]);
                }
            }
        }
        if glyphs.is_empty() {
            glyphs.push(atlas.glyph('·'));
        }
        let (off, len) = self.push_glyphs(&glyphs);
        self.scratch = glyphs;

        let h = ident(fid);
        // Trail from the packets since the last drop and the sample length.
        let trail = (7.0 + 3.0 * (1.0 + pkts as f32).log2() + len as f32 * 0.2)
            .clamp(6.0, (MAX_TRAIL - 1) as f32);
        // Speed from throughput, as the time to cross the panel: 5.5 s for a
        // trickle down to 1.2 s for ~10 MB/s. A fixed per-flow factor (hash)
        // only keeps neighbouring flows of equal rate apart.
        let cross = (1.0 + rate / 800.0).log10() / (1.0 + 10_000_000.0f32 / 800.0).log10();
        let secs = 5.5 - 4.3 * cross.clamp(0.0, 1.0);
        let speed = (self.rows as f32 + trail + 6.0) / secs * (0.92 + 0.16 * unit(h));
        // Always from the top; the hash staggers flows by a few rows.
        let head0 = -(unit(ident(h)) * 4.0).floor();
        let start = 0.0;
        let life = (self.rows as f32 + trail + 2.0 - head0) / speed;
        let mut fl = 0u32;
        if vc == VisualClass::Plain {
            fl |= drop_flags::WHITE_HEAD;
        }
        // Brightness from the volume (bytes per second).
        let bright = match vc {
            VisualClass::UnknownHigh => 0.75,
            VisualClass::DiskRead | VisualClass::DiskWrite => 0.9,
            _ => 1.0,
        } * (0.8 + 0.35 * log_t(rate, 100.0, 10_000_000.0));
        let x = (col as f32 + 0.5) * self.cell[0];
        let d = DropGpu {
            a: [x, head0, speed, trail],
            b: [0.0, life, bright, start],
            c: [off, len.min(255) | ((vc as u32) << 8) | (fl << 16), h, pid],
        };
        r.drops.spawn(d, now + life as f64 + 0.25);

        // Busy flows rain more densely.
        let busy = 1.0 + (1.0 + pkts as f32).log2() * 0.15;
        // At most 1.2 s: a packet is drawn soon after it arrives.
        let interval = ((trail / speed) / busy).min(1.2);
        let c = &mut self.columns[col as usize];
        c.next_drop = now + interval.max(0.06) as f64;
        if let Some(f) = self.flows.get_mut(&fid) {
            f.pkts_acc = 0;
        }
    }

    /// A decoded string falls as readable text (or katakana in stealth
    /// mode). `text` is the string as rendered for the current language and
    /// privacy level.
    pub fn on_string(
        &mut self,
        s: &StringEvent,
        pid: u32,
        text: &str,
        now: f64,
        atlas: &Atlas,
        r: &mut Renderer,
    ) {
        let col = match self.flows.get(&s.flow_id).and_then(|f| f.col) {
            Some(c) => c,
            None => self.free_column(s.flow_id, now),
        };
        let mut glyphs = std::mem::take(&mut self.scratch);
        glyphs.clear();
        let max_len = (MAX_TRAIL - 8) as usize;
        for ch in text.chars().take(max_len) {
            if self.privacy.hides() {
                let set = &atlas.rain_set;
                glyphs.push(set[(ch as usize * 31 + glyphs.len()) % set.len()]);
            } else {
                glyphs.push(atlas.glyph(if ch == ' ' { '·' } else { ch }));
            }
        }
        if glyphs.is_empty() {
            self.scratch = glyphs;
            return;
        }
        let (off, len) = self.push_glyphs(&glyphs);
        self.scratch = glyphs;
        // Longer texts fall a little faster (they need more rows to be
        // read in the same time); the flow hash staggers start and speed.
        let h = ident(s.flow_id ^ s.text.len() as u32);
        let trail = (len as f32 + 5.0).min((MAX_TRAIL - 1) as f32);
        // Readable: ~6 s across the panel, longer texts a little faster.
        let secs = (6.5 - 0.02 * len as f32).max(5.5) * (0.92 + 0.16 * unit(h));
        let speed = (self.rows as f32 + trail + 2.0) / secs;
        let max_start = (self.rows as f32 - len as f32 - 2.0).max(1.0);
        let head0 = (unit(ident(h)) * max_start * 0.45).floor();
        let life = (self.rows as f32 + trail + 2.0 - head0) / speed;
        let fl = if self.privacy.hides() {
            0
        } else {
            drop_flags::TEXT | drop_flags::WHITE_HEAD
        };
        let x = (col as f32 + 0.5) * self.cell[0];
        let d = DropGpu {
            a: [x, head0, speed, trail],
            b: [0.0, life, 1.3, head0],
            c: [
                off,
                len.min(255) | ((s.vclass as u32) << 8) | (fl << 16),
                h,
                pid,
            ],
        };
        r.drops.spawn(d, now + life as f64 + 0.25);
        let c = &mut self.columns[col as usize];
        c.next_drop = now + ((len as f32 + trail) / speed) as f64;
        c.last_active = now;
        // Only an alert glitches (SPEC 2.7); the viewer glitches every
        // panel for it, the rain ties its bands to the alert's flow.
        if s.vclass == VisualClass::Anomaly
            && bitfrost_core::watch::peek(&s.text)
                .is_none_or(|(sev, new)| new && sev == bitfrost_core::watch::Severity::Alert)
        {
            self.glitch = self.glitch.max(0.8);
            self.glitch_seed = ident(s.flow_id);
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn maybe_shape(
        &mut self,
        ev: &Event,
        vc: VisualClass,
        col: u32,
        fid: u32,
        pid: u32,
        now: f64,
        r: &mut Renderer,
    ) {
        if ev.is_disk() {
            return;
        }
        // A marked packet flashes; the glitch is reserved for alerts.
        let anomaly = vc == VisualClass::Anomaly;
        let h = ident(fid);

        // ARP / broadcast: horizontal wave across the panel. Amplitude from
        // the broadcasts of the last second, phase from the sender (flow).
        if vc == VisualClass::Broadcast {
            self.bcast.push_back(now);
            if now - self.last_wave > 1.2 && self.waves.len() < MAX_WAVES {
                self.last_wave = now;
                let dir = if ev.is_outbound() { -1.0 } else { 1.0 };
                let count = self.bcast.len() as f32;
                let amp = self.cell[1] * (0.25 + 0.2 * (1.0 + count).log2()).min(1.2);
                let phase = unit(h) * TAU;
                self.waves.push([now as f32, dir, amp, phase]);
            }
            return;
        }

        // ICMP: a ring where the hash of the flow (the address pair) puts it;
        // size from the packet length. Echo request expands, echo reply
        // contracts, other types (unreachable, TTL exceeded) expand faster.
        if ev.kind == kind::ICMP {
            if self.rings.take(now) {
                let x = (0.1 + 0.8 * unit(h)) * self.width;
                let y = (0.15 + 0.7 * unit(ident(h))) * self.height;
                let ty = (ev.src_port >> 8) as u8;
                let reply = matches!(ty, 0 | 129);
                let request = matches!(ty, 8 | 128);
                let len = (ev.len as f32).max(28.0);
                let size = self.cell[1] * (0.35 + 0.12 * len.log2());
                let (mode, life) = if reply {
                    (scale_mode::RING_IN, 1.2)
                } else if request {
                    (scale_mode::RING, 1.5)
                } else {
                    (scale_mode::RING, 0.9)
                };
                let s = ShapeGpu {
                    p0: [x, y, 0.0, 0.0],
                    p1: [0.0, 0.0, 0.0, size],
                    p2: [0.0, 0.0, 0.0, 0.0],
                    p3: [life, 0.0, 0.0, mode],
                    c: [VisualClass::Icmp as u32, ShapeKind::Ring as u32, 0, pid],
                };
                r.shapes[ShapeKind::Ring as usize].spawn(s, now + life as f64);
            }
            return;
        }

        let tcp = ev.kind == kind::TCP;
        let syn = tcp && ev.has(flags::SYN);
        let fin = tcp && ev.has(flags::FIN);
        let rst = tcp && ev.has(flags::RST);
        let ctrl = syn || fin || rst;
        // Every N-th packet of its category (SCENES 0.1/5).
        let take = if ctrl {
            self.ctrl.take(now)
        } else if anomaly {
            self.anomalies.take(now)
        } else {
            self.shapes.take(now)
        };
        if !take {
            return;
        }

        let (w, hgt, ch) = (self.width, self.height, self.cell[1]);
        let (rate, pps, total_pkts, total_bytes, track_pos) =
            self.flows.get(&fid).map_or((0.0, 0.0, 1, 0, None), |f| {
                (
                    f.rate,
                    f.pps,
                    f.total_pkts,
                    f.total_bytes,
                    f.track.and_then(|t| t.pos(now)),
                )
            });
        let len = (ev.len as f32).max(16.0);
        let size = ch * (0.16 + 0.055 * len.log2());
        // Between columns: the side from the hash.
        let side = if h & 1 == 0 { 0.0 } else { 1.0 };
        let x = ((col as f32 + side) * self.cell[0]).clamp(0.0, w);
        let out = ev.is_outbound();
        // SPEC 3.2: inbound from the top, outbound from the bottom; faster
        // flows send faster shapes.
        // The slowest shape crosses the panel in ~6 s, so every reaction has
        // faded within the 10 s of the silence test.
        let vy =
            hgt * (0.18 + 0.16 * log_t(rate, 200.0, 20_000_000.0)) * if out { -1.0 } else { 1.0 };
        let y = if out { hgt + size * 2.5 } else { -size * 2.5 };
        let travel_life = (hgt + size * 5.0) / vy.abs();
        // Orientation from the hash (same flow, same pose); spin grows with
        // the flow's packet rate around a per-flow axis.
        let h2 = ident(h);
        let h3 = ident(h2);
        let rot = [unit(h) * TAU, unit(h2) * TAU, unit(h3) * TAU];
        let spin_mag = 0.15 + 0.6 * (1.0 + pps).log2().min(4.0);
        let axis = [
            unit(h3) - 0.5,
            unit(ident(h3)) - 0.5,
            (unit(h2) - 0.5) * 0.4,
        ];
        let al = (axis[0] * axis[0] + axis[1] * axis[1] + axis[2] * axis[2])
            .sqrt()
            .max(1e-3);
        let spin = [
            axis[0] / al * spin_mag,
            axis[1] / al * spin_mag,
            axis[2] / al * spin_mag,
        ];
        let cls = vc as u32;

        let spawn = |r: &mut Renderer, kind: ShapeKind, s: ShapeGpu| {
            let life = s.p3[0];
            r.shapes[kind as usize].spawn(s, now + life as f64 + 0.1);
        };

        if fin || rst {
            // FIN: the cube disintegrates into particles; RST: red flash.
            // Where the flow's shape is, else at a height from the hash.
            let my = track_pos.map_or((0.2 + 0.6 * unit(h2)) * hgt, |(_, y)| y.clamp(0.0, hgt));
            let (cls2, flag, life) = if rst {
                (VisualClass::Anomaly as u32, shape_flags::FLASH, 0.45)
            } else {
                (cls, 0, 0.7)
            };
            // Sparks: count from the flow's packets (log), speed from its
            // volume, angles evenly spread from a per-flow start angle.
            let n = (4.0 + 3.0 * (1.0 + total_pkts as f32).log2()).clamp(6.0, 28.0) as u32;
            let sp = (60.0 + 45.0 * (1.0 + total_bytes as f32 / 1000.0).log10()).clamp(60.0, 260.0)
                * (hgt / 1080.0);
            spawn(
                r,
                ShapeKind::CubeSolid,
                ShapeGpu {
                    p0: [x, my, 0.0, vy * 0.1],
                    p1: [rot[0], rot[1], rot[2], size],
                    p2: [spin[0] * 2.0, spin[1] * 2.0, spin[2], 0.0],
                    p3: [life, 0.0, 1.0, scale_mode::SHRINK],
                    c: [cls2, ShapeKind::CubeSolid as u32, flag, pid],
                },
            );
            let a0 = unit(h3) * TAU;
            for k in 0..n {
                let a = a0 + k as f32 / n as f32 * TAU;
                // Two rings of sparks (inner/outer) for depth.
                let ring = if k % 2 == 0 { 1.0 } else { 0.72 };
                let spark = SparkGpu {
                    a: [x, my, a.cos() * sp * ring, a.sin() * sp * ring],
                    b: [0.0, 0.6 + 0.4 * ring, ch * 0.17, 2.2],
                    c: [cls2, 0, pid, 0],
                };
                let life = spark.b[1];
                r.sparks.spawn(spark, now + life as f64 + 0.1);
            }
            return;
        }

        let mut track = Track {
            t0: now,
            x,
            y0: y,
            vy,
            life: travel_life,
            size,
        };
        if syn {
            self.set_track(fid, track, now);
            spawn(
                r,
                ShapeKind::CubeWire,
                ShapeGpu {
                    p0: [x, y, 0.0, vy],
                    p1: [rot[0], rot[1], rot[2], size * 1.1],
                    p2: [spin[0], spin[1], spin[2], 0.0],
                    p3: [travel_life, 0.0, 0.0, scale_mode::CONST],
                    c: [cls, ShapeKind::CubeWire as u32, 0, pid],
                },
            );
            return;
        }

        let base = |kind: ShapeKind, size: f32, life: f32, param: f32| ShapeGpu {
            p0: [x, y, 0.0, vy],
            p1: [rot[0], rot[1], rot[2], size],
            p2: [spin[0], spin[1], spin[2], 0.0],
            p3: [life, param, 0.0, scale_mode::CONST],
            c: [
                if anomaly {
                    VisualClass::Anomaly as u32
                } else {
                    cls
                },
                kind as u32,
                if anomaly { shape_flags::FLASH } else { 0 },
                pid,
            ],
        };

        match (vc, ev.kind, ev.l7) {
            (VisualClass::Tls, _, _) => {
                // Crystal: more facets the longer the flow lives.
                let age = self.flows.get(&fid).map_or(0.0, |f| now - f.first_seen);
                let facets = if age < 2.0 {
                    4.0
                } else if age < 6.0 {
                    6.0
                } else if age < 15.0 {
                    8.0
                } else {
                    12.0
                };
                spawn(
                    r,
                    ShapeKind::Crystal,
                    base(ShapeKind::Crystal, size * 1.05, travel_life, facets),
                );
            }
            (VisualClass::Quic, _, _) => {
                // Needle oriented along its motion, spinning around its axis.
                let mut s = base(ShapeKind::Needle, size * 1.1, travel_life * 0.7, 0.0);
                s.p0[3] = vy * 1.45;
                track.vy = vy * 1.45;
                track.life = travel_life * 0.7;
                s.p1 = [0.0, rot[1], (-0.0f32).atan2(s.p0[3]), size * 1.1];
                s.p2 = [0.0, 7.0, 0.0, 0.0];
                spawn(r, ShapeKind::Needle, s);
            }
            (VisualClass::Vpn, _, _) => {
                // Hexagon swallowing a smaller shape (the tunnel).
                let mut hx = base(ShapeKind::Hex, size * 2.0, travel_life * 1.2, 0.0);
                hx.p0[3] = vy * 0.85;
                track.vy = vy * 0.85;
                track.life = travel_life * 1.2;
                track.size = size * 2.0;
                // Tilt from the hash, slow turn proportional to the spin.
                hx.p1[0] = (unit(h) - 0.5) * 0.8;
                hx.p1[1] = (unit(h2) - 0.5) * 0.8;
                hx.p2 = [spin[0] * 0.12, spin[1] * 0.12, spin[2] * 0.3, 0.0];
                hx.p3[3] = scale_mode::POP;
                let mut inner = base(ShapeKind::Sphere, size * 0.75, 1.4, 0.0);
                inner.p0[3] = vy * 0.85;
                inner.p3[3] = scale_mode::SWALLOW;
                inner.c[0] = VisualClass::Plain as u32;
                spawn(r, ShapeKind::Hex, hx);
                spawn(r, ShapeKind::Sphere, inner);
            }
            (_, kind::TCP, _) => spawn(
                r,
                ShapeKind::CubeSolid,
                base(ShapeKind::CubeSolid, size, travel_life, 0.0),
            ),
            (_, _, l7::DNS) | (_, kind::UDP, _) => spawn(
                r,
                ShapeKind::Sphere,
                base(ShapeKind::Sphere, size * 0.9, travel_life, 0.0),
            ),
            _ => spawn(
                r,
                ShapeKind::Sphere,
                base(ShapeKind::Sphere, size * 0.9, travel_life, 0.0),
            ),
        }
        self.set_track(fid, track, now);
    }

    /// Follow the new shape only when the previous one is (nearly) gone, so
    /// a label does not jump between shapes.
    fn set_track(&mut self, fid: u32, t: Track, now: f64) {
        if let Some(f) = self.flows.get_mut(&fid) {
            let keep = f.track.is_some_and(|old| {
                old.pos(now)
                    .is_some_and(|(_, y)| y > old.size * 2.0 && y < self.height - old.size * 2.0)
            });
            if !keep {
                f.track = Some(t);
            }
        }
    }

    pub fn waves(&self, now: f64) -> WavesGpu {
        let mut w = WavesGpu::default();
        for (i, wave) in self
            .waves
            .iter()
            .filter(|w| now - (w[0] as f64) < 2.8)
            .take(MAX_WAVES)
            .enumerate()
        {
            w.w[i] = *wave;
            w.count = i as u32 + 1;
        }
        w
    }
}

#[cfg(test)]
mod legend_tests {
    use super::*;

    /// Every object and effect type of the rain scene has a legend entry.
    #[test]
    fn legend_covers_every_object_and_effect() {
        let items = rain_legend();
        let mut all: Vec<Element> = Vec::new();
        all.extend(ShapeKind::ALL.iter().map(|&k| Element::Shape(k)));
        all.extend(VisualClass::ALL.iter().map(|&c| Element::Class(c)));
        all.extend(GlyphMode::ALL.iter().map(|&m| Element::Glyph(m as u8)));
        all.extend(scale_mode::ALL.iter().map(|&m| Element::ScaleMode(m)));
        all.extend(shape_flags::ALL.iter().map(|&f| Element::ShapeFlag(f)));
        all.extend(drop_flags::ALL.iter().map(|&f| Element::DropFlag(f)));
        all.extend(RainEffect::ALL.iter().map(|&e| Element::Effect(e as u8)));
        crate::scene::assert_legend(&items, &all);
    }
}
