//! Truthfulness (SPEC 3.0, SCENES 0.1) as automated checks:
//! - silence test: with no traffic the picture comes to rest within 10 s of
//!   simulated time and then two frames are pixel-identical;
//! - same input twice gives the same picture.
//!
//! For every scene (rain, waterfall, trigram cube, planetarium, collision
//! detector, Yggdrasil, flocks, topology map), plus bullet time and the info card.
//!
//! Needs a wgpu adapter (llvmpipe is enough); without one the tests say so
//! and pass, like the other GPU self-checks.

use std::path::PathBuf;

use bitfrost_view::{SnapshotOptions, run_snapshot};

fn tmp(name: &str) -> PathBuf {
    std::env::temp_dir().join(format!("bitfrost-truth-{}-{name}.png", std::process::id()))
}

fn opts(out: PathBuf, traffic: u8, frames: u32, check_still: bool) -> SnapshotOptions {
    scene_opts("rain", out, traffic, frames, check_still)
}

fn scene_opts(
    scene: &str,
    out: PathBuf,
    traffic: u8,
    frames: u32,
    check_still: bool,
) -> SnapshotOptions {
    let mut o = SnapshotOptions::demo(scene, out, 320, 180, frames);
    o.traffic = traffic;
    o.check_still = check_still;
    o
}

fn cleanup(out: &PathBuf) {
    let _ = std::fs::remove_file(out);
    let mut pred = out.clone().into_os_string();
    pred.push(".pred.png");
    let _ = std::fs::remove_file(&pred);
}

/// One GPU device at a time: several wgpu devices created in parallel threads
/// crash llvmpipe/lavapipe now and then (SIGSEGV in the driver).
static GPU: std::sync::Mutex<()> = std::sync::Mutex::new(());

fn snapshot(o: &SnapshotOptions) -> anyhow::Result<bitfrost_view::snapshot::SnapshotReport> {
    let _g = GPU.lock().unwrap_or_else(|e| e.into_inner());
    run_snapshot(o)
}

/// Run, or None without a GPU adapter.
fn run(o: &SnapshotOptions) -> Option<bitfrost_view::snapshot::SnapshotReport> {
    match snapshot(o) {
        Ok(r) => Some(r),
        Err(e) if no_gpu(&e) => {
            eprintln!("skipped: {e:#}");
            None
        }
        Err(e) => panic!("{e:#}"),
    }
}

fn no_gpu(e: &anyhow::Error) -> bool {
    let s = format!("{e:#}");
    s.contains("adapter")
}

#[test]
fn silence_comes_to_rest_within_ten_seconds() {
    let out = tmp("still");
    // 10 s of simulated time, then one more second must not change a pixel.
    let r = match snapshot(&opts(out.clone(), 0, 300, true)) {
        Ok(r) => r,
        Err(e) if no_gpu(&e) => {
            eprintln!("skipped: {e:#}");
            return;
        }
        Err(e) => panic!("{e:#}"),
    };
    let _ = std::fs::remove_file(&out);
    let mut pred = out.into_os_string();
    pred.push(".pred.png");
    let _ = std::fs::remove_file(&pred);
    assert_eq!(r.still_diff, Some(0), "the picture moves without data");
    assert_eq!(r.particles, (0, 0, 0), "particles still alive after 10 s");
}

#[test]
fn same_input_same_picture() {
    let (a, b) = (tmp("det-a"), tmp("det-b"));
    let ra = match snapshot(&opts(a.clone(), 2, 150, false)) {
        Ok(r) => r,
        Err(e) if no_gpu(&e) => {
            eprintln!("skipped: {e:#}");
            return;
        }
        Err(e) => panic!("{e:#}"),
    };
    let rb = snapshot(&opts(b.clone(), 2, 150, false)).expect("second run");
    let (pa, pb) = (std::fs::read(&a).unwrap(), std::fs::read(&b).unwrap());
    let _ = std::fs::remove_file(&a);
    let _ = std::fs::remove_file(&b);
    assert_eq!(ra.events, rb.events);
    assert_eq!(ra.particles, rb.particles);
    assert!(
        ra.stats.lit_fraction > 0.01,
        "the demo should draw something"
    );
    assert!(pa == pb, "two runs of the same input differ");
}

#[test]
fn waterfall_silence_comes_to_rest() {
    // The waterfall keeps a minute of rows; after 65 s without traffic every
    // row is empty and the picture stands still (time itself flows, but
    // empty rows draw nothing). 10 fps is enough for the check.
    let out = tmp("wf-still");
    let mut o = scene_opts("waterfall", out.clone(), 0, 650, true);
    o.fps = 10.0;
    let Some(r) = run(&o) else { return };
    cleanup(&out);
    assert_eq!(r.still_diff, Some(0), "the waterfall moves without data");
}

#[test]
fn trigram_silence_comes_to_rest() {
    let out = tmp("tri-still");
    let Some(r) = run(&scene_opts("trigram", out.clone(), 0, 300, true)) else {
        return;
    };
    cleanup(&out);
    assert_eq!(r.still_diff, Some(0), "the cube moves without data");
}

#[test]
fn planetarium_silence_comes_to_rest() {
    // Planets keep a minute of history, then fade within 5 s; comets and
    // moons only move with packets. After 70 s without traffic the
    // picture stands still. 10 fps is enough for the check.
    let out = tmp("pl-still");
    let mut o = scene_opts("planetarium", out.clone(), 0, 700, true);
    o.fps = 10.0;
    let Some(r) = run(&o) else { return };
    cleanup(&out);
    assert_eq!(r.still_diff, Some(0), "the planetarium moves without data");
}

#[test]
fn collider_silence_comes_to_rest() {
    // Tracks fade in 2.5 s, calorimeter towers decay to nothing, triggers
    // last 4 s: after 30 s without traffic only the static frame is left.
    let out = tmp("col-still");
    let mut o = scene_opts("collider", out.clone(), 0, 300, true);
    o.fps = 10.0;
    let Some(r) = run(&o) else { return };
    cleanup(&out);
    assert_eq!(r.still_diff, Some(0), "the detector moves without data");
}

#[test]
fn yggdrasil_silence_comes_to_rest() {
    // Without traffic no question is asked: no branch, no leaf, no pulse.
    let out = tmp("yg-still");
    let mut o = scene_opts("yggdrasil", out.clone(), 0, 300, true);
    o.fps = 10.0;
    let Some(r) = run(&o) else { return };
    cleanup(&out);
    assert_eq!(r.still_diff, Some(0), "the tree moves without data");
}

#[test]
fn flocks_silence_comes_to_rest() {
    // The warm-start flows end at once (traffic 0): their birds land after
    // FIN or 15 s without a packet, within 2 s. After 25 s nothing is left.
    let out = tmp("fl-still");
    let mut o = scene_opts("flocks", out.clone(), 0, 250, true);
    o.fps = 10.0;
    let Some(r) = run(&o) else { return };
    cleanup(&out);
    assert_eq!(r.still_diff, Some(0), "the flocks move without data");
}

#[test]
fn topology_silence_comes_to_rest() {
    // Hosts stay on the map (nothing vanishes), but without packets the
    // edges fade, culprit rings end and nothing moves.
    let out = tmp("topo-still");
    let mut o = scene_opts("topology", out.clone(), 0, 250, true);
    o.fps = 10.0;
    let Some(r) = run(&o) else { return };
    cleanup(&out);
    assert_eq!(r.still_diff, Some(0), "the map moves without data");
}

#[test]
fn clicking_a_planet_or_track_opens_its_card() {
    for scene in ["planetarium", "collider", "yggdrasil", "flocks", "topology"] {
        let out = tmp(&format!("card-{scene}"));
        let mut o = scene_opts(scene, out.clone(), 3, 240, false);
        o.width = 640;
        o.height = 360;
        let mut card = None;
        'grid: for y in [180.0, 150.0, 210.0, 120.0, 240.0] {
            for x in [320.0, 280.0, 360.0, 240.0, 400.0, 200.0, 440.0] {
                o.click = Some((240, x, y));
                let Some(r) = run(&o) else { return };
                if r.card.is_some() {
                    card = r.card;
                    break 'grid;
                }
            }
        }
        cleanup(&out);
        let card = card.unwrap_or_else(|| panic!("{scene}: no object under any click"));
        assert!(
            card.iter().any(|(k, _)| k == "protocol"),
            "{scene}: {card:?}"
        );
    }
}

#[test]
fn new_scenes_are_deterministic_and_draw_the_demo() {
    for scene in [
        "waterfall",
        "trigram",
        "planetarium",
        "collider",
        "yggdrasil",
        "flocks",
        "topology",
    ] {
        let (a, b) = (tmp(&format!("{scene}-a")), tmp(&format!("{scene}-b")));
        let mut oa = scene_opts(scene, a.clone(), 2, 150, false);
        oa.scan = true;
        let Some(ra) = run(&oa) else { return };
        let mut ob = scene_opts(scene, b.clone(), 2, 150, false);
        ob.scan = true;
        let rb = run(&ob).unwrap();
        let (pa, pb) = (std::fs::read(&a).unwrap(), std::fs::read(&b).unwrap());
        cleanup(&a);
        cleanup(&b);
        assert_eq!(ra.events, rb.events, "{scene}");
        assert!(ra.stats.lit_fraction > 0.005, "{scene} draws nothing");
        assert!(pa == pb, "{scene}: two runs of the same input differ");
    }
}

/// rc5, Intel HD Graphics 520 on DX12: long horizontal streaks across the
/// whole panel in the trigram cube. Every frame of the cube (single and
/// split, both demo profiles, from the very first frame on) must stay
/// inside the cube's projected box: no point may become a streak.
#[test]
fn trigram_points_never_streak_across_the_panel() {
    for (profile, frames) in [
        (bitfrost_probe::synth::DemoProfile::Home, 90),
        (bitfrost_probe::synth::DemoProfile::Office, 90),
    ] {
        let out = tmp(&format!("streak-{profile:?}"));
        let mut o = scene_opts("trigram", out.clone(), 2, frames, false);
        o.profile = profile;
        o.width = 480;
        o.height = 270;
        o.stray_check = true;
        o.view.show_hud = false;
        let Some(r) = run(&o) else { return };
        cleanup(&out);
        let (n, at) = r.stray.expect("stray check ran");
        // A streak across the panel lights hundreds of pixels; a few may be
        // the soft edge of the bloom.
        assert!(
            n <= 40,
            "{profile:?}: {n} lit pixels outside the cube at frame {at}"
        );
        assert!(
            r.stats.lit_fraction > 0.003,
            "{profile:?}: the cube draws nothing"
        );
    }
}

#[test]
fn bullet_time_freezes_the_scene_but_counters_run() {
    // Frozen at frame 60: the events keep being counted.
    let out = tmp("bt");
    let mut o = opts(out.clone(), 2, 120, false);
    o.freeze_at = Some(60);
    let Some(frozen) = run(&o) else { return };
    let plain = run(&opts(out.clone(), 2, 120, false)).unwrap();
    cleanup(&out);
    assert_eq!(frozen.events, plain.events, "counters stop while frozen");
}

#[test]
fn clicking_an_object_opens_its_card() {
    // Click into busy rain: some drop, shape or word is under one of the points.
    let out = tmp("card");
    let mut o = scene_opts("rain", out.clone(), 3, 120, false);
    o.width = 640;
    o.height = 360;
    // Several attempts: the first object under any of these points counts.
    let mut card = None;
    for (x, y) in [
        (320.0, 180.0),
        (160.0, 120.0),
        (480.0, 240.0),
        (320.0, 90.0),
        (200.0, 260.0),
    ] {
        o.click = Some((120, x, y));
        let Some(r) = run(&o) else { return };
        if r.card.is_some() {
            card = r.card;
            break;
        }
    }
    cleanup(&out);
    let card = card.expect("no object under any of the clicks");
    assert!(card.len() >= 6, "{card:?}");
    assert!(card.iter().any(|(k, _)| k == "protocol"), "{card:?}");
}

/// Resize / layout / scene regression (black screen after resize on a real
/// GPU, v0.7.0-m3): every step runs inside a validation error scope and
/// must not produce any wgpu validation error; outside the scope the
/// uncaptured error handler panics in debug builds, so nothing slips by.
#[test]
fn resizes_layouts_and_scenes_without_validation_errors() {
    use bitfrost_probe::synth::SyncDemo;
    use bitfrost_view::capture::{OFFSCREEN_FORMAT, offscreen_target};
    use bitfrost_view::gpu::GpuCtx;
    use bitfrost_view::{Action, ViewOptions, Viewer};

    let _g = GPU.lock().unwrap_or_else(|e| e.into_inner());
    let ctx = match GpuCtx::headless() {
        Ok(c) => c,
        Err(e) => {
            eprintln!("skipped: {e:#}");
            return;
        }
    };
    let (mut demo, mut feed) = SyncDemo::with_options(5, 1.0, 2, true);
    let mut viewer = Viewer::new(ctx, OFFSCREEN_FORMAT, 1280, 720, ViewOptions::default());
    viewer.set_sync_glyphs();
    let mut t = 0.0f64;
    let mut log = Vec::new();
    // One frame per step at the viewer's current size, inside an error scope.
    let mut step = |viewer: &mut Viewer, name: String| {
        let (w, h) = viewer.size();
        let scope = viewer
            .ctx
            .device
            .push_error_scope(wgpu::ErrorFilter::Validation);
        let tex = offscreen_target(&viewer.ctx, w.max(1), h.max(1), OFFSCREEN_FORMAT);
        let view = tex.create_view(&wgpu::TextureViewDescriptor {
            label: Some("test target"),
            ..Default::default()
        });
        for _ in 0..2 {
            t += 1.0 / 30.0;
            demo.advance_to((t * 1e9) as u64);
            viewer.frame(&mut feed, 1.0 / 30.0, t, &view);
        }
        let _ = viewer.ctx.device.poll(wgpu::PollType::wait_indefinitely());
        if let Some(e) = pollster::block_on(scope.pop()) {
            panic!("validation error after step '{name}': {e}");
        }
        log.push(name);
    };
    step(&mut viewer, "start 1280x720".into());
    for (w, h) in [(1920, 1080), (333, 217), (0, 0), (1280, 720)] {
        viewer.resize(w, h);
        assert_eq!(viewer.minimized(), w == 0, "zero size renders nothing");
        if w > 0 {
            assert_eq!(viewer.size(), (w, h));
        }
        step(&mut viewer, format!("resize {w}x{h}"));
    }
    // Layouts: 1 -> 2 -> 1+2 -> 2x2 -> 3x3 (G cycles them).
    for _ in 0..4 {
        viewer.apply(Action::NextLayout);
        let name = format!("layout {}", viewer.preset.id());
        step(&mut viewer, name);
    }
    // Back to 2x2, then every scene in every panel.
    while viewer.preset != bitfrost_view::panel::Preset::Grid2 {
        viewer.apply(Action::NextLayout);
    }
    step(&mut viewer, "layout 2x2 again".into());
    for _ in 0..4 {
        for s in 1..=7u8 {
            viewer.apply(Action::Scene(s));
            let name = format!("panel {} scene {s}", viewer.active + 1);
            step(&mut viewer, name);
        }
        viewer.apply(Action::NextPanel);
    }
    for a in [
        Action::ToggleTrails,
        Action::ToggleBloom,
        Action::ToggleTrails,
        Action::ToggleBloom,
    ] {
        viewer.apply(a);
        step(&mut viewer, format!("{a:?}"));
    }
    viewer.apply(Action::ToggleZoom);
    step(&mut viewer, "zoom".into());
    viewer.resize(800, 600);
    step(&mut viewer, "zoomed resize".into());
    viewer.apply(Action::ToggleZoom);
    step(&mut viewer, "unzoom".into());
    assert!(log.len() > 20, "{log:?}");
}

/// Headless viewer for the VRAM tests (None without a GPU).
fn vram_viewer(
    debounce: f64,
) -> Option<(
    bitfrost_probe::synth::SyncDemo,
    bitfrost_probe::Feed,
    bitfrost_view::Viewer,
)> {
    use bitfrost_probe::synth::SyncDemo;
    use bitfrost_view::capture::OFFSCREEN_FORMAT;
    use bitfrost_view::gpu::GpuCtx;
    use bitfrost_view::{ViewOptions, Viewer};
    let ctx = match GpuCtx::headless() {
        Ok(c) => c,
        Err(e) => {
            eprintln!("skipped: {e:#}");
            return None;
        }
    };
    let (demo, feed) = SyncDemo::with_options(5, 1.0, 2, true);
    let opts = ViewOptions {
        resize_debounce: debounce,
        ..ViewOptions::default()
    };
    let mut viewer = Viewer::new(ctx, OFFSCREEN_FORMAT, 1280, 720, opts);
    viewer.set_sync_glyphs();
    Some((demo, feed, viewer))
}

fn set_preset(viewer: &mut bitfrost_view::Viewer, want: bitfrost_view::panel::Preset) {
    for _ in 0..bitfrost_view::panel::Preset::ALL.len() {
        if viewer.preset == want {
            return;
        }
        viewer.apply(bitfrost_view::Action::NextLayout);
    }
    assert_eq!(viewer.preset, want);
}

/// One frame into a 2560×1440 output (large enough for every viewer size
/// used; created once, so it is part of the baseline) inside a validation
/// and an out-of-memory error scope.
fn vram_frame(
    demo: &mut bitfrost_probe::synth::SyncDemo,
    feed: &mut bitfrost_probe::Feed,
    viewer: &mut bitfrost_view::Viewer,
    out: &wgpu::TextureView,
    t: &mut f64,
    what: &str,
) {
    let v = viewer
        .ctx
        .device
        .push_error_scope(wgpu::ErrorFilter::Validation);
    let m = viewer
        .ctx
        .device
        .push_error_scope(wgpu::ErrorFilter::OutOfMemory);
    *t += 1.0 / 30.0;
    demo.advance_to((*t * 1e9) as u64);
    viewer.frame(feed, 1.0 / 30.0, *t, out);
    if let Some(e) = pollster::block_on(m.pop()) {
        panic!("out of memory after '{what}': {e:?}");
    }
    if let Some(e) = pollster::block_on(v.pop()) {
        panic!("validation error after '{what}': {e:?}");
    }
}

/// VRAM leak regression (v0.7.2 on a 4 GB GTX 1050 Ti: out of memory after
/// a few resizes, 2x2, fullscreen toggles). 300 resizes up to 2560×1440,
/// 50 fullscreen-sized toggles, 30 layout switches with scene switches
/// through all seven scenes:
/// afterwards the live textures and tracked bytes are exactly what they
/// were after the first frame, and no error scope reported anything.
#[test]
fn resizes_do_not_leak_gpu_memory() {
    use bitfrost_view::Action;
    use bitfrost_view::capture::{OFFSCREEN_FORMAT, offscreen_target};
    use bitfrost_view::gpu::{MEM, mib};
    use bitfrost_view::panel::Preset;

    let _g = GPU.lock().unwrap_or_else(|e| e.into_inner());
    let Some((mut demo, mut feed, mut viewer)) = vram_viewer(0.0) else {
        return;
    };
    let out_tex = offscreen_target(&viewer.ctx, 2560, 1440, OFFSCREEN_FORMAT);
    let out = out_tex.create_view(&wgpu::TextureViewDescriptor {
        label: Some("vram test output"),
        ..Default::default()
    });
    let mut t = 0.0;
    vram_frame(&mut demo, &mut feed, &mut viewer, &out, &mut t, "first");
    viewer.collect_gpu_garbage();
    let base = MEM.stats();
    eprintln!("after the first frame: {base:?} – {}", viewer.vram_line());
    assert_eq!(base.graveyard, 0);

    // 300 resizes (a frame after every third, so submissions retire sets
    // while others are still being created).
    let mut seed = 0x2545_f491u32;
    for i in 0..300 {
        seed ^= seed << 13;
        seed ^= seed >> 17;
        seed ^= seed << 5;
        let w = 320 + seed % (2560 - 320 + 1);
        let h = 200 + (seed >> 12) % (1440 - 200 + 1);
        viewer.resize(w, h);
        if i % 3 == 0 {
            vram_frame(
                &mut demo,
                &mut feed,
                &mut viewer,
                &out,
                &mut t,
                &format!("resize {w}x{h}"),
            );
        }
    }
    // 50 fullscreen toggles: 1600×900 window <-> 2560×1440 screen.
    for i in 0..50 {
        let (w, h) = if i % 2 == 0 {
            (2560, 1440)
        } else {
            (1600, 900)
        };
        viewer.resize(w, h);
        vram_frame(
            &mut demo,
            &mut feed,
            &mut viewer,
            &out,
            &mut t,
            &format!("fullscreen {w}x{h}"),
        );
    }
    // 30 layout switches 1 / 2x2 / 3x3 with scene switches.
    viewer.resize(1920, 1080);
    let cycle = [Preset::One, Preset::Grid2, Preset::Grid3];
    for i in 0..30 {
        set_preset(&mut viewer, cycle[i % 3]);
        viewer.apply(Action::Scene((i % 7) as u8 + 1));
        viewer.apply(Action::NextPanel);
        viewer.apply(Action::Scene(((i + 2) % 7) as u8 + 1));
        let what = format!("layout {}", viewer.preset.id());
        vram_frame(&mut demo, &mut feed, &mut viewer, &out, &mut t, &what);
    }
    // Back to the start: layout 1, rain, 1280×720.
    set_preset(&mut viewer, Preset::One);
    viewer.active = 0;
    viewer.apply(Action::Scene(1));
    viewer.resize(1280, 720);
    vram_frame(
        &mut demo,
        &mut feed,
        &mut viewer,
        &out,
        &mut t,
        "back to start",
    );
    viewer.collect_gpu_garbage();
    let end = MEM.stats();
    eprintln!("after the run: {end:?} – {}", viewer.vram_line());
    assert_eq!(end.textures, base.textures, "live textures leaked");
    assert_eq!(
        end.texture_bytes,
        base.texture_bytes,
        "texture bytes leaked ({:.1} MB)",
        mib(end.texture_bytes - base.texture_bytes)
    );
    assert_eq!(end.buffers, base.buffers, "live buffers leaked");
    assert_eq!(end.buffer_bytes, base.buffer_bytes, "buffer bytes leaked");
    assert_eq!(end.graveyard, 0);
}

/// Budget: a 2x2 layout at 2560×1440 (with resizes into it) never needs
/// more than 512 MB of tracked GPU memory at its peak.
#[test]
fn grid_2x2_at_1440p_stays_under_512_mb() {
    use bitfrost_view::capture::{OFFSCREEN_FORMAT, offscreen_target};
    use bitfrost_view::gpu::{MEM, mib};
    use bitfrost_view::panel::Preset;

    let _g = GPU.lock().unwrap_or_else(|e| e.into_inner());
    let Some((mut demo, mut feed, mut viewer)) = vram_viewer(0.0) else {
        return;
    };
    let out_tex = offscreen_target(&viewer.ctx, 2560, 1440, OFFSCREEN_FORMAT);
    let out = out_tex.create_view(&wgpu::TextureViewDescriptor {
        label: Some("budget test output"),
        ..Default::default()
    });
    let mut t = 0.0;
    set_preset(&mut viewer, Preset::Grid2);
    vram_frame(&mut demo, &mut feed, &mut viewer, &out, &mut t, "2x2 720p");
    viewer.collect_gpu_garbage();
    MEM.reset_peak();
    for (w, h) in [(2560, 1440), (2560, 1368), (2400, 1300), (2560, 1440)] {
        viewer.resize(w, h);
        for _ in 0..3 {
            vram_frame(
                &mut demo,
                &mut feed,
                &mut viewer,
                &out,
                &mut t,
                &format!("2x2 {w}x{h}"),
            );
        }
    }
    let s = MEM.stats();
    let per_panel = viewer.panels[0].renderer.target_bytes();
    eprintln!(
        "2x2 at 2560x1440: peak {:.1} MB, now {:.1} MB, one panel's targets {:.1} MB",
        mib(s.peak),
        mib(s.bytes()),
        mib(per_panel as i64)
    );
    assert!(
        s.peak < 512 << 20,
        "peak {:.1} MB over the 512 MB budget",
        mib(s.peak)
    );
}

/// Debounce: while the size keeps changing (dragging an edge) the targets
/// stay as they are and are drawn scaled; 150 ms after the last change
/// they are rebuilt once at the final size.
#[test]
fn resize_is_debounced() {
    use bitfrost_view::capture::{OFFSCREEN_FORMAT, offscreen_target};

    let _g = GPU.lock().unwrap_or_else(|e| e.into_inner());
    let Some((mut demo, mut feed, mut viewer)) = vram_viewer(0.15) else {
        return;
    };
    let out_tex = offscreen_target(&viewer.ctx, 2560, 1440, OFFSCREEN_FORMAT);
    let out = out_tex.create_view(&Default::default());
    let mut t = 0.0;
    vram_frame(&mut demo, &mut feed, &mut viewer, &out, &mut t, "start");
    assert_eq!(viewer.panels[0].renderer.size(), (1280, 720));
    // A drag: a new size every frame (1/30 s apart).
    for k in 0..10u32 {
        viewer.resize(1280 + 20 * k, 720 + 10 * k);
        vram_frame(&mut demo, &mut feed, &mut viewer, &out, &mut t, "drag");
        assert_eq!(
            viewer.panels[0].renderer.size(),
            (1280, 720),
            "no rebuild while the size changes"
        );
        assert_eq!(
            viewer.panels[0].vp.w,
            (1280 + 20 * k) as f32,
            "drawn scaled"
        );
    }
    // Stable: rebuilt after 150 ms (5 frames at 30 fps), not before.
    let mut frames = 0;
    while viewer.panels[0].renderer.size() == (1280, 720) {
        vram_frame(&mut demo, &mut feed, &mut viewer, &out, &mut t, "settle");
        frames += 1;
        assert!(frames < 10, "never rebuilt");
    }
    assert!(frames >= 4, "rebuilt too early ({frames} frames)");
    assert_eq!(viewer.panels[0].renderer.size(), (1460, 810));
}

/// Out of memory degrades one step per event (half resolution, no bloom,
/// no trails), each step needs less memory, and below the last step the
/// panels stop drawing instead of retrying forever.
#[test]
fn out_of_memory_degrades_instead_of_looping() {
    use bitfrost_view::capture::{OFFSCREEN_FORMAT, offscreen_target};
    use bitfrost_view::gpu::MEM;

    let _g = GPU.lock().unwrap_or_else(|e| e.into_inner());
    let Some((mut demo, mut feed, mut viewer)) = vram_viewer(0.0) else {
        return;
    };
    let out_tex = offscreen_target(&viewer.ctx, 2560, 1440, OFFSCREEN_FORMAT);
    let out = out_tex.create_view(&Default::default());
    let mut t = 0.0;
    vram_frame(&mut demo, &mut feed, &mut viewer, &out, &mut t, "start");
    viewer.collect_gpu_garbage();
    let mut last = MEM.stats().texture_bytes;
    for level in 1..=3u8 {
        viewer.ctx.errors.simulate_oom();
        vram_frame(&mut demo, &mut feed, &mut viewer, &out, &mut t, "degrade");
        viewer.collect_gpu_garbage();
        assert_eq!(viewer.quality_level(), level);
        assert_eq!(viewer.panels[0].renderer.size(), (640, 360));
        let now = MEM.stats().texture_bytes;
        assert!(now < last, "level {level}: {now} B not below {last} B");
        last = now;
        assert!(!viewer.gpu_exhausted());
    }
    viewer.ctx.errors.simulate_oom();
    vram_frame(&mut demo, &mut feed, &mut viewer, &out, &mut t, "exhausted");
    assert!(viewer.gpu_exhausted());
    // Further frames neither allocate nor fail.
    viewer.collect_gpu_garbage();
    let before = MEM.stats();
    for _ in 0..3 {
        vram_frame(&mut demo, &mut feed, &mut viewer, &out, &mut t, "after");
    }
    viewer.collect_gpu_garbage();
    assert_eq!(MEM.stats().textures, before.textures);
}

/// The home profile: the same seed gives the same packets and the same
/// pixels.
#[test]
fn home_profile_same_seed_same_picture() {
    for scene in ["planetarium", "yggdrasil", "flocks", "topology"] {
        let (a, b) = (
            tmp(&format!("home-{scene}-a")),
            tmp(&format!("home-{scene}-b")),
        );
        let home = |out: PathBuf| {
            let mut o = scene_opts(scene, out, 2, 120, false);
            o.profile = bitfrost_probe::synth::DemoProfile::Home;
            o.width = 480;
            o.height = 270;
            o.fps = 4.0;
            o
        };
        let Some(ra) = run(&home(a.clone())) else {
            return;
        };
        let rb = run(&home(b.clone())).unwrap();
        let (pa, pb) = (std::fs::read(&a).unwrap(), std::fs::read(&b).unwrap());
        cleanup(&a);
        cleanup(&b);
        assert!(ra.events > 1000, "{scene}: {} events", ra.events);
        assert_eq!(ra.events, rb.events, "{scene}");
        assert!(ra.stats.lit_fraction > 0.005, "{scene} draws nothing");
        assert!(pa == pb, "{scene}: two runs of the home profile differ");
    }
}

/// Scene labels (one style for every scene) never cover each other or a
/// HUD box, at a large and a small size. With burn-in protection on (kiosk
/// mode) the HUD shifts every frame here, so the 50 frames go through every
/// offset of the cycle several times, and the labels are checked after
/// every frame.
fn labels_never_cover(scene: &str) {
    // Display scale factors 1.0, 1.5 and 2.0 (labels grow with the
    // display but stay in proportion to the panel).
    for (w, h, dpi) in [
        (960u32, 540u32, 1.0f32),
        (480, 270, 1.0),
        (960, 540, 1.5),
        (960, 540, 2.0),
        (480, 270, 2.0),
    ] {
        let out = tmp(&format!("labels-{scene}-{w}-{dpi}"));
        let mut o = scene_opts(scene, out.clone(), 2, 50, false);
        o.profile = bitfrost_probe::synth::DemoProfile::Home;
        o.width = w;
        o.height = h;
        o.fps = 2.0;
        o.view.scale_factor = dpi;
        o.view.burn_in = true;
        o.view.burn_step_s = 1.0 / o.fps as f64;
        o.labels_every_frame = true;
        let Some(r) = run(&o) else { return };
        cleanup(&out);
        assert!(
            r.label_overlaps.is_empty(),
            "{scene} {w}x{h} @{dpi}: {:#?}",
            r.label_overlaps
        );
        let want = bitfrost_view::labelstyle::font_size(w as f32, h as f32, dpi);
        assert!(
            (r.label_px - want).abs() < 1e-3,
            "{scene} {w}x{h} @{dpi}: {} px, want {want}",
            r.label_px
        );
        assert!(
            r.label_px <= h as f32 * bitfrost_view::labelstyle::MAX_SHARE + 1e-3
                || r.label_px == bitfrost_view::labelstyle::FLOOR_PX,
            "{scene} {w}x{h} @{dpi}: {} px is too large for the panel",
            r.label_px
        );
        if w == 960 && dpi == 1.0 && scene != "rain" {
            assert!(r.labels > 0, "{scene}: no labels");
        }
    }
}

/// HUD boxes that appear, grow or move because of the layout – the anomaly
/// box growing with the office demo's anomalies, the kiosk badge changing
/// with the scene and the camera, an info card opened by a click – are
/// avoided by the labels in the very frame they change, not one later.
/// Every frame is checked, without the burn-in shift moving anything.
fn labels_avoid_this_frame(scene: &str) {
    let kiosk = scene == "rain";
    for (w, h, dpi) in [(960u32, 540u32, 1.0f32), (480, 270, 2.0)] {
        let out = tmp(&format!("labels-now-{scene}-{w}"));
        let mut o = scene_opts(scene, out.clone(), 3, 160, false);
        o.profile = bitfrost_probe::synth::DemoProfile::Office;
        o.width = w;
        o.height = h;
        o.fps = 4.0;
        o.view.scale_factor = dpi;
        if kiosk {
            o.view.kiosk = Some(bitfrost_view::kiosk::KioskConfig::default());
        }
        // Clicking the newest anomaly opens its card (if the box is there).
        o.click = Some((120, w as f32 * 0.8, h as f32 * 0.9));
        o.labels_every_frame = true;
        let Some(r) = run(&o) else { return };
        cleanup(&out);
        assert!(
            r.hud_boxes.iter().any(|(n, _)| n == "anomalies"),
            "{scene}: no anomaly box, nothing grew: {:?}",
            r.hud_boxes
        );
        assert!(
            r.label_overlaps.is_empty(),
            "{scene} {w}x{h} @{dpi}: {:#?}",
            r.label_overlaps
        );
    }
}

/// One test per scene (they can run in separate processes).
macro_rules! per_scene {
    ($name:ident, $check:ident: $($scene:ident),+) => {
        mod $name {
            $(#[test]
            fn $scene() {
                super::$check(stringify!($scene));
            })+
        }
    };
}
per_scene!(labels_never_cover_each_other_or_the_hud, labels_never_cover:
    rain, waterfall, trigram, planetarium, collider, yggdrasil, flocks, topology);
per_scene!(labels_avoid_the_hud_boxes_of_their_own_frame, labels_avoid_this_frame:
    rain, planetarium, yggdrasil, flocks, topology);

/// The info card (and the anomaly card, the same box) is on top of every
/// scene label: its area is a HUD box, labels keep out of it, and a label
/// that would only fit under it is left out.
#[test]
fn cards_stay_above_every_label() {
    for scene in ["rain", "planetarium", "flocks", "topology"] {
        let out = tmp(&format!("card-labels-{scene}"));
        let mut o = scene_opts(scene, out.clone(), 3, 60, false);
        o.profile = bitfrost_probe::synth::DemoProfile::Home;
        o.width = 960;
        o.height = 540;
        o.fps = 2.0;
        let mut opened = None;
        'grid: for y in [270.0, 220.0, 320.0, 170.0, 370.0] {
            for x in [480.0, 400.0, 560.0, 320.0, 640.0, 240.0, 720.0] {
                o.click = Some((40, x, y));
                let Some(r) = run(&o) else { return };
                if r.card.is_some() {
                    opened = Some(r);
                    break 'grid;
                }
            }
        }
        cleanup(&out);
        let r = opened.unwrap_or_else(|| panic!("{scene}: no object under any click"));
        let card = r
            .hud_boxes
            .iter()
            .find(|(n, _)| n == "card")
            .unwrap_or_else(|| panic!("{scene}: the card is no HUD box: {:?}", r.hud_boxes))
            .1;
        for b in &r.label_boxes {
            let inner = [b[0] + 0.5, b[1] + 0.5, b[2] - 1.0, b[3] - 1.0];
            assert!(
                !bitfrost_view::labelstyle::overlaps(inner, card),
                "{scene}: label {b:?} under the card {card:?}"
            );
        }
        assert!(
            r.label_overlaps.is_empty(),
            "{scene}: labels under the card or the HUD: {:#?}",
            r.label_overlaps
        );
        assert!(r.labels > 0, "{scene}: no labels next to the card");
    }
}

/// Reduced mode (an adapter short of the default limits, or a software
/// renderer in a window): the panels start at the lowest quality (half
/// render scale, no bloom, no trails), keep fewer particles, render without
/// validation errors, and the HUD says why.
#[test]
fn reduced_mode_starts_low_and_says_why() {
    use bitfrost_probe::synth::SyncDemo;
    use bitfrost_view::capture::{OFFSCREEN_FORMAT, offscreen_target};
    use bitfrost_view::gpu::GpuCtx;
    use bitfrost_view::renderer::Quality;
    use bitfrost_view::{ViewOptions, Viewer};

    let _g = GPU.lock().unwrap_or_else(|e| e.into_inner());
    let mut live = Vec::new();
    for reduced in [false, true] {
        let mut ctx = match GpuCtx::headless() {
            Ok(c) => c,
            Err(e) => {
                eprintln!("skipped: {e:#}");
                return;
            }
        };
        if reduced {
            ctx.reduced = Some("limits below the defaults (test)".into());
        }
        let (mut demo, mut feed) = SyncDemo::with_options(5, 1.0, 2, true);
        let mut viewer = Viewer::new(ctx, OFFSCREEN_FORMAT, 1280, 720, ViewOptions::default());
        viewer.set_sync_glyphs();
        if reduced {
            assert_eq!(viewer.quality_level(), Quality::MIN_LEVEL);
            assert_eq!(viewer.panels[0].renderer.size(), (640, 360));
            assert_eq!(viewer.reduced(), Some("limits below the defaults (test)"));
            assert!(
                viewer
                    .gpu_warning()
                    .contains("reduced mode: limits below the defaults"),
                "{}",
                viewer.gpu_warning()
            );
        } else {
            assert_eq!(viewer.quality_level(), 0);
            assert!(viewer.gpu_warning().is_empty());
        }
        let out_tex = offscreen_target(&viewer.ctx, 2560, 1440, OFFSCREEN_FORMAT);
        let out = out_tex.create_view(&Default::default());
        let mut t = 0.0;
        for _ in 0..90 {
            vram_frame(&mut demo, &mut feed, &mut viewer, &out, &mut t, "reduced");
        }
        let (drops, _, _) = viewer.panels[0].renderer.live_particles();
        assert!(drops > 0, "reduced {reduced}: nothing drawn");
        live.push(drops);
    }
    assert!(
        live[1] < live[0],
        "reduced mode keeps fewer particles: {live:?}"
    );
}

/// rc6: started without a mode, the menu is in the very first frame, already
/// over the dimmed background (not opened later by Esc).
#[test]
fn launcher_menu_is_the_first_frame_at_start() {
    let out = tmp("menu-first");
    let mut o = scene_opts("rain", out.clone(), 2, 1, false);
    o.view.menu_at_start = true;
    let Some(r) = run(&o) else { return };
    cleanup(&out);
    assert!(
        r.menu_first_frame,
        "the first frame has no menu over a dimmed background"
    );
    assert!(r.stats.lit_fraction > 0.01, "the first frame is empty");
    // Without the start flag (a mode on the command line) there is no menu.
    let out = tmp("menu-first-off");
    let o = scene_opts("rain", out.clone(), 2, 1, false);
    let Some(r) = run(&o) else { return };
    cleanup(&out);
    assert!(!r.menu_first_frame);
}

/// rc5 launcher menu: every page fits the window at a large, a small and a
/// tiny size, in a Latin, a long German and a CJK language, rendered on the
/// software adapter (reduced mode, as on WARP) with a live scene behind it.
#[test]
fn launcher_menu_fits_every_page_size_and_language() {
    use bitfrost_view::i18n::Lang;
    use bitfrost_view::menu::Page;
    let pages = [
        Page::Main,
        Page::Demo,
        Page::Live,
        Page::Replay,
        Page::Settings,
        Page::Kiosk,
        Page::Detectors,
        Page::Devices,
        Page::About,
    ];
    for (w, h, lang) in [
        (1280, 720, Lang::En),
        (640, 360, Lang::De),
        (960, 540, Lang::Ja),
    ] {
        for page in pages {
            let out = tmp(&format!("menu-{page:?}-{w}"));
            let mut o = scene_opts("trigram", out.clone(), 2, 4, false);
            o.width = w;
            o.height = h;
            o.view.lang = lang;
            o.menu = Some(page);
            let Some(r) = run(&o) else { return };
            cleanup(&out);
            assert_eq!(
                r.menu_outside,
                Some(0),
                "{page:?} at {w}x{h} in {lang:?} reaches outside the window"
            );
            assert!(
                r.stats.lit_fraction > 0.01,
                "{page:?}: the menu draws nothing"
            );
        }
    }
}

/// Quiet hours through the real viewer with a fake local clock: at 23:00
/// the kiosk screen (scene, labels and HUD) gives quiet_brightness of the
/// light of the same frame at noon (0.3 of the light is about 0.58 of the
/// sRGB code values: 0.3^(1/2.2)); the office demo's port scan at 9.1 s
/// brings full brightness back for its hold.
#[test]
fn kiosk_quiet_hours_dim_and_an_anomaly_lifts_them() {
    fn noon() -> Option<u16> {
        Some(12 * 60)
    }
    fn late() -> Option<u16> {
        Some(23 * 60)
    }
    let shot = |clock: fn() -> Option<u16>, frames: u32| {
        let out = tmp(&format!("quiet-{}-{frames}", clock().unwrap()));
        let mut o = scene_opts("rain", out.clone(), 2, frames, false);
        o.profile = bitfrost_probe::synth::DemoProfile::Office;
        o.width = 480;
        o.height = 270;
        o.fps = 4.0;
        o.view.kiosk = Some(bitfrost_view::kiosk::KioskConfig::default());
        o.view.local_clock = Some(clock);
        let r = run(&o);
        cleanup(&out);
        r.map(|r| r.stats.mean_luma)
    };
    // 8 s: before the first anomaly; 14 s: during its hold.
    let Some(day) = shot(noon, 32) else { return };
    let night = shot(late, 32).unwrap();
    let k = night / day;
    let want = bitfrost_view::kiosk::QUIET_BRIGHTNESS.powf(1.0 / 2.2);
    assert!(
        (want - 0.12..want + 0.12).contains(&k),
        "night {night} / day {day} = {k}, want about {want}"
    );
    let day = shot(noon, 56).unwrap();
    let lifted = shot(late, 56).unwrap();
    assert!(
        lifted / day > 0.9,
        "anomaly hold at night {lifted} vs day {day}"
    );
}
