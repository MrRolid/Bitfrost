//! `bitfrost snapshot` (SPEC 9.4): render N frames offscreen (wgpu without a
//! window) from the deterministic demo generator or a pcap replay and save
//! the last one as PNG. Used for self-checks on machines without a display
//! and in CI.

use std::path::PathBuf;
use std::time::Instant;

use anyhow::{Result, bail};
use bitfrost_probe::replay::{ReplayOptions, SyncReplay};
use bitfrost_probe::synth::{DemoOptions, DemoProfile, SyncDemo};

use crate::capture::{self, ImageStats, OFFSCREEN_FORMAT};
use crate::gpu::GpuCtx;
use crate::panel::{PaneConfig, SceneKind};
use crate::{Action, ViewOptions, Viewer};

/// Where the snapshot's events come from.
#[derive(Clone, Debug, Default)]
pub enum SnapshotSource {
    /// Deterministic synthetic generator (seed and intensity from the options).
    #[default]
    Demo,
    /// pcap/pcapng file through the real classifier, looped.
    Replay { path: PathBuf, speed: f64 },
}

#[derive(Clone, Debug)]
pub struct SnapshotOptions {
    pub source: SnapshotSource,
    pub scene: String,
    pub width: u32,
    pub height: u32,
    pub frames: u32,
    pub fps: f32,
    pub out: PathBuf,
    pub seed: u64,
    pub intensity: f32,
    /// Demo traffic level 0..=3 (0 = silence test).
    pub traffic: u8,
    /// After the last frame render one more simulated second and compare
    /// (SCENES 0.1, silence test): a still picture must not change.
    pub check_still: bool,
    /// Demo: wide port scans (`--scan`, office profile).
    pub scan: bool,
    /// Demo profile (`--profile`).
    pub profile: DemoProfile,
    /// Read back every frame and count lit pixels outside the projected
    /// content box of the first panel (labels and HUD excluded): a vertex
    /// gone astray draws a streak across the panel (rc5).
    pub stray_check: bool,
    /// Press Space before this frame (bullet time around the frozen moment).
    pub freeze_at: Option<u32>,
    /// Click at (frame, x, y) – opens the info card of the object there.
    pub click: Option<(u32, f32, f32)>,
    /// Also save every `.1`-th frame from frame `.0` on as
    /// `<out>-<frame>.png` (an animation for the README).
    pub sequence: Option<(u32, u32)>,
    pub view: ViewOptions,
    /// Open the launcher menu on this page before the first frame.
    pub menu: Option<crate::menu::Page>,
    /// `--mode --gateway --local-net` for a replay source (rc7).
    pub capture: bitfrost_core::netmodel::NetConfig,
    /// Check the labels against each other and the HUD after every frame,
    /// not only the last (burn-in shifts, v0.11).
    pub labels_every_frame: bool,
}

impl SnapshotOptions {
    /// Defaults for a demo snapshot of `scene` (tests).
    pub fn demo(
        scene: &str,
        out: PathBuf,
        width: u32,
        height: u32,
        frames: u32,
    ) -> SnapshotOptions {
        SnapshotOptions {
            source: SnapshotSource::Demo,
            scene: scene.into(),
            width,
            height,
            frames,
            fps: 30.0,
            out,
            seed: 7,
            intensity: 1.0,
            traffic: 2,
            check_still: false,
            scan: false,
            profile: DemoProfile::Office,
            stray_check: false,
            freeze_at: None,
            menu: None,
            capture: Default::default(),
            click: None,
            sequence: None,
            view: ViewOptions::default(),
            labels_every_frame: false,
        }
    }
}

pub struct SnapshotReport {
    pub path: PathBuf,
    pub adapter: String,
    pub frames: u32,
    pub sim_seconds: f64,
    pub wall_seconds: f64,
    pub stats: ImageStats,
    pub events: u64,
    pub particles: (u32, u32, u32),
    /// With `check_still`: pixels that differ between the last frame and the
    /// frame one simulated second later.
    pub still_diff: Option<u64>,
    /// Info card lines after the click (label, value).
    pub card: Option<Vec<(String, String)>>,
    /// With `stray_check`: most lit pixels outside the content box in one
    /// frame, and that frame.
    pub stray: Option<(u64, u32)>,
    /// Scene labels of the last frame and where they cover each other or
    /// the HUD (empty = none).
    pub labels: usize,
    pub label_overlaps: Vec<String>,
    /// The label boxes and the HUD boxes (name, area) of the last frame,
    /// window px.
    pub label_boxes: Vec<[f32; 4]>,
    pub hud_boxes: Vec<(String, [f32; 4])>,
    /// Median wall-clock time of one frame (render + wait for the GPU) over
    /// the second half of the run, and the median GPU time from timestamp
    /// queries (None if the adapter has none).
    pub frame_ms: f64,
    pub gpu_ms: Option<f64>,
    /// Label font size of the last frame (px).
    pub label_px: f32,
    /// With `menu`: texts and boxes of the last frame that reach outside
    /// the window (0 = the menu fits).
    pub menu_outside: Option<usize>,
    /// The launcher menu was open over the dimmed background in the first
    /// rendered frame.
    pub menu_first_frame: bool,
}

fn median(v: &mut [f64]) -> f64 {
    if v.is_empty() {
        return 0.0;
    }
    v.sort_by(f64::total_cmp);
    v[v.len() / 2]
}

pub fn run_snapshot(opts: &SnapshotOptions) -> Result<SnapshotReport> {
    let kind = match SceneKind::parse(&opts.scene) {
        Ok(k) => k,
        Err(true) => bail!(
            "scene '{}' is planned but not implemented yet (available: rain, waterfall, trigram, planetarium, collider, yggdrasil, flocks)",
            opts.scene
        ),
        Err(false) => bail!(
            "unknown scene '{}' (available: rain, waterfall, trigram, planetarium, collider, yggdrasil, flocks)",
            opts.scene
        ),
    };
    if opts.width == 0 || opts.height == 0 || opts.width > 8192 || opts.height > 8192 {
        bail!("invalid size {}x{}", opts.width, opts.height);
    }
    let started = Instant::now();
    let ctx = GpuCtx::headless()?;
    let adapter = format!(
        "{} ({:?}, {:?})",
        ctx.info.name, ctx.info.backend, ctx.info.device_type
    );
    let mut view = opts.view.clone();
    if view.layout.panes.is_empty() {
        view.layout.panes.push(PaneConfig {
            source: None,
            scene: kind,
        });
    }
    let mut viewer = Viewer::new(ctx, OFFSCREEN_FORMAT, opts.width, opts.height, view);
    viewer.set_sync_glyphs();
    viewer.present_mode = "offscreen".into();
    let tex = capture::offscreen_target(&viewer.ctx, opts.width, opts.height, OFFSCREEN_FORMAT);
    let target = tex.create_view(&wgpu::TextureViewDescriptor {
        label: Some("snapshot target view"),
        ..Default::default()
    });

    let (mut advance, mut feed): (Box<dyn FnMut(u64)>, _) = match &opts.source {
        SnapshotSource::Demo => {
            let (mut demo, feed) = SyncDemo::open(&DemoOptions {
                profile: opts.profile,
                seed: opts.seed,
                intensity: opts.intensity,
                traffic: opts.traffic,
                scan: opts.scan,
            });
            (Box::new(move |t| demo.advance_to(t)), feed)
        }
        SnapshotSource::Replay { path, speed } => {
            let mut ro = ReplayOptions {
                speed: *speed,
                looped: true,
                ..Default::default()
            };
            ro.watch.capture = opts.capture.clone();
            let (mut rep, feed) = SyncReplay::open(path, ro)?;
            (Box::new(move |t| rep.advance_to(t)), feed)
        }
    };
    let dt = 1.0 / opts.fps.max(1.0) as f64;
    let frames = opts.frames.max(1);
    let mut card = None;
    let mut stray: Option<(u64, u32)> = None;
    let mut frame_ms = Vec::new();
    let mut menu_first_frame = false;
    let mut gpu_ms = Vec::new();
    let mut every_frame: Vec<String> = Vec::new();
    let mut prev_boxes: Vec<(String, [f32; 4])> = Vec::new();
    let mut prev_shift = [0.0f32; 2];
    for i in 1..=frames {
        let f0 = std::time::Instant::now();
        if opts.freeze_at == Some(i) {
            viewer.apply(Action::ToggleFreeze);
        }
        if i == 1
            && let Some(p) = opts.menu
        {
            viewer.open_menu_page(p);
        }
        let t = i as f64 * dt;
        advance((t * 1e9) as u64);
        viewer.frame(&mut feed, dt, t, &target);
        if i == 1 {
            menu_first_frame = viewer.menu_shown();
        }
        if let Some((f, x, y)) = opts.click
            && f == i
        {
            viewer.click(x, y);
            card = viewer.card_lines(t);
        }
        if opts.stray_check {
            let rgba =
                capture::read_rgba(&viewer.ctx, &tex, opts.width, opts.height, OFFSCREEN_FORMAT)?;
            let n = viewer.stray_pixels(&rgba, opts.width, opts.height);
            if stray.is_none_or(|(m, _)| n > m) {
                stray = Some((n, i));
            }
        }
        if let Some((from, every)) = opts.sequence
            && i >= from
            && (i - from) % every.max(1) == 0
        {
            let rgba =
                capture::read_rgba(&viewer.ctx, &tex, opts.width, opts.height, OFFSCREEN_FORMAT)?;
            let mut p = opts.out.clone().into_os_string();
            p.push(format!("-{i:05}.png"));
            capture::write_png(std::path::Path::new(&p), opts.width, opts.height, &rgba)?;
        }
        if opts.labels_every_frame && i < frames {
            // Labels are placed before the HUD of the same frame: they
            // avoid the last frame's boxes, moved by the burn-in shift. A
            // box that appeared, grew or moved for another reason this
            // frame is avoided from the next frame on (as before burn-in
            // protection), so here only the boxes the shift alone moved
            // are checked (the last frame checks everything).
            let (labels, _) = viewer.label_report();
            let hud = viewer.hud_boxes();
            let shift = viewer.hud_shift();
            let (dx, dy) = (shift[0] - prev_shift[0], shift[1] - prev_shift[1]);
            let same = |n: &str, b: &[f32; 4]| {
                prev_boxes.iter().any(|(pn, pb): &(String, [f32; 4])| {
                    pn == n
                        && (pb[0] + dx - b[0]).abs() < 0.01
                        && (pb[1] + dy - b[1]).abs() < 0.01
                        && (pb[2] - b[2]).abs() < 0.01
                        && (pb[3] - b[3]).abs() < 0.01
                })
            };
            let shrink = |b: [f32; 4]| [b[0] + 0.5, b[1] + 0.5, b[2] - 1.0, b[3] - 1.0];
            for (k, a) in labels.iter().enumerate() {
                for b in &labels[k + 1..] {
                    if crate::labelstyle::overlaps(shrink(*a), shrink(*b)) {
                        every_frame.push(format!("frame {i}: label {a:?} covers label {b:?}"));
                    }
                }
                for (n, b) in hud.iter().filter(|(n, b)| same(n, b)) {
                    if crate::labelstyle::overlaps(shrink(*a), *b) {
                        every_frame.push(format!("frame {i}: label {a:?} covers {n} {b:?}"));
                    }
                }
            }
            every_frame.truncate(64);
            prev_boxes = hud;
            prev_shift = shift;
        }
        // Keep the queue bounded on slow (software) adapters.
        let _ = viewer.ctx.device.poll(wgpu::PollType::wait_indefinitely());
        if i > frames / 2 {
            frame_ms.push(f0.elapsed().as_secs_f64() * 1e3);
            if let Some(g) = viewer.gpu_ms() {
                gpu_ms.push(g as f64);
            }
        }
    }
    let (label_boxes, mut label_overlaps) = viewer.label_report();
    label_overlaps.splice(0..0, every_frame);
    let hud_boxes = viewer.hud_boxes();
    let mut rgba =
        capture::read_rgba(&viewer.ctx, &tex, opts.width, opts.height, OFFSCREEN_FORMAT)?;
    let mut still_diff = None;
    let mut sim_frames = frames;
    if opts.check_still {
        let extra = (1.0 / dt).round().max(1.0) as u32;
        for i in 1..=extra {
            let t = (frames + i) as f64 * dt;
            advance((t * 1e9) as u64);
            viewer.frame(&mut feed, dt, t, &target);
            let _ = viewer.ctx.device.poll(wgpu::PollType::wait_indefinitely());
        }
        sim_frames += extra;
        let later =
            capture::read_rgba(&viewer.ctx, &tex, opts.width, opts.height, OFFSCREEN_FORMAT)?;
        let diff = rgba
            .as_chunks::<4>()
            .0
            .iter()
            .zip(later.as_chunks::<4>().0.iter())
            .filter(|(a, b)| a != b)
            .count() as u64;
        still_diff = Some(diff);
        if diff > 0 {
            // Keep the earlier frame next to the output for comparison.
            let mut before = opts.out.clone().into_os_string();
            before.push(".pred.png");
            capture::write_png(
                std::path::Path::new(&before),
                opts.width,
                opts.height,
                &rgba,
            )?;
        }
        rgba = later;
    }
    capture::write_png(&opts.out, opts.width, opts.height, &rgba)?;
    Ok(SnapshotReport {
        path: opts.out.clone(),
        adapter,
        frames: sim_frames,
        sim_seconds: sim_frames as f64 * dt,
        wall_seconds: started.elapsed().as_secs_f64(),
        stats: capture::image_stats(&rgba),
        events: feed.counters.snapshot().events_total,
        particles: viewer.live_particles(),
        still_diff,
        card,
        stray,
        labels: label_boxes.len(),
        label_overlaps,
        label_px: viewer.label_px(),
        menu_outside: opts.menu.map(|_| viewer.items_outside()),
        menu_first_frame,
        label_boxes,
        hud_boxes,
        frame_ms: median(&mut frame_ms),
        gpu_ms: (!gpu_ms.is_empty()).then(|| median(&mut gpu_ms)),
    })
}
