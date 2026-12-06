//! Trigram cube (SCENES 2.2): every triple of consecutive payload bytes
//! (a, b, c) of a PayloadSample is a point in a 256 × 256 × 256 cube.
//! Encrypted traffic fills the cube with a uniform fog, text forms a dense
//! cluster in the printable sub-cube (0x20–0x7E), binary structures make
//! planes and lines, zero padding a dot in the corner (0, 0, 0).
//!
//! Position is the value of three consecutive bytes – nothing else – so
//! the corners carry no topology. What helps reading it: region guides with
//! captions (ASCII text, zero / low bytes, "uniform fog = encrypted or
//! compressed"), the point colour by the sampled packet's origin (LAN
//! unicast, multicast / broadcast, Internet, unknown), a live caption that
//! puts the recent mix into numbers, and a split view (key D): two cubes,
//! LAN and Internet, side by side.
//!
//! Points come only from real samples; when there are more than the cube
//! can show, every N-th sample is drawn (HUD "1:N"). Points fade out over
//! [`FADE_S`]; without data the cube is empty and still.

use std::collections::VecDeque;

use bitfrost_core::{PayloadSample, VisualClass, class};
use glam::Vec3;

use crate::camera::OrbitCam;
use crate::gpu::{self, GpuCtx};
use crate::hud::TextBatch;
use crate::labelstyle::{self, LabelCtx};
use crate::origin::Origin;
use crate::renderer::{Draw3d, GpuShared};
use crate::sampling::Sampler;
use crate::scene::{Element, Icon, LegendItem, Scene, Section, hud_items, panel_items};
use crate::ui::Ui;

pub const POINT_CAP: usize = 131_072;
/// Seconds until a point has faded out completely.
pub const FADE_S: f32 = 8.0;
/// Samples per second the cube draws before sampling kicks in.
pub const SAMPLE_BUDGET: f32 = 200.0;
/// Window of the live statistics (entropy, printable share).
pub const STATS_WINDOW_S: f64 = 1.0;
const SIZE: f32 = 1.0;
/// Split view: each cube's centre is this far left / right of the middle.
pub const SPLIT_X: f32 = 0.68;
/// Camera distance in the single and the split view.
const DIST: f32 = 2.6;
const SPLIT_DIST: f32 = 4.1;
/// The low-byte region: values below 0x20 (control characters, zero
/// padding, small binary fields).
pub const LOW_MAX: f32 = 31.0;
/// A caption calls a share "mostly" from this fraction of the samples.
pub const MOSTLY: f32 = 0.6;

/// What the cube shows (key V).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Filter {
    All,
    Text,
    Encrypted,
    Compressed,
    /// The flow picked with the info card.
    Flow,
}

impl Filter {
    pub const ALL: [Filter; 5] = [
        Filter::All,
        Filter::Text,
        Filter::Encrypted,
        Filter::Compressed,
        Filter::Flow,
    ];

    pub fn id(self) -> &'static str {
        match self {
            Filter::All => "all",
            Filter::Text => "text",
            Filter::Encrypted => "encrypted",
            Filter::Compressed => "compressed",
            Filter::Flow => "flow",
        }
    }

    fn gpu(self) -> u32 {
        self as u32
    }

    pub fn matches(self, cls: u8, pid: u32, flow: u32) -> bool {
        match self {
            Filter::All => true,
            Filter::Text => cls == class::PLAIN_TEXT,
            Filter::Encrypted => cls == class::ENCRYPTED,
            Filter::Compressed => cls == class::COMPRESSED || cls == class::MEDIA,
            Filter::Flow => pid == flow,
        }
    }

    /// Next filter; "one flow" only when a flow is picked.
    pub fn next(self, have_flow: bool) -> Filter {
        let i = Filter::ALL.iter().position(|&f| f == self).unwrap_or(0);
        let n = Filter::ALL[(i + 1) % Filter::ALL.len()];
        if n == Filter::Flow && !have_flow {
            Filter::All
        } else {
            n
        }
    }
}

/// Objects and effects of the cube (legend coverage).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TriElem {
    Point,
    Fade,
    Cube,
    TextRegion,
    LowRegion,
    Fog,
    Binary,
    OriginLan,
    OriginMulticast,
    OriginInternet,
    OriginUnknown,
    Filter,
    Entropy,
    PrintableShare,
    Caption,
    Split,
    Sampling,
}

impl TriElem {
    pub const ALL: [TriElem; 17] = [
        TriElem::Point,
        TriElem::Fade,
        TriElem::Cube,
        TriElem::TextRegion,
        TriElem::LowRegion,
        TriElem::Fog,
        TriElem::Binary,
        TriElem::OriginLan,
        TriElem::OriginMulticast,
        TriElem::OriginInternet,
        TriElem::OriginUnknown,
        TriElem::Filter,
        TriElem::Entropy,
        TriElem::PrintableShare,
        TriElem::Caption,
        TriElem::Split,
        TriElem::Sampling,
    ];
}

/// The payload classes of recent samples, counted (the live caption).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Mix {
    pub samples: u32,
    pub encrypted: u32,
    pub compressed: u32,
    /// High entropy on a connection not known to be encrypted.
    pub high: u32,
    pub text: u32,
    /// Plain binary and unclassified payload.
    pub binary: u32,
}

impl Mix {
    pub fn add(&mut self, cls: u8) {
        self.samples += 1;
        match cls {
            class::ENCRYPTED => self.encrypted += 1,
            class::COMPRESSED | class::MEDIA => self.compressed += 1,
            class::UNKNOWN_HIGH_ENTROPY => self.high += 1,
            class::PLAIN_TEXT => self.text += 1,
            _ => self.binary += 1,
        }
    }

    /// Samples that fill the cube evenly (encrypted, compressed, random).
    pub fn uniform(&self) -> u32 {
        self.encrypted + self.compressed + self.high
    }
}

/// Whole percent of `n` in `of`.
fn pct(n: u32, of: u32) -> u32 {
    if of == 0 {
        0
    } else {
        ((n as f64 * 100.0 / of as f64) + 0.5) as u32
    }
}

/// The live caption: the leading group with its interpretation, then the
/// others – "88 % uniform: mostly encrypted · 7 % text · 5 % binary".
/// Only the probe's payload classes of the samples counted, nothing
/// inferred.
pub fn caption(m: &Mix, ui: &Ui) -> String {
    if m.samples == 0 {
        return ui.t("tri-cap-none");
    }
    let n = m.samples;
    let groups = [
        ("uniform", m.uniform()),
        ("text", m.text),
        ("binary", m.binary),
    ];
    let lead = groups
        .iter()
        .copied()
        .max_by_key(|g| g.1)
        .unwrap_or(groups[0]);
    let share = |k: &str, v: u32| ui.ta(&format!("tri-cap-{k}"), &[("p", pct(v, n).into())]);
    let mostly = lead.1 as f32 >= MOSTLY * n as f32;
    let interp = match (lead.0, mostly) {
        (_, false) => "tri-cap-mixed",
        ("uniform", true) if m.encrypted >= m.compressed + m.high => "tri-cap-mostly-encrypted",
        ("uniform", true) if m.compressed > m.encrypted + m.high => "tri-cap-mostly-compressed",
        ("uniform", true) => "tri-cap-mostly-random",
        ("text", true) => "tri-cap-mostly-text",
        _ => "tri-cap-mostly-binary",
    };
    let mut out = format!("{}: {}", share(lead.0, lead.1), ui.t(interp));
    for (k, v) in groups {
        if k != lead.0 && v > 0 {
            out.push_str(" · ");
            out.push_str(&share(k, v));
        }
    }
    out
}

/// Live statistics of the samples in the last second (filtered).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct TriStats {
    /// Shannon entropy of the bytes, bits per byte (None: too few bytes).
    pub entropy: Option<f32>,
    /// Share of triples inside the printable sub-cube.
    pub printable: f32,
    pub samples: usize,
}

pub fn printable(b: u8) -> bool {
    (0x20..=0x7e).contains(&b)
}

/// Entropy and printable share of `samples` (bytes).
pub fn stats<'a>(samples: impl Iterator<Item = &'a [u8]>) -> TriStats {
    let mut hist = [0u32; 256];
    let (mut n, mut triples, mut inside, mut count) = (0u32, 0u32, 0u32, 0usize);
    for s in samples {
        count += 1;
        for &b in s {
            hist[b as usize] += 1;
            n += 1;
        }
        for t in s.windows(3) {
            triples += 1;
            if t.iter().all(|&b| printable(b)) {
                inside += 1;
            }
        }
    }
    let entropy = (n >= 64).then(|| {
        hist.iter()
            .filter(|&&c| c > 0)
            .map(|&c| {
                let p = c as f32 / n as f32;
                -p * p.log2()
            })
            .sum::<f32>()
    });
    TriStats {
        entropy,
        printable: if triples > 0 {
            inside as f32 / triples as f32
        } else {
            0.0
        },
        samples: count,
    }
}

/// Point size (as a share of the panel height) for a panel `h` physical px
/// high on a display with scale factor `dpi`: 2.2 px at 720 px, growing
/// with the panel (4.4 px at 1440p), and never below 2.2 logical px.
pub fn point_frac(h: f32, dpi: f32) -> f32 {
    let h = h.max(1.0);
    let px = (2.2 * h / 720.0).max(2.2 * dpi.clamp(0.5, 4.0));
    px / h
}

/// Ring ranges of the `live` slots that end at `cursor`.
#[allow(clippy::single_range_in_vec_init)]
pub fn live_ranges(cursor: usize, live: usize) -> Vec<std::ops::Range<u32>> {
    let live = live.min(POINT_CAP);
    if live == 0 {
        return Vec::new();
    }
    if live <= cursor {
        vec![(cursor - live) as u32..cursor as u32]
    } else {
        let start = POINT_CAP - (live - cursor);
        let mut v = vec![start as u32..POINT_CAP as u32];
        if cursor > 0 {
            v.push(0..cursor as u32);
        }
        v
    }
}

struct Recent {
    t: f64,
    pid: u32,
    cls: u8,
    origin: Origin,
    len: u8,
    data: [u8; bitfrost_core::PAYLOAD_SAMPLE_MAX],
}

struct TriGpu {
    points: crate::gpu::TrackedBuffer,
    /// Single cube (or the left, LAN cube of the split view) and the
    /// right, Internet cube.
    params: crate::gpu::TrackedBuffer,
    bg: wgpu::BindGroup,
    params_r: crate::gpu::TrackedBuffer,
    bg_r: wgpu::BindGroup,
    _axes_params: [crate::gpu::TrackedBuffer; 2],
    axes_bg: [wgpu::BindGroup; 2],
    axes_count: [u32; 2],
}

pub struct Trigram {
    pub cam: OrbitCam,
    pub filter: Filter,
    /// Pick id of the flow for [`Filter::Flow`].
    pub flow: u32,
    sampler: Sampler,
    pending: Vec<[u32; 4]>,
    cursor: usize,
    written: usize,
    recent: VecDeque<Recent>,
    pub stats: TriStats,
    /// Recent samples by class: all (filtered), LAN side, Internet side.
    pub mix: Mix,
    pub mix_lan: Mix,
    pub mix_inet: Mix,
    /// Two cubes side by side: LAN (unicast and multicast) left, Internet
    /// right (key D).
    pub split: bool,
    now: f64,
    gpu: TriGpu,
    /// Points written per upload (time of the upload, count), oldest
    /// first: only the ring range younger than [`FADE_S`] is drawn.
    batches: VecDeque<(f64, usize)>,
    /// Points still within [`FADE_S`] (the drawn range ends at `cursor`).
    live: usize,
    /// Point size as a share of the panel height (`set_view`).
    point_frac: f32,
    /// Samples per second the sampler lets through (quality preset).
    budget: f32,
    /// Seconds a point stays (quality preset; [`FADE_S`] at High).
    fade: f32,
}

fn pack_rgba(c: [f32; 4]) -> u32 {
    let b = |x: f32| (x.clamp(0.0, 1.0) * 255.0).round() as u32;
    b(c[0]) | b(c[1]) << 8 | b(c[2]) << 16 | b(c[3]) << 24
}

fn cube_pos(a: f32, b: f32, c: f32) -> Vec3 {
    (Vec3::new(a, b, c) / 255.0 - Vec3::splat(0.5)) * SIZE
}

fn box_edges(lo: f32, hi: f32, c: [f32; 4], dx: f32, v: &mut Vec<[u32; 4]>) {
    let p = |x: f32, y: f32, z: f32| cube_pos(x, y, z) + Vec3::new(dx, 0.0, 0.0);
    let corners = [
        p(lo, lo, lo),
        p(hi, lo, lo),
        p(lo, hi, lo),
        p(hi, hi, lo),
        p(lo, lo, hi),
        p(hi, lo, hi),
        p(lo, hi, hi),
        p(hi, hi, hi),
    ];
    let edges = [
        (0, 1),
        (2, 3),
        (4, 5),
        (6, 7),
        (0, 2),
        (1, 3),
        (4, 6),
        (5, 7),
        (0, 4),
        (1, 5),
        (2, 6),
        (3, 7),
    ];
    for (a, b) in edges {
        for q in [corners[a], corners[b]] {
            v.push([q.x.to_bits(), q.y.to_bits(), q.z.to_bits(), pack_rgba(c)]);
        }
    }
}

impl Trigram {
    /// Content box for automatic framing: the cube (or both cubes) with
    /// room for the axis names and region captions.
    pub fn content_bounds(&self) -> Option<(glam::Vec3, glam::Vec3)> {
        let h = SIZE * 0.5;
        let x = if self.split { SPLIT_X * SIZE + h } else { h };
        let m = 1.18;
        Some((
            glam::Vec3::new(-x, -h, -h) * m,
            glam::Vec3::new(x, h, h) * m,
        ))
    }

    pub fn new(ctx: &GpuCtx, shared: &GpuShared) -> Trigram {
        let d = &ctx.device;
        let points = gpu::storage_buffer(d, "trigram points", (POINT_CAP * 16) as u64);
        let params = gpu::uniform_buffer(d, "trigram params", 32);
        let bg = shared.s3_bind_group(d, &points, &params);
        let params_r = gpu::uniform_buffer(d, "trigram params (right)", 32);
        let bg_r = shared.s3_bind_group(d, &points, &params_r);
        // Region guides: the cube, the ASCII text sub-cube 0x20-0x7E and the
        // low-byte corner below 0x20 – once in the middle, once per cube
        // of the split view.
        let pl = shared.palette.color(VisualClass::Plain).linear();
        let guides = |dx: f32, ax: &mut Vec<[u32; 4]>| {
            box_edges(0.0, 255.0, [0.3, 0.42, 0.36, 0.45], dx, ax);
            box_edges(32.0, 126.0, [pl[0], pl[1], pl[2], 0.35], dx, ax);
            box_edges(0.0, LOW_MAX, [0.75, 0.62, 0.42, 0.40], dx, ax);
        };
        let mut single = Vec::new();
        guides(0.0, &mut single);
        let mut split = Vec::new();
        guides(-SPLIT_X, &mut split);
        guides(SPLIT_X, &mut split);
        let mk_axes = |ax: &[[u32; 4]], name: &str| {
            let buf = gpu::storage_buffer(d, name, (ax.len() * 16) as u64);
            ctx.queue.write_buffer(&buf, 0, bytemuck::cast_slice(ax));
            let params = gpu::uniform_buffer(d, name, 32);
            let ap: [u32; 8] = [ax.len() as u32, 0, 0, 0, 0, 0, 0, 0];
            ctx.queue
                .write_buffer(&params, 0, bytemuck::cast_slice(&ap));
            let bg = shared.s3_bind_group(d, &buf, &params);
            (params, bg)
        };
        let (ap0, abg0) = mk_axes(&single, "trigram axes");
        let (ap1, abg1) = mk_axes(&split, "trigram axes (split)");
        Trigram {
            // Corner 00 (bytes 0, 0, 0) in front, low; a, b, c run away from it.
            cam: OrbitCam::new(0.7 - std::f32::consts::PI, 0.42, DIST, Vec3::ZERO),
            filter: Filter::All,
            flow: 0,
            sampler: Sampler::new(SAMPLE_BUDGET),
            pending: Vec::new(),
            cursor: 0,
            written: 0,
            recent: VecDeque::new(),
            stats: TriStats::default(),
            mix: Mix::default(),
            mix_lan: Mix::default(),
            mix_inet: Mix::default(),
            split: false,
            now: 0.0,
            batches: VecDeque::new(),
            live: 0,
            point_frac: point_frac(720.0, 1.0),
            budget: SAMPLE_BUDGET,
            fade: FADE_S,
            gpu: TriGpu {
                points,
                params,
                bg,
                params_r,
                bg_r,
                axes_count: [single.len() as u32, split.len() as u32],
                _axes_params: [ap0, ap1],
                axes_bg: [abg0, abg1],
            },
        }
    }

    /// Single cube or two side by side (key D).
    pub fn set_split(&mut self, on: bool) {
        self.split = on;
        self.cam.set_home_dist(if on { SPLIT_DIST } else { DIST });
    }

    /// A payload sample; `origin` is its flow's far side (point colour,
    /// split side).
    pub fn ingest(&mut self, s: &PayloadSample, pid: u32, origin: Origin, now: f64) {
        let bytes = s.bytes();
        self.recent.push_back(Recent {
            t: now,
            pid,
            cls: s.class,
            origin,
            len: s.len,
            data: s.data,
        });
        if bytes.len() < 3 || !self.sampler.take(now) {
            return;
        }
        let pal = origin.color().index() as u32;
        let birth = (now as f32).to_bits();
        let w = s.class as u32 | (origin as u32) << 8;
        for t in bytes.windows(3) {
            let abc = t[0] as u32 | (t[1] as u32) << 8 | (t[2] as u32) << 16 | pal << 24;
            self.pending.push([abc, birth, pid, w]);
        }
    }

    pub fn tick(&mut self, now: f64) {
        self.now = now;
        self.sampler.idle(now);
        while self
            .recent
            .front()
            .is_some_and(|r| now - r.t > STATS_WINDOW_S)
        {
            self.recent.pop_front();
        }
        let (f, flow) = (self.filter, self.flow);
        self.stats = stats(
            self.recent
                .iter()
                .filter(|r| f.matches(r.cls, r.pid, flow))
                .map(|r| &r.data[..r.len as usize]),
        );
        let (mut all, mut lan, mut inet) = (Mix::default(), Mix::default(), Mix::default());
        for r in self.recent.iter().filter(|r| f.matches(r.cls, r.pid, flow)) {
            all.add(r.cls);
            match r.origin {
                Origin::Lan | Origin::Multicast => lan.add(r.cls),
                Origin::Internet => inet.add(r.cls),
                Origin::Unknown => {}
            }
        }
        (self.mix, self.mix_lan, self.mix_inet) = (all, lan, inet);
    }

    pub fn sampling(&self) -> u32 {
        self.sampler.n()
    }

    pub fn upload(&mut self, ctx: &GpuCtx) {
        let q = &ctx.queue;
        let mut pts = std::mem::take(&mut self.pending);
        if pts.len() > POINT_CAP {
            pts.drain(..pts.len() - POINT_CAP);
        }
        if !pts.is_empty() {
            self.batches.push_back((self.now, pts.len()));
        }
        let fade = self.fade as f64;
        while self.batches.front().is_some_and(|b| self.now - b.0 >= fade) {
            self.batches.pop_front();
        }
        self.live = self
            .batches
            .iter()
            .map(|b| b.1)
            .sum::<usize>()
            .min(POINT_CAP);
        let mut rest = &pts[..];
        while !rest.is_empty() {
            let n = rest.len().min(POINT_CAP - self.cursor);
            q.write_buffer(
                &self.gpu.points,
                (self.cursor * 16) as u64,
                bytemuck::cast_slice(&rest[..n]),
            );
            self.cursor = (self.cursor + n) % POINT_CAP;
            self.written = (self.written + n).min(POINT_CAP);
            rest = &rest[n..];
        }
        pts.clear();
        self.pending = pts;
        // u.w: side filter (0 all, 1 LAN, 2 Internet) | cube slot << 8
        // (0 middle, 1 left, 2 right).
        let p = |side: u32| -> [u32; 8] {
            [
                self.written as u32,
                self.filter.gpu(),
                self.flow,
                side | side << 8,
                SIZE.to_bits(),
                self.fade.to_bits(),
                (self.now as f32).to_bits(),
                self.point_frac.to_bits(),
            ]
        };
        let (left, right) = if self.split { (1, 2) } else { (0, 2) };
        q.write_buffer(&self.gpu.params, 0, bytemuck::cast_slice(&p(left)));
        q.write_buffer(&self.gpu.params_r, 0, bytemuck::cast_slice(&p(right)));
    }

    /// Axis names, region captions and the live caption (one label style,
    /// kept off the HUD and each other). The live caption goes first: it
    /// is the one that must find a place.
    pub fn labels(&self, out: &mut TextBatch, cx: &LabelCtx<'_>) {
        let fs = cx.font_size();
        let c = [0.62, 0.82, 0.68, 0.92];
        let tc = [0.55, 0.95, 0.6, 0.92];
        let lc = [0.95, 0.82, 0.6, 0.92];
        let fc = [0.62, 0.86, 0.95, 0.92];
        let head = [0.86, 0.95, 0.88, 0.96];
        let mut placer = cx.placer();
        let mut put = |p: Vec3, lines: &[(&str, [f32; 4])], out: &mut TextBatch| {
            let Some((x, y)) = cx.project(p) else { return };
            let (bw, bh) = labelstyle::measure(lines, fs);
            if let Some((lx, ly, _)) = placer.around(x, y, bw, bh, 2.0) {
                labelstyle::draw(out, cx.atlas, lx, ly, lines, fs);
            }
        };
        let ui = cx.ui;
        let off = |dx: f32| Vec3::new(dx, 0.0, 0.0);
        if self.split {
            for (dx, title, mix) in [
                (-SPLIT_X, ui.t("tri-side-lan"), &self.mix_lan),
                (SPLIT_X, ui.t("tri-side-internet"), &self.mix_inet),
            ] {
                let cap = caption(mix, ui);
                put(
                    cube_pos(128.0, 290.0, 128.0) + off(dx),
                    &[(title.as_str(), head), (cap.as_str(), c)],
                    out,
                );
            }
        } else {
            let cap = caption(&self.mix, ui);
            put(cube_pos(128.0, 300.0, 128.0), &[(cap.as_str(), head)], out);
        }
        let text = ui.t("tri-region-text");
        let low = ui.t("tri-region-low");
        let fog = ui.t("tri-region-fog");
        let dxs: &[f32] = if self.split { &[-SPLIT_X] } else { &[0.0] };
        for &dx in dxs {
            for (p, t, col) in [
                (cube_pos(126.0, 130.0, 126.0), text.as_str(), tc),
                (
                    cube_pos(LOW_MAX + 6.0, -8.0, LOW_MAX + 6.0),
                    low.as_str(),
                    lc,
                ),
                (cube_pos(255.0, 255.0, 255.0), fog.as_str(), fc),
                (cube_pos(275.0, 0.0, 0.0), "a", c),
                (cube_pos(0.0, 275.0, 0.0), "b", c),
                (cube_pos(0.0, 0.0, 275.0), "c", c),
                (cube_pos(-10.0, -10.0, -10.0), "00", c),
            ] {
                put(p + off(dx), &[(t, col)], out);
            }
        }
    }

    pub fn status(&self, ui: &Ui, probe_ratio: u32) -> String {
        let ent = match self.stats.entropy {
            Some(e) => format!("{e:.2}"),
            None => "–".into(),
        };
        let filter = ui.t(&format!("tri-filter-{}", self.filter.id()));
        let n = probe_ratio.max(1) * self.sampler.n();
        ui.ta(
            "tri-status",
            &[
                ("entropy", ent.as_str().into()),
                (
                    "printable",
                    format!("{:.0}", self.stats.printable * 100.0)
                        .as_str()
                        .into(),
                ),
                ("n", n.into()),
                ("filter", filter.as_str().into()),
            ],
        )
    }
}

impl Trigram {
    /// Instance ranges of the points younger than [`FADE_S`]: the ring slots
    /// just before `cursor` (two ranges when they wrap). Older slots are
    /// not drawn at all (on integrated GPUs every vertex counts).
    pub fn live_ranges(&self) -> Vec<std::ops::Range<u32>> {
        live_ranges(self.cursor, self.live)
    }

    /// Panel size in physical px and display scale factor: the point size.
    pub fn set_view(&mut self, w: f32, h: f32, dpi: f32) {
        let _ = w;
        self.point_frac = point_frac(h, dpi);
    }

    /// Point lifetime of the quality preset (seconds of real history).
    pub fn set_fade(&mut self, s: f32) {
        self.fade = s.clamp(1.0, 30.0);
    }

    /// Sampling budget (samples per second) of the quality preset.
    pub fn set_budget(&mut self, per_s: f32) {
        if per_s != self.budget {
            self.budget = per_s;
            self.sampler = Sampler::new(per_s);
        }
    }

    fn point_groups(&self) -> Vec<&wgpu::BindGroup> {
        if self.split {
            vec![&self.gpu.bg, &self.gpu.bg_r]
        } else {
            vec![&self.gpu.bg]
        }
    }
}

impl Draw3d for Trigram {
    fn draw(&self, rp: &mut wgpu::RenderPass<'_>, shared: &GpuShared) {
        let k = self.split as usize;
        rp.set_pipeline(&shared.axes_draw);
        rp.set_bind_group(1, &self.gpu.axes_bg[k], &[]);
        rp.draw(0..self.gpu.axes_count[k], 0..1);
        if self.live > 0 {
            rp.set_pipeline(&shared.trigram_draw);
            for bg in self.point_groups() {
                rp.set_bind_group(1, bg, &[]);
                for r in self.live_ranges() {
                    rp.draw(0..6, r);
                }
            }
        }
    }

    fn draw_pick(&self, rp: &mut wgpu::RenderPass<'_>, shared: &GpuShared) {
        if self.live > 0 {
            rp.set_pipeline(&shared.trigram_pick);
            for bg in self.point_groups() {
                rp.set_bind_group(1, bg, &[]);
                for r in self.live_ranges() {
                    rp.draw(0..6, r);
                }
            }
        }
    }
}

impl Scene for Trigram {
    fn name_key(&self) -> &'static str {
        "scene-trigram"
    }

    fn legend(&self) -> Vec<LegendItem> {
        trigram_legend()
    }
}

pub fn trigram_legend() -> Vec<LegendItem> {
    let fx = |e: TriElem| Element::Effect(e as u8);
    let item = |id: &str, icon, covers: Vec<Element>| LegendItem {
        section: Section::Trigram,
        title_key: format!("legend-tri-{id}-title"),
        body_key: format!("legend-tri-{id}-body"),
        icon,
        covers,
    };
    let o = |o: Origin, e: TriElem| item(o.id(), Icon::Points(o.color(), false), vec![fx(e)]);
    let mut v = vec![
        item(
            "point",
            Icon::Points(VisualClass::Tls, false),
            vec![fx(TriElem::Point), fx(TriElem::Fade)],
        ),
        item("cube", Icon::Cube, vec![fx(TriElem::Cube)]),
        item(
            "text",
            Icon::Points(VisualClass::Plain, true),
            vec![fx(TriElem::TextRegion)],
        ),
        item(
            "low",
            Icon::Points(VisualClass::Ssh, true),
            vec![fx(TriElem::LowRegion)],
        ),
        item(
            "fog",
            Icon::Points(VisualClass::Tls, false),
            vec![fx(TriElem::Fog)],
        ),
        item(
            "binary",
            Icon::Points(VisualClass::Broadcast, true),
            vec![fx(TriElem::Binary)],
        ),
        o(Origin::Lan, TriElem::OriginLan),
        o(Origin::Multicast, TriElem::OriginMulticast),
        o(Origin::Internet, TriElem::OriginInternet),
        o(Origin::Unknown, TriElem::OriginUnknown),
        item("caption", Icon::Badge("%"), vec![fx(TriElem::Caption)]),
        item("split", Icon::Badge("D"), vec![fx(TriElem::Split)]),
        item("filter", Icon::Badge("V"), vec![fx(TriElem::Filter)]),
        item(
            "stats",
            Icon::Badge("H"),
            vec![fx(TriElem::Entropy), fx(TriElem::PrintableShare)],
        ),
        item("sampling", Icon::Badge("1:N"), vec![fx(TriElem::Sampling)]),
    ];
    v.extend(hud_items());
    v.extend(panel_items());
    v
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn live_ranges_cover_the_newest_slots() {
        assert!(live_ranges(10, 0).is_empty());
        assert_eq!(live_ranges(10, 4), vec![6..10]);
        let cap = POINT_CAP as u32;
        assert_eq!(live_ranges(3, 5), vec![cap - 2..cap, 0..3]);
        assert_eq!(live_ranges(0, 5), vec![cap - 5..cap]);
        let all: u32 = live_ranges(7, POINT_CAP * 2)
            .iter()
            .map(|r| r.len() as u32)
            .sum();
        assert_eq!(all, cap);
    }

    #[test]
    fn points_grow_with_the_panel_and_the_display() {
        let px = |h: f32, dpi: f32| point_frac(h, dpi) * h;
        assert!((px(720.0, 1.0) - 2.2).abs() < 1e-4);
        assert!((px(1440.0, 1.0) - 4.4).abs() < 1e-4);
        // A small panel on a 200 % display: at least 2.2 logical px.
        assert!((px(400.0, 2.0) - 4.4).abs() < 1e-4);
        assert!(px(2160.0, 1.5) > px(1440.0, 1.5));
    }

    #[test]
    fn stats_tell_text_from_ciphertext() {
        let text = b"GET /index.html HTTP/1.1\r\nHost: example.org\r\nAccept: */*\r\n\r\n";
        let s = stats(std::iter::repeat_n(&text[..], 4));
        // CR LF lie outside the printable sub-cube 0x20-0x7E, so the
        // triples around the line ends do not count.
        assert!(s.printable > 0.75, "{s:?}");
        assert!(s.entropy.unwrap() < 5.0);
        let plain = b"the quick brown fox jumps over the lazy dog and keeps running far away";
        let s = stats(std::iter::once(&plain[..]));
        assert_eq!(s.printable, 1.0, "{s:?}");
        // A byte sequence that uses every value equally: 8 bits per byte.
        let all: Vec<u8> = (0..=255u8).collect();
        let s = stats(std::iter::once(&all[..]));
        assert!((s.entropy.unwrap() - 8.0).abs() < 1e-3);
        assert!(s.printable < 0.5);
        assert_eq!(stats(std::iter::empty()).entropy, None);
    }

    #[test]
    fn caption_puts_the_mix_into_numbers() {
        use crate::i18n::Lang;
        use crate::ui::{Privacy, Ui};
        let ui = Ui::new(Lang::En, Privacy::Office, Default::default());
        let mut m = Mix::default();
        assert_eq!(caption(&m, &ui), "no samples in the last second");
        for _ in 0..88 {
            m.add(class::ENCRYPTED);
        }
        for _ in 0..7 {
            m.add(class::PLAIN_TEXT);
        }
        for _ in 0..5 {
            m.add(class::PLAIN_BINARY);
        }
        assert_eq!(
            caption(&m, &ui),
            "88 % uniform: mostly encrypted · 7 % text · 5 % binary"
        );
        let mut m = Mix::default();
        for c in [
            class::PLAIN_TEXT,
            class::PLAIN_TEXT,
            class::COMPRESSED,
            class::UNKNOWN,
        ] {
            m.add(c);
        }
        assert_eq!(
            caption(&m, &ui),
            "50 % text: mixed · 25 % uniform · 25 % binary"
        );
        let mut m = Mix::default();
        for _ in 0..9 {
            m.add(class::MEDIA);
        }
        m.add(class::UNKNOWN_HIGH_ENTROPY);
        assert_eq!(caption(&m, &ui), "100 % uniform: mostly compressed");
    }

    #[test]
    fn origin_rides_with_the_point_and_splits_the_stats() {
        // The point layout the shader reads: class | origin << 8.
        let w = class::PLAIN_TEXT as u32 | (Origin::Internet as u32) << 8;
        assert_eq!(w & 0xff, 1);
        assert_eq!((w >> 8) & 0xff, 2);
    }

    #[test]
    fn filters_cycle_and_match() {
        assert_eq!(Filter::Compressed.next(false), Filter::All);
        assert_eq!(Filter::Compressed.next(true), Filter::Flow);
        assert!(Filter::Text.matches(class::PLAIN_TEXT, 1, 0));
        assert!(!Filter::Encrypted.matches(class::PLAIN_TEXT, 1, 0));
        assert!(Filter::Compressed.matches(class::MEDIA, 1, 0));
        assert!(Filter::Flow.matches(class::ENCRYPTED, 7, 7));
    }

    #[test]
    fn legend_covers_every_object_and_effect() {
        let all: Vec<Element> = TriElem::ALL
            .iter()
            .map(|&e| Element::Effect(e as u8))
            .collect();
        // Every origin has its colour with an entry.
        for o in Origin::ALL {
            let vc = o.color();
            assert!(
                trigram_legend()
                    .iter()
                    .any(|i| matches!(i.icon, Icon::Points(v, _) if v == vc)),
                "no point colour entry for {o:?}"
            );
        }
        crate::scene::assert_legend(&trigram_legend(), &all);
    }
}
