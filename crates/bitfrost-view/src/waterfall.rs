//! Waterfall (SCENES 3.1): a 3D spectrogram of the network, port × time.
//!
//! - X: port. Well-known services have fixed lanes on the left, every other
//!   port sits on a logarithmic scale to the right of them.
//! - Z: time. Every row is a quarter of a second; the newest row is at the
//!   back and the rows move toward the viewer (time is the axis of this
//!   scene, so it always flows – SCENES 0.1/3).
//! - Height: bytes in the cell (log scale), colour: the class with the most
//!   bytes in the cell.
//!
//! A port scan draws a diagonal ridge across the ports, a regular beacon a
//! row of dots on its lane, regular backups regular hills. Only cells with
//! traffic are drawn; the axes are static.

use std::collections::HashMap;

use bitfrost_core::{Event, VisualClass, classify, kind};
use glam::Vec3;

use crate::camera::OrbitCam;
use crate::gpu::{self, GpuCtx};
use crate::hud::TextBatch;
use crate::labelstyle::{self, LabelCtx};
use crate::renderer::{Draw3d, GpuShared};
use crate::scene::{
    Element, Icon, LegendItem, Scene, Section, class_items, hud_items, panel_items,
};
use crate::ui::Ui;

/// One row = this many seconds.
pub const ROW_SECONDS: f64 = 0.25;
/// Rows on screen (60 s).
pub const ROWS: usize = 240;
/// Well-known services with a fixed lane (left side, in this order).
pub const KNOWN: [(u16, &str); 15] = [
    (22, "ssh"),
    (53, "dns"),
    (67, "dhcp"),
    (80, "http"),
    (123, "ntp"),
    (443, "https"),
    (445, "smb"),
    (853, "dot"),
    (1194, "ovpn"),
    (1900, "ssdp"),
    (3389, "rdp"),
    (4500, "ipsec"),
    (5353, "mdns"),
    (8443, "https-alt"),
    (51820, "wg"),
];
/// Bins of the logarithmic port scale (ports 1..=65535).
pub const LOG_BINS: usize = 96;
/// Empty column between the lanes and the log scale.
const GAP: usize = 1;
pub const COLS: usize = KNOWN.len() + GAP + LOG_BINS;
/// Bytes per cell at full height (log scale from 1 B).
pub const FULL_BYTES: f64 = 1e7;

const WIDTH: f32 = 2.0;
const DEPTH: f32 = 1.7;
const HEIGHT: f32 = 0.45;

/// Objects and effects of the waterfall (legend coverage).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WfElem {
    Row,
    Height,
    Color,
    Lanes,
    LogPorts,
    Age,
    Axes,
    Scan,
    Beacon,
}

impl WfElem {
    pub const ALL: [WfElem; 9] = [
        WfElem::Row,
        WfElem::Height,
        WfElem::Color,
        WfElem::Lanes,
        WfElem::LogPorts,
        WfElem::Age,
        WfElem::Axes,
        WfElem::Scan,
        WfElem::Beacon,
    ];
}

/// Column of a port.
pub fn port_column(port: u16) -> usize {
    let port = if port == 68 { 67 } else { port };
    if let Some(i) = KNOWN.iter().position(|&(p, _)| p == port) {
        return i;
    }
    let t = (port.max(1) as f64).ln() / 65536f64.ln();
    KNOWN.len() + GAP + ((t * LOG_BINS as f64) as usize).min(LOG_BINS - 1)
}

/// The port an event belongs to: a well-known one if either side has it,
/// else the remote side's port. None for non-port traffic.
pub fn service_port(ev: &Event) -> Option<u16> {
    if !matches!(ev.kind, kind::TCP | kind::UDP) {
        return None;
    }
    let known = |p: u16| p == 68 || KNOWN.iter().any(|&(k, _)| k == p);
    if known(ev.dst_port) {
        return Some(ev.dst_port);
    }
    if known(ev.src_port) {
        return Some(ev.src_port);
    }
    Some(if ev.is_outbound() {
        ev.dst_port
    } else {
        ev.src_port
    })
}

/// Height (0..1) of a cell with `bytes`.
pub fn height(bytes: f64) -> f32 {
    if bytes <= 0.0 {
        0.0
    } else {
        ((1.0 + bytes).log10() / (1.0 + FULL_BYTES).log10()).clamp(0.02, 1.0) as f32
    }
}

#[derive(Clone, Copy, Default)]
struct Acc {
    bytes: f64,
    class_bytes: [f64; VisualClass::COUNT],
    top_pid: u32,
    top_bytes: f64,
}

struct WfGpu {
    cells: crate::gpu::TrackedBuffer,
    params: crate::gpu::TrackedBuffer,
    bg: wgpu::BindGroup,
    axes_params: crate::gpu::TrackedBuffer,
    axes_bg: wgpu::BindGroup,
    axes_count: u32,
}

/// The data of the waterfall: the last [`ROWS`] rows of the time axis and
/// the row being accumulated. A panel keeps one running while it shows
/// another scene (rc5), so opening the waterfall shows the real last 60 s
/// instead of an empty floor.
pub struct WfData {
    /// Current row (accumulating).
    acc: Vec<Acc>,
    flow_bytes: HashMap<(usize, u32), f64>,
    row_id: i64,
    head: usize,
    frac: f32,
    /// Peak bytes per cell in the visible window (HUD).
    row_peaks: Vec<f64>,
    /// Finished rows (ROWS × COLS cells, ring at `head`).
    grid: Vec<[u32; 4]>,
    /// Rows of `grid` changed since the last upload.
    dirty: Vec<usize>,
}

impl Default for WfData {
    fn default() -> Self {
        WfData {
            acc: vec![Acc::default(); COLS],
            flow_bytes: HashMap::new(),
            row_id: 0,
            head: 0,
            frac: 0.0,
            row_peaks: vec![0.0; ROWS],
            grid: vec![[0u32; 4]; ROWS * COLS],
            dirty: Vec::new(),
        }
    }
}

impl WfData {
    pub fn ingest(&mut self, ev: &Event, pid: u32) {
        let Some(port) = service_port(ev) else {
            return;
        };
        let col = port_column(port);
        let b = ev.bytes() as f64;
        let a = &mut self.acc[col];
        a.bytes += b;
        a.class_bytes[classify(ev).index()] += b;
        let fb = self.flow_bytes.entry((col, pid)).or_insert(0.0);
        *fb += b;
        if *fb > a.top_bytes || (*fb == a.top_bytes && pid < a.top_pid) {
            a.top_bytes = *fb;
            a.top_pid = pid;
        }
    }

    /// Advance the time axis to `now` (panel simulation time). A finished
    /// row keeps everything it accumulated (also events of this frame).
    pub fn tick(&mut self, now: f64) {
        let id = (now / ROW_SECONDS).floor() as i64;
        if id > self.row_id {
            let done = self.row_cells();
            let h = self.head;
            self.grid[h * COLS..(h + 1) * COLS].copy_from_slice(&done);
            self.dirty.push(h);
            let steps = (id - self.row_id).min(ROWS as i64) as usize;
            for _ in 0..steps {
                self.head = (self.head + 1) % ROWS;
                self.row_peaks[self.head] = 0.0;
                let h = self.head;
                self.grid[h * COLS..(h + 1) * COLS].fill([0; 4]);
                self.dirty.push(h);
            }
            self.acc.iter_mut().for_each(|a| *a = Acc::default());
            self.flow_bytes.clear();
            self.row_id = id;
        }
        self.frac = ((now / ROW_SECONDS) - id as f64).clamp(0.0, 1.0) as f32;
        self.row_peaks[self.head] = self.acc.iter().map(|a| a.bytes).fold(0.0, f64::max);
    }

    fn row_cells(&self) -> Vec<[u32; 4]> {
        self.acc
            .iter()
            .map(|a| {
                let mut best = 0usize;
                for (i, &b) in a.class_bytes.iter().enumerate() {
                    if b > a.class_bytes[best] {
                        best = i;
                    }
                }
                [height(a.bytes).to_bits(), best as u32, a.top_pid, 0]
            })
            .collect()
    }

    /// Rows of the window that hold data (tests, HUD).
    pub fn rows_with_data(&self) -> usize {
        (0..ROWS)
            .filter(|r| {
                self.grid[r * COLS..(r + 1) * COLS]
                    .iter()
                    .any(|c| f32::from_bits(c[0]) > 0.0)
            })
            .count()
    }
}

pub struct Waterfall {
    pub cam: OrbitCam,
    data: Box<WfData>,
    /// The whole grid goes to the GPU at the next upload (history handed
    /// over from the panel).
    full_upload: bool,
    gpu: WfGpu,
}

fn pack_rgba(c: [f32; 4]) -> u32 {
    let b = |x: f32| (x.clamp(0.0, 1.0) * 255.0).round() as u32;
    b(c[0]) | b(c[1]) << 8 | b(c[2]) << 16 | b(c[3]) << 24
}

fn col_x(col: f32) -> f32 {
    (col / (COLS - 1) as f32 - 0.5) * WIDTH
}

/// Static axes: front and back edges, sides, lane ticks, decade ticks, the
/// separator between lanes and the log scale.
fn axes() -> Vec<[u32; 4]> {
    let mut v = Vec::new();
    let mut line = |a: Vec3, b: Vec3, c: [f32; 4]| {
        for p in [a, b] {
            v.push([p.x.to_bits(), p.y.to_bits(), p.z.to_bits(), pack_rgba(c)]);
        }
    };
    let (hw, hd) = (WIDTH * 0.5, DEPTH * 0.5);
    let edge = [0.25, 0.45, 0.32, 0.5];
    let dim = [0.2, 0.35, 0.25, 0.3];
    line(Vec3::new(-hw, 0.0, hd), Vec3::new(hw, 0.0, hd), edge);
    line(Vec3::new(-hw, 0.0, -hd), Vec3::new(hw, 0.0, -hd), dim);
    line(Vec3::new(-hw, 0.0, -hd), Vec3::new(-hw, 0.0, hd), dim);
    line(Vec3::new(hw, 0.0, -hd), Vec3::new(hw, 0.0, hd), dim);
    let sep = col_x(KNOWN.len() as f32 + GAP as f32 * 0.5 - 0.5);
    line(Vec3::new(sep, 0.0, -hd), Vec3::new(sep, 0.0, hd), dim);
    for i in 0..KNOWN.len() {
        let x = col_x(i as f32);
        line(Vec3::new(x, 0.0, hd), Vec3::new(x, 0.0, hd + 0.03), edge);
    }
    for p in [1u16, 10, 100, 1000, 10000] {
        let x = col_x(port_column(p.max(2)) as f32);
        line(Vec3::new(x, 0.0, hd), Vec3::new(x, 0.0, hd + 0.05), edge);
    }
    v
}

impl Waterfall {
    pub fn new(ctx: &GpuCtx, shared: &GpuShared) -> Waterfall {
        let d = &ctx.device;
        let cells = gpu::storage_buffer(d, "waterfall cells", (ROWS * COLS * 16) as u64);
        let params = gpu::uniform_buffer(d, "waterfall params", 32);
        let bg = shared.s3_bind_group(d, &cells, &params);
        let ax = axes();
        let axes_buf = gpu::storage_buffer(d, "waterfall axes", (ax.len() * 16).max(16) as u64);
        ctx.queue
            .write_buffer(&axes_buf, 0, bytemuck::cast_slice(&ax));
        let axes_params = gpu::uniform_buffer(d, "waterfall axes params", 32);
        let ap: [u32; 8] = [ax.len() as u32, 0, 0, 0, 0, 0, 0, 0];
        ctx.queue
            .write_buffer(&axes_params, 0, bytemuck::cast_slice(&ap));
        let axes_bg = shared.s3_bind_group(d, &axes_buf, &axes_params);
        Waterfall {
            cam: OrbitCam::new(0.0, 0.8, 2.9, Vec3::new(0.0, 0.05, 0.1)),
            data: Box::default(),
            full_upload: false,
            gpu: WfGpu {
                cells,
                params,
                bg,
                axes_params,
                axes_bg,
                axes_count: ax.len() as u32,
            },
        }
    }

    pub fn ingest(&mut self, ev: &Event, pid: u32) {
        self.data.ingest(ev, pid);
    }

    /// Advance the time axis to `now` (panel simulation time).
    pub fn tick(&mut self, now: f64) {
        self.data.tick(now);
    }

    /// Take over the history the panel kept while another scene was shown.
    pub fn set_data(&mut self, data: Box<WfData>) {
        self.data = data;
        self.full_upload = true;
    }

    /// Hand the history back (the panel keeps it running).
    pub fn take_data(&mut self) -> Box<WfData> {
        std::mem::take(&mut self.data)
    }

    pub fn data(&self) -> &WfData {
        &self.data
    }

    pub fn upload(&mut self, ctx: &GpuCtx) {
        let q = &ctx.queue;
        let d = &mut self.data;
        if std::mem::take(&mut self.full_upload) {
            q.write_buffer(&self.gpu.cells, 0, bytemuck::cast_slice(&d.grid));
            d.dirty.clear();
        }
        for r in std::mem::take(&mut d.dirty) {
            q.write_buffer(
                &self.gpu.cells,
                (r * COLS * 16) as u64,
                bytemuck::cast_slice(&d.grid[r * COLS..(r + 1) * COLS]),
            );
        }
        q.write_buffer(
            &self.gpu.cells,
            (d.head * COLS * 16) as u64,
            bytemuck::cast_slice(&d.row_cells()),
        );
        let p: [u32; 8] = [
            COLS as u32,
            ROWS as u32,
            d.head as u32,
            0,
            WIDTH.to_bits(),
            DEPTH.to_bits(),
            HEIGHT.to_bits(),
            d.frac.to_bits(),
        ];
        q.write_buffer(&self.gpu.params, 0, bytemuck::cast_slice(&p));
        let _ = &self.gpu.axes_params;
    }

    /// Lane names and decade labels at the front edge, axis names (one
    /// label style; a label that would touch another or the HUD is left
    /// out).
    pub fn labels(&self, out: &mut TextBatch, cx: &LabelCtx<'_>) {
        let fs = cx.font_size();
        let c = [0.62, 0.82, 0.68, 0.92];
        let hd = DEPTH * 0.5;
        let mut placer = cx.placer();
        let put = |out: &mut TextBatch,
                   placer: &mut labelstyle::Placer,
                   p: Vec3,
                   text: &str,
                   centred: bool| {
            let Some((x, y)) = cx.project(p) else { return };
            let lines = [(text, c)];
            let (bw, bh) = labelstyle::measure(&lines, fs);
            let lx = if centred { x - bw * 0.5 } else { x };
            if let Some((lx, ly)) = placer.place([(lx, y), (lx, y + bh * 0.6)], bw, bh) {
                labelstyle::draw(out, cx.atlas, lx, ly, &lines, fs);
            }
        };
        let port = cx.ui.t("wf-axis-port");
        put(out, &mut placer, Vec3::new(0.0, 0.0, hd + 0.2), &port, true);
        let time = cx.ui.t("wf-axis-time");
        put(
            out,
            &mut placer,
            Vec3::new(WIDTH * 0.5 + 0.08, 0.0, 0.0),
            &time,
            false,
        );
        // Lane names: at the front edge where there is room; one that
        // would touch the ticker, another HUD box or a neighbour moves to
        // the back edge, then further out with a leader line. Hidden only
        // when there is no free place at all.
        let mut moved: Vec<(usize, &str)> = Vec::new();
        for (i, (_, name)) in KNOWN.iter().enumerate() {
            let Some((x, y)) = cx.project(Vec3::new(col_x(i as f32), 0.0, hd + 0.06)) else {
                moved.push((i, name));
                continue;
            };
            let lines = [(*name, c)];
            let (bw, bh) = labelstyle::measure(&lines, fs);
            match placer.place([(x - bw * 0.5, y), (x - bw * 0.5, y + bh * 0.6)], bw, bh) {
                Some((lx, ly)) => labelstyle::draw(out, cx.atlas, lx, ly, &lines, fs),
                None => moved.push((i, name)),
            }
        }
        for (i, name) in moved {
            let lines = [(name, c)];
            let (bw, bh) = labelstyle::measure(&lines, fs);
            let front = cx.project(Vec3::new(col_x(i as f32), 0.0, hd + 0.06));
            let back = cx.project(Vec3::new(col_x(i as f32), 0.0, -hd - 0.06));
            if let Some((x, y)) = back
                && let Some((lx, ly)) =
                    placer.place([(x - bw * 0.5, y - bh * 1.1), (x - bw * 0.5, y)], bw, bh)
            {
                labelstyle::draw(out, cx.atlas, lx, ly, &lines, fs);
                continue;
            }
            for (ax, ay) in [front, back].into_iter().flatten() {
                if let Some((lx, ly, _)) = placer.around(ax, ay, bw, bh, 6.0) {
                    labelstyle::leader(out, ax, ay, [lx, ly, bw, bh]);
                    labelstyle::draw(out, cx.atlas, lx, ly, &lines, fs);
                    break;
                }
            }
        }
        for (p, label) in [(10u16, "10"), (100, "100"), (1000, "1k"), (10000, "10k")] {
            put(
                out,
                &mut placer,
                Vec3::new(col_x(port_column(p) as f32), 0.0, hd + 0.08),
                label,
                true,
            );
        }
    }

    /// HUD line: window, row length, peak.
    pub fn status(&self, ui: &Ui) -> String {
        let peak = self.data.row_peaks.iter().copied().fold(0.0, f64::max);
        ui.ta(
            "wf-status",
            &[
                ("seconds", ((ROWS as f64 * ROW_SECONDS) as u32).into()),
                ("row", format!("{ROW_SECONDS}").as_str().into()),
                ("peak", crate::infocard::bytes(peak as u64).as_str().into()),
            ],
        )
    }
}

impl Draw3d for Waterfall {
    fn draw(&self, rp: &mut wgpu::RenderPass<'_>, shared: &GpuShared) {
        rp.set_pipeline(&shared.axes_draw);
        rp.set_bind_group(1, &self.gpu.axes_bg, &[]);
        rp.draw(0..self.gpu.axes_count, 0..1);
        rp.set_pipeline(&shared.waterfall_draw);
        rp.set_bind_group(1, &self.gpu.bg, &[]);
        rp.draw(0..((COLS - 1) * 2) as u32, 0..ROWS as u32);
    }

    fn draw_pick(&self, rp: &mut wgpu::RenderPass<'_>, shared: &GpuShared) {
        rp.set_pipeline(&shared.waterfall_pick);
        rp.set_bind_group(1, &self.gpu.bg, &[]);
        rp.draw(0..((COLS - 1) * 2) as u32, 0..ROWS as u32);
    }
}

impl Scene for Waterfall {
    fn name_key(&self) -> &'static str {
        "scene-waterfall"
    }

    fn legend(&self) -> Vec<LegendItem> {
        waterfall_legend()
    }
}

pub fn waterfall_legend() -> Vec<LegendItem> {
    let fx = |e: WfElem| Element::Effect(e as u8);
    let item = |id: &str, icon, covers: Vec<Element>| LegendItem {
        section: Section::Waterfall,
        title_key: format!("legend-wf-{id}-title"),
        body_key: format!("legend-wf-{id}-body"),
        icon,
        covers,
    };
    let mut v = vec![
        item(
            "row",
            Icon::Ridge(VisualClass::Tls),
            vec![fx(WfElem::Row), fx(WfElem::Height)],
        ),
        item(
            "color",
            Icon::Ridge(VisualClass::Quic),
            vec![fx(WfElem::Color)],
        ),
        item(
            "lanes",
            Icon::Lanes,
            vec![fx(WfElem::Lanes), fx(WfElem::Axes)],
        ),
        item("log", Icon::Lanes, vec![fx(WfElem::LogPorts)]),
        item(
            "age",
            Icon::Ridge(VisualClass::Plain),
            vec![fx(WfElem::Age)],
        ),
        item("scan", Icon::Diagonal, vec![fx(WfElem::Scan)]),
        item("beacon", Icon::Dots, vec![fx(WfElem::Beacon)]),
    ];
    v.extend(class_items());
    v.extend(hud_items());
    v.extend(panel_items());
    v
}

#[cfg(test)]
mod tests {
    use super::*;
    use bitfrost_core::flags;

    #[test]
    fn known_lanes_left_log_scale_right() {
        assert_eq!(port_column(22), 0);
        assert_eq!(port_column(68), port_column(67));
        let a = port_column(1000);
        let b = port_column(20000);
        assert!(a >= KNOWN.len() + GAP && b > a && b < COLS);
        // Log scale: 1..10 gets as much room as 1000..10000.
        let d1 = port_column(9) - port_column(2);
        let d2 = port_column(9000) - port_column(2000);
        assert!((d1 as i32 - d2 as i32).abs() <= 2);
    }

    #[test]
    fn service_port_prefers_known_then_remote() {
        let mut ev = Event {
            kind: kind::TCP,
            src_port: 51000,
            dst_port: 443,
            flags: flags::OUT,
            ..Default::default()
        };
        assert_eq!(service_port(&ev), Some(443));
        ev.dst_port = 7777;
        assert_eq!(service_port(&ev), Some(7777));
        ev.flags = 0;
        assert_eq!(service_port(&ev), Some(51000));
        ev.kind = kind::ARP;
        assert_eq!(service_port(&ev), None);
    }

    #[test]
    fn history_keeps_every_row_of_the_window() {
        let ev = Event {
            kind: kind::TCP,
            src_port: 51000,
            dst_port: 443,
            flags: flags::OUT,
            len: 1200,
            ..Default::default()
        };
        let mut d = WfData::default();
        // 90 s of steady traffic at 30 fps: the whole 60 s window is full
        // (the newest row is still accumulating).
        for f in 0..2700 {
            d.ingest(&ev, 7);
            d.tick(f as f64 / 30.0);
        }
        assert_eq!(d.rows_with_data(), ROWS - 1);
        // Silence for 30 s: half the window empties, the rest stays.
        for f in 2700..3600 {
            d.tick(f as f64 / 30.0);
        }
        let n = d.rows_with_data();
        assert!((ROWS / 2 - 2..=ROWS / 2 + 1).contains(&n), "{n}");
        // An event in the frame where a row ends belongs to that row.
        let mut d = WfData::default();
        d.tick(0.0);
        d.ingest(&ev, 7);
        d.tick(ROW_SECONDS + 0.01);
        assert_eq!(d.rows_with_data(), 1);
    }

    #[test]
    fn height_is_log_and_zero_means_nothing() {
        assert_eq!(height(0.0), 0.0);
        assert!(height(60.0) > 0.0 && height(60.0) < height(6000.0));
        assert_eq!(height(1e12), 1.0);
    }

    #[test]
    fn legend_covers_every_object_and_effect() {
        let mut all: Vec<Element> = WfElem::ALL
            .iter()
            .map(|&e| Element::Effect(e as u8))
            .collect();
        all.extend(VisualClass::ALL.iter().map(|&c| Element::Class(c)));
        crate::scene::assert_legend(&waterfall_legend(), &all);
    }
}
