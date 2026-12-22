//! Bitfrost viewer: wgpu renderer, panels, scenes, HUD.

pub mod adapter;
pub mod app;
pub mod camera;
pub mod capture;
pub mod collider;
pub mod diag;
pub mod flocks;
pub mod flows;
pub mod font;
pub mod gpu;
pub mod hosts;
pub mod hud;

/// The version as shown to people (window title, `--version`): the
/// releases before 1.0 are betas.
pub const VERSION: &str = concat!(env!("CARGO_PKG_VERSION"), " beta");
pub mod burnin;
pub mod i18n;
pub mod infocard;
pub mod kiosk;
pub mod kiosk_cam;
pub mod labels;
pub mod labelstyle;
pub mod menu;
pub mod meshes;
pub mod origin;
pub mod panel;
pub mod particles;
pub mod planetarium;
pub mod prims;
pub mod quality;
pub mod rain;
pub mod renderer;
pub mod sampling;
pub mod scene;
pub mod snapshot;
pub mod topology;
pub mod trigram;
pub mod types;
pub mod ui;
pub mod waterfall;
pub mod yggdrasil;

use std::sync::Arc;
use std::time::Instant;

use bitfrost_audio::{Audio, AudioSettings};
use bitfrost_core::watch::{self, Severity};
use bitfrost_core::{DnsSample, Event, PayloadSample, StrKind, StringEvent};
use bitfrost_probe::Feed;

use crate::flows::{FlowStatsMap, PickTable};
use crate::font::Atlas;
use crate::gpu::GpuCtx;
use crate::hosts::HostDir;
use crate::hud::{CardHud, Hud, HudInfo, IconBatch, PanelHud, Stats, TextBatch};
use crate::i18n::Lang;
use crate::infocard::Card;
use crate::labels::FlowInfoMap;
use crate::labelstyle::LabelCtx;
use crate::panel::{LayoutConfig, Panel, Preset, SceneImpl, SceneKind, SourceSel};
use crate::renderer::{FrameParams, GpuShared, Overlay, PostSettings, Viewport};
use crate::trigram::Filter;
use crate::types::WavesGpu;
use crate::ui::{Privacy, Ui};
use bitfrost_audio::AudioHud;
use bitfrost_core::promo::PromoConfig;

pub use app::run_window;
pub use renderer::PostSettings as Post;
pub use snapshot::{SnapshotOptions, SnapshotSource, run_snapshot};

/// Maximum events taken from the ring per frame (the rest stays queued; the
/// counters are exact regardless).
pub const MAX_DRAIN_PER_FRAME: usize = 60_000;
/// Seconds a toast (layout, source, filter changes) stays in the HUD.
pub const TOAST_S: f64 = 2.5;

#[derive(Clone, Debug)]
pub struct ViewOptions {
    pub privacy: Privacy,
    /// UI language (`[general] language`, key F2).
    pub lang: Lang,
    /// Promo mode settings (`[privacy] promo_ip`, `promo_domains`).
    pub promo: PromoConfig,
    pub show_hud: bool,
    pub show_overlay: bool,
    pub seed: u64,
    pub post: PostSettings,
    pub fullscreen: bool,
    pub monitor: Option<usize>,
    /// Flow labels next to the shapes (key I).
    pub labels: bool,
    /// How many of the busiest flows get a label.
    pub label_count: usize,
    /// `[audio]` settings (SPEC 4).
    pub audio: AudioSettings,
    /// Open the sound device (window mode); snapshots stay silent.
    pub audio_device: bool,
    /// Start with the legend (L) or the help (?) open.
    pub show_legend: bool,
    pub show_help: bool,
    /// Panels (`[layout]`, `--layout`, `--scene`).
    pub layout: LayoutConfig,
    /// Config file watched for `[layout]` changes (hot reload).
    pub config_path: Option<std::path::PathBuf>,
    /// Display scale factor (window: from the system, 1.0 = 100 %; the
    /// snapshot's `--scale-factor`). Label sizes follow it.
    pub scale_factor: f32,
    /// Names given with N are saved (live capture with a state file);
    /// otherwise they last for this session only (demo, replay).
    pub names_saved: bool,
    /// Seconds a new window size must stay unchanged before the panels'
    /// render targets are rebuilt (window: 0.15 s while dragging an edge;
    /// until then the old targets are drawn scaled). 0 = at once.
    pub resize_debounce: f64,
    /// Quality preset; None = automatic from the measured GPU time (the
    /// window's default). Snapshots and tests use a fixed preset.
    pub quality: Option<quality::Preset>,
    /// Open the launcher menu at start (no mode on the command line).
    pub menu_at_start: bool,
    /// Settings → start mode and the last demo profile (saved with the
    /// menu's settings).
    pub start_mode: menu::StartMode,
    pub profile: bitfrost_probe::synth::DemoProfile,
    /// Known-devices directory for the Devices page.
    pub state_dir: Option<std::path::PathBuf>,
    /// Why the configured start mode could not start (shown in the menu).
    pub start_error: Option<String>,
    /// The language was chosen (`--lang`, the config, Settings), not taken
    /// from the system locale: only then Settings saves it.
    pub lang_explicit: bool,
    /// Kiosk mode (`--kiosk`, start mode "kiosk"): the scene rotation.
    pub kiosk: Option<kiosk::KioskConfig>,
    /// `[kiosk]` as the config and Settings give it (the menu's Kiosk page
    /// edits it also outside kiosk mode).
    pub kiosk_cfg: kiosk::KioskConfig,
    /// The kiosk settings were saved from the menu (only then Settings
    /// writes them, so a hand-written `[kiosk]` is not frozen).
    pub kiosk_set: bool,
    /// Detectors switched off when the window opens, and whether that was
    /// set in the menu (only then Settings writes it).
    pub detectors_off: Vec<bitfrost_core::watch::Detector>,
    pub detectors_set: bool,
    /// Local time for quiet hours: minutes after local midnight (None:
    /// unknown, never quiet). Set by the program; tests use a fake clock.
    pub local_clock: Option<fn() -> Option<u16>>,
    /// Burn-in protection: seconds per shift step (tests shorten it).
    pub burn_step_s: f64,
    /// Burn-in protection without kiosk mode (tests); kiosk mode always
    /// has it.
    pub burn_in: bool,
}

impl Default for ViewOptions {
    fn default() -> Self {
        ViewOptions {
            privacy: Privacy::Office,
            lang: Lang::En,
            promo: PromoConfig::default(),
            show_hud: true,
            show_overlay: false,
            seed: 1,
            post: PostSettings::default(),
            fullscreen: false,
            monitor: None,
            labels: true,
            label_count: 6,
            audio: AudioSettings::default(),
            audio_device: false,
            show_legend: false,
            show_help: false,
            layout: LayoutConfig::default(),
            config_path: None,
            resize_debounce: 0.0,
            names_saved: false,
            scale_factor: 1.0,
            quality: Some(quality::Preset::High),
            menu_at_start: false,
            start_mode: menu::StartMode::Menu,
            profile: bitfrost_probe::synth::DemoProfile::Home,
            state_dir: None,
            start_error: None,
            lang_explicit: false,
            kiosk: None,
            kiosk_cfg: kiosk::KioskConfig::default(),
            kiosk_set: false,
            detectors_off: Vec::new(),
            detectors_set: false,
            local_clock: None,
            burn_step_s: burnin::STEP_S,
            burn_in: false,
        }
    }
}

/// Keyboard-level actions (SPEC 9.1).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    ToggleHud,
    ToggleOverlay,
    TogglePrivacy,
    ToggleFreeze,
    ToggleBloom,
    ToggleTrails,
    ToggleScanlines,
    ToggleCrt,
    ToggleLabels,
    ToggleSound,
    VolumeUp,
    VolumeDown,
    ToggleHelp,
    ToggleLegend,
    NextLanguage,
    /// Next layout preset (G).
    NextLayout,
    /// Next panel (Tab).
    NextPanel,
    /// Active panel full screen and back (Z).
    ToggleZoom,
    /// Next source of the active panel (S).
    NextSource,
    /// Scene of the active panel by number key (1-9).
    Scene(u8),
    /// Trigram cube filter (V).
    NextFilter,
    /// Trigram cube: one cube or LAN and Internet side by side (D).
    ToggleSplit,
    /// Topology map: next Internet grouping key (O).
    NextGroup,
    /// Esc: closes an open overlay or the info card; false when none was open.
    CloseOverlay,
    /// N: name the LAN device of the open info card.
    NameDevice,
}

fn panel_privacy(p: &mut Panel, pr: Privacy) {
    if let SceneImpl::Rain(r) = &mut p.scene {
        r.privacy = pr;
    }
}

/// The window: panels, shared aggregates, HUD. Independent of the window
/// system so that `snapshot` can drive it offscreen.
pub struct Viewer {
    pub ctx: GpuCtx,
    atlas: Atlas,
    shared: Arc<GpuShared>,
    overlay: Overlay,
    pub panels: Vec<Panel>,
    pub preset: Preset,
    pub active: usize,
    pub zoomed: bool,
    size: (u32, u32),
    /// Window minimised / zero area: nothing is rendered, input still flows.
    minimized: bool,
    /// Render targets were rebuilt once after an uncaptured GPU error.
    recovered: bool,
    /// The window should reconfigure its surface (after a GPU error).
    surface_reset: bool,
    /// A new size waits for the debounce (clock when first seen).
    pending_resize: Option<Option<f64>>,
    /// Even the lowest quality ran out of GPU memory: panels are not drawn.
    gpu_exhausted: bool,
    /// Out-of-memory state for the HUD (translated; empty = none).
    gpu_warn: String,
    /// Log the GPU memory after this frame's submit (targets rebuilt).
    log_mem: bool,
    /// Scene and source of panels outside the current layout (by index).
    parked: std::collections::HashMap<usize, (SceneKind, SourceSel)>,
    layout_cfg: LayoutConfig,
    picks: PickTable,
    flow_stats: FlowStatsMap,
    flow_info: FlowInfoMap,
    /// Names of hosts (announcements, DNS answers, LAN vendors).
    hosts: HostDir,
    last_touch: f64,
    pub audio: Audio,
    hud: Hud,
    pub stats: Stats,
    pub batch: TextBatch,
    icons: IconBatch,
    pub ui: Ui,
    pub show_help: bool,
    pub show_legend: bool,
    pub card: Option<Card>,
    /// Naming the card's LAN device (N): the text typed so far.
    pub name_edit: Option<String>,
    /// Label font size of the last frame (px; tests).
    label_px: f32,
    /// Open anomaly card: (incident id, click position).
    pub anomaly_card: Option<(u32, (f32, f32))>,
    /// Glitch of every panel after an alert (decays), and its band seed.
    alert_glitch: f32,
    alert_seed: u32,
    /// Flow picked with the info card (trigram filter "one flow").
    selected: u32,
    toast: Option<(String, f64)>,
    lang_switched_at: f64,
    pub opts: ViewOptions,
    pub frozen: bool,
    sim_time: f64,
    /// Clock of the last frame (toasts, card ages).
    sim_wall: f64,
    config_checked: f64,
    config_mtime: Option<std::time::SystemTime>,
    config_seen: bool,
    events: Vec<Event>,
    pids: Vec<u32>,
    /// Strings for the scenes and the sound: everything except anomaly
    /// updates and info-level anomalies (those live in the anomaly box).
    strings: Vec<StringEvent>,
    /// Every string (the HUD).
    hud_strings: Vec<StringEvent>,
    payloads: Vec<PayloadSample>,
    dns: Vec<DnsSample>,
    sources: Vec<bitfrost_core::SourceInfo>,
    /// One of the sources is the synthetic demo (fictional providers).
    demo_source: bool,
    /// Quality preset: automatic choice and step-down (rc5).
    qauto: quality::Auto,
    /// Launcher menu (F10 / Esc).
    pub menu: menu::Menu,
    /// A mode was chosen (or given on the command line); until then only
    /// the menu's background preview runs.
    running: bool,
    /// Name of the feed of the last frame (the menu says what runs).
    feed_name: String,
    /// Generation of the capture-mode snapshot last taken from the feed.
    net_gen: u64,
    /// Encrypted DNS flows (DoT, DoH) and when they last carried a packet
    /// (rc9, the tree's caption).
    enc_dns: std::collections::HashMap<(u8, u32), f64>,
    /// Requests for the window: (what, only a background preview).
    launch: Option<(menu::LaunchReq, bool)>,
    quit: bool,
    settings_dirty: bool,
    pub present_mode: String,
    /// Kiosk mode: the scene rotation of the active panel.
    pub kiosk: Option<kiosk::Director>,
    /// Kiosk mode: what the first panel's camera should follow …
    pub cam: kiosk_cam::CamDirector,
    /// … and what it does follow (None: no director camera on screen).
    pub cam_follow: Option<kiosk_cam::Follow>,
    /// Kiosk mode: quiet hours (brightness, muted sound).
    pub night: kiosk::Night,
    /// Local minutes after midnight and the clock of the last reading.
    local_min: (f64, Option<u16>),
}

impl Viewer {
    pub fn new(
        ctx: GpuCtx,
        format: wgpu::TextureFormat,
        width: u32,
        height: u32,
        opts: ViewOptions,
    ) -> Viewer {
        let t = Instant::now();
        let atlas = Atlas::build();
        atlas.set_prefer_sc(opts.lang == Lang::ZhCn);
        if opts.lang.is_cjk() {
            font::load_sc_async();
        }
        log::info!(
            "glyph atlas: {} glyphs in {:.0} ms",
            atlas.count,
            t.elapsed().as_secs_f64() * 1e3
        );
        let shared = GpuShared::new(&ctx, &atlas, format);
        let overlay = Overlay::new(&ctx, shared.clone(), width, height);
        let (opts_quality, reduced) = (opts.quality, ctx.reduced.is_some());
        let menu_at_start = opts.menu_at_start;
        let audio = if opts.audio_device {
            // A sound backend that panics must not take the viewer down:
            // go on muted.
            let settings = opts.audio;
            match std::panic::catch_unwind(move || Audio::new(settings)) {
                Ok(a) => {
                    log::info!("{}", a.hud());
                    a
                }
                Err(_) => {
                    log::warn!("sound: the audio backend failed – continuing without sound");
                    Audio::disabled()
                }
            }
        } else {
            Audio::disabled()
        };
        let mut v = Viewer {
            ctx,
            atlas,
            shared,
            overlay,
            panels: Vec::new(),
            preset: opts.layout.preset,
            active: 0,
            zoomed: false,
            size: (width.max(1), height.max(1)),
            minimized: width == 0 || height == 0,
            recovered: false,
            surface_reset: false,
            pending_resize: None,
            gpu_exhausted: false,
            gpu_warn: String::new(),
            log_mem: false,
            parked: std::collections::HashMap::new(),
            layout_cfg: opts.layout.clone(),
            picks: PickTable::default(),
            flow_stats: FlowStatsMap::default(),
            flow_info: FlowInfoMap::new(),
            hosts: HostDir::new(),
            last_touch: 0.0,
            audio,
            hud: Hud::new(),
            stats: Stats::default(),
            batch: TextBatch::new(),
            icons: IconBatch::default(),
            ui: Ui::new(opts.lang, opts.privacy, opts.promo),
            show_help: opts.show_help,
            show_legend: opts.show_legend,
            card: None,
            name_edit: None,
            label_px: 0.0,
            anomaly_card: None,
            alert_glitch: 0.0,
            alert_seed: 0,
            selected: 0,
            toast: None,
            lang_switched_at: f64::NEG_INFINITY,
            opts,
            frozen: false,
            sim_time: 0.0,
            sim_wall: 0.0,
            config_checked: f64::NEG_INFINITY,
            config_mtime: None,
            config_seen: false,
            events: Vec::new(),
            pids: Vec::new(),
            strings: Vec::new(),
            hud_strings: Vec::new(),
            payloads: Vec::new(),
            dns: Vec::new(),
            sources: Vec::new(),
            demo_source: false,
            qauto: quality::Auto::new(opts_quality, reduced),
            menu: menu::Menu::new(),
            running: !menu_at_start,
            feed_name: String::new(),
            net_gen: u64::MAX,
            enc_dns: Default::default(),
            launch: None,
            quit: false,
            settings_dirty: false,
            present_mode: String::from("offscreen"),
            kiosk: None,
            cam: kiosk_cam::CamDirector::new(),
            cam_follow: None,
            night: kiosk::Night::default(),
            local_min: (f64::NEG_INFINITY, None),
        };
        if let Some(cfg) = v.opts.kiosk.clone() {
            // The first panel (created below) starts on the playlist's
            // first scene.
            let d = kiosk::Director::new(cfg, 0.0);
            match v.layout_cfg.panes.first_mut() {
                Some(p) => p.scene = d.scene,
                None => v.layout_cfg.panes.push(panel::PaneConfig {
                    source: None,
                    scene: d.scene,
                }),
            }
            v.kiosk = Some(d);
        }
        v.shared.set_preset(v.qauto.preset);
        v.menu.state_dir = v.opts.state_dir.clone();
        v.menu.error = v.opts.start_error.clone();
        if menu_at_start {
            v.menu.show();
            v.shared.set_blur(true);
        }
        if let Some(r) = v.ctx.reduced.clone() {
            v.gpu_warn = v.ui.ta("hud-reduced", &[("reason", r.as_str().into())]);
        }
        v.relayout(true);
        v
    }

    /// Reduced mode and why (None = full quality).
    pub fn reduced(&self) -> Option<&str> {
        self.ctx.reduced.as_deref()
    }

    /// The HUD's GPU state line (reduced mode, out of memory).
    pub fn gpu_warning(&self) -> &str {
        &self.gpu_warn
    }

    /// Number of panels on screen.
    pub fn visible(&self) -> usize {
        if self.zoomed { 1 } else { self.preset.count() }
    }

    fn visible_indices(&self) -> Vec<usize> {
        if self.zoomed {
            vec![self.active]
        } else {
            (0..self.preset.count()).collect()
        }
    }

    /// Create panels for the preset and place them. `rebuild`: give the
    /// visible panels render targets of their new size now (otherwise only
    /// the viewports move and the old targets are drawn scaled until the
    /// size settles, see `ViewOptions::resize_debounce`). Hidden panels
    /// (other layouts, zoom) keep only a 1×1 placeholder set, so VRAM holds
    /// exactly what is on screen.
    fn relayout(&mut self, rebuild: bool) {
        let n = self.preset.count();
        let (w, h) = self.size;
        let rects = self.preset.rects(w, h);
        if rebuild {
            self.pending_resize = None;
            self.log_mem = true;
        }
        // Panels outside the layout are dropped with all their GPU memory;
        // their scene and source are remembered for when they come back.
        while self.panels.len() > n {
            let i = self.panels.len() - 1;
            if let Some(p) = self.panels.pop() {
                self.parked.insert(i, (p.scene.kind(), p.source.clone()));
            }
        }
        while self.panels.len() < n {
            let i = self.panels.len();
            let parked = self.parked.remove(&i);
            let kind = parked.as_ref().map_or_else(
                || {
                    self.layout_cfg
                        .panes
                        .get(i)
                        .map_or(SceneKind::default_for(i), |p| p.scene)
                },
                |(k, _)| *k,
            );
            let mut p = Panel::new(&self.ctx, &self.shared, i, rects[i], kind);
            p.source = match parked {
                Some((_, src)) => src,
                None => SourceSel::resolve(
                    self.layout_cfg
                        .panes
                        .get(i)
                        .and_then(|p| p.source.as_deref()),
                    &self.sources,
                    &self.layout_cfg.aliases,
                ),
            };
            panel_privacy(&mut p, self.opts.privacy);
            self.panels.push(p);
        }
        self.active = self.active.min(n - 1);
        let mut place: Vec<(usize, Viewport)> = Vec::new();
        if self.zoomed {
            let full = Viewport {
                x: 0.0,
                y: 0.0,
                w: w as f32,
                h: h as f32,
            };
            place.push((self.active, full));
        } else {
            place.extend(rects.into_iter().enumerate());
        }
        for (i, p) in self.panels.iter_mut().enumerate() {
            if !place.iter().any(|(j, _)| *j == i) && !p.renderer.released() {
                p.fade_from = None;
                p.renderer.release_targets(&self.ctx);
            }
        }
        for (i, r) in place {
            let p = &mut self.panels[i];
            if rebuild || p.renderer.released() {
                p.set_viewport(&self.ctx, r);
            } else {
                p.vp = r;
            }
        }
    }

    /// Rebuild after a debounced resize once the size has been stable
    /// long enough.
    fn settle_resize(&mut self, clock: f64) {
        let Some(since) = self.pending_resize else {
            return;
        };
        let since = *self.pending_resize.insert(Some(since.unwrap_or(clock)));
        if clock - since.unwrap_or(clock) >= self.opts.resize_debounce {
            self.relayout(true);
        }
    }

    /// Out of GPU memory: free every render target, wait for the GPU so the
    /// memory is really back, then rebuild one quality step lower (half
    /// resolution, then no bloom, then no trails). Below the lowest step
    /// the panels stop drawing – the same allocation is never retried in a
    /// loop.
    fn degrade(&mut self) {
        for p in &mut self.panels {
            p.fade_from = None;
            p.renderer.release_targets(&self.ctx);
        }
        gpu::collect(&self.ctx.device, &self.ctx.queue);
        let level = self.shared.quality_level();
        let key = if level >= renderer::Quality::MIN_LEVEL {
            self.gpu_exhausted = true;
            log::error!(
                "GPU out of memory even at the lowest quality – panels are no longer drawn \
                 (close other GPU programs, use a smaller layout or window, restart)"
            );
            "gpu-exhausted"
        } else {
            let level = level + 1;
            self.shared.set_quality_level(level);
            let q = self.shared.quality();
            log::warn!(
                "GPU out of memory: freed all render targets, continuing at render scale {:.0} %, \
                 bloom {}, trails {}",
                q.scale * 100.0,
                if q.bloom { "on" } else { "off" },
                if q.trails { "on" } else { "off" }
            );
            for p in &mut self.panels {
                p.renderer.set_quality(&self.ctx, q);
            }
            self.relayout(true);
            match level {
                1 => "gpu-low-scale",
                2 => "gpu-low-bloom",
                _ => "gpu-low-trails",
            }
        };
        self.gpu_warn = self.ui.t(key);
        let w = self.gpu_warn.clone();
        self.toast(w);
        // Errors caused by the failed allocation (invalid views) are part
        // of this event, not a reason for another rebuild.
        self.ctx.errors.take_rebuild();
        self.recovered = true;
    }

    /// Rebuild the panels' targets for a quality preset (automatic choice,
    /// step-down, Settings).
    fn apply_preset(&mut self, p: quality::Preset) {
        self.shared.set_preset(p);
        let q = self.shared.quality();
        log::info!(
            "quality preset {} ({:?}): render scale {:.0} %, bloom {}, trails {}",
            p.id(),
            self.qauto.reason,
            q.scale * 100.0,
            q.bloom,
            q.trails
        );
        for panel in &mut self.panels {
            panel.renderer.set_quality(&self.ctx, q);
        }
        self.relayout(true);
        if self.qauto.reason == quality::Reason::LowFps {
            let t = self.ui.ta(
                "toast-quality-lowered",
                &[("preset", self.ui.t(p.key()).as_str().into())],
            );
            self.toast(t);
        }
    }

    // ----- launcher menu -----

    /// Open the launcher menu (F10, Esc with nothing to close).
    pub fn open_menu(&mut self) {
        if !self.menu.open {
            self.menu.show();
            self.card = None;
            self.anomaly_card = None;
            self.show_help = false;
            self.show_legend = false;
            self.set_blur(true);
        }
    }

    /// The launcher menu is open over the dimmed, blurred running mode.
    pub fn menu_shown(&self) -> bool {
        self.menu.open && self.shared.blurred()
    }

    /// Open a menu page directly (snapshots, tests).
    pub fn open_menu_page(&mut self, p: menu::Page) {
        self.open_menu();
        self.menu.show_page(p);
    }

    pub fn close_menu(&mut self) {
        if self.menu.open {
            self.menu.open = false;
            self.set_blur(false);
        }
    }

    fn set_blur(&mut self, on: bool) {
        self.shared.set_blur(on);
        let q = self.shared.quality();
        for panel in &mut self.panels {
            panel.renderer.set_quality(&self.ctx, q);
        }
        self.relayout(true);
    }

    /// The settings the menu shows and saves.
    pub fn ui_settings(&self) -> menu::UiSettings {
        menu::UiSettings {
            lang: self.ui.i18n.lang(),
            lang_set: self.opts.lang_explicit,
            privacy: self.ui.privacy,
            scheme: self.audio.scheme(),
            volume: self.audio.volume(),
            quality: (!self.qauto.automatic()).then_some(self.qauto.preset),
            layout: self.preset,
            start: self.opts.start_mode,
            profile: self.opts.profile,
            kiosk: self.kiosk_config(),
            kiosk_set: self.opts.kiosk_set,
            detectors_off: self.opts.detectors_off.clone(),
            detectors_set: self.opts.detectors_set,
        }
    }

    /// The kiosk settings in effect (the running rotation's in kiosk
    /// mode).
    pub fn kiosk_config(&self) -> kiosk::KioskConfig {
        match &self.kiosk {
            Some(d) => d.config().clone(),
            None => self.opts.kiosk_cfg.clone(),
        }
    }

    fn with_menu<R>(&mut self, f: impl FnOnce(&mut menu::Menu, &Ui, &menu::MenuCtx<'_>) -> R) -> R {
        let settings = self.ui_settings();
        let running = self.running.then(|| self.feed_name.clone());
        let cx = menu::MenuCtx {
            settings: &settings,
            running: running.as_deref(),
            quality_now: self.qauto.preset,
            live_available: cfg!(target_os = "linux"),
        };
        f(&mut self.menu, &self.ui, &cx)
    }

    /// A key while the menu is open.
    pub fn menu_key(&mut self, k: menu::MenuKey) {
        let out = self.with_menu(|m, ui, cx| m.key(k, ui, cx));
        self.menu_out(out);
    }

    pub fn menu_text(&mut self, t: &str) {
        self.menu.text(t);
    }

    pub fn menu_click(&mut self, x: f32, y: f32) {
        let out = self.with_menu(|m, ui, cx| m.click(x, y, ui, cx));
        self.menu_out(out);
    }

    pub fn menu_hover(&mut self, x: f32, y: f32) {
        let out = self.with_menu(|m, ui, cx| m.hover(x, y, ui, cx));
        self.menu_out(out);
    }

    fn menu_out(&mut self, out: Option<menu::MenuOut>) {
        use menu::MenuOut;
        let Some(o) = out else {
            return;
        };
        match o {
            MenuOut::Launch(r) => self.launch = Some((r, false)),
            MenuOut::Preview(p) => {
                // Only a demo behind the menu is replaced by another demo;
                // a running capture or replay keeps running.
                if !self.running || self.demo_source {
                    self.launch = Some((menu::LaunchReq::Demo(p), true));
                }
            }
            MenuOut::Resume => self.close_menu(),
            MenuOut::Quit => self.quit = true,
            MenuOut::Set(k, dir) => {
                self.change_setting(k, dir);
                self.settings_dirty = true;
            }
            MenuOut::OpenRepo => match open_url(menu::REPO_URL) {
                Ok(()) => {
                    let t = self.ui.t("menu-note-opened");
                    self.menu.note(t, self.sim_wall);
                }
                Err(e) => self.menu.error = Some(e),
            },
            MenuOut::CopyAddress => match self.menu.copy_address() {
                Ok(()) => {
                    let t = self.ui.t("menu-note-copied");
                    self.menu.note(t, self.sim_wall);
                }
                Err(e) => {
                    self.menu.error = Some(
                        self.ui
                            .ta("menu-copy-failed", &[("error", e.as_str().into())]),
                    )
                }
            },
        }
    }

    fn change_setting(&mut self, k: menu::SetKey, dir: i32) {
        use menu::SetKey;
        let fwd = dir >= 0;
        match k {
            SetKey::Lang => {
                let all = Lang::ALL;
                let i = all
                    .iter()
                    .position(|&l| l == self.ui.i18n.lang())
                    .unwrap_or(0);
                let n = all.len();
                self.opts.lang_explicit = true;
                self.set_lang(all[if fwd { (i + 1) % n } else { (i + n - 1) % n }]);
            }
            SetKey::Privacy => {
                for _ in 0..if fwd { 1 } else { Privacy::ALL.len() - 1 } {
                    self.apply(Action::TogglePrivacy);
                }
                self.hud.sync(&self.ui);
            }
            SetKey::Scheme => {
                let mut s = self.audio.scheme();
                for _ in 0..if fwd {
                    1
                } else {
                    bitfrost_audio::Scheme::ALL.len() - 1
                } {
                    s = s.next();
                }
                self.audio.set_scheme(s);
            }
            SetKey::Volume => self.audio.step_volume(if fwd { 0.1 } else { -0.1 }),
            SetKey::Quality => {
                // automatic, low, medium, high, ultra
                let cur = (!self.qauto.automatic()).then_some(self.qauto.preset);
                let opts: [Option<quality::Preset>; 5] = [
                    None,
                    Some(quality::Preset::Low),
                    Some(quality::Preset::Medium),
                    Some(quality::Preset::High),
                    Some(quality::Preset::Ultra),
                ];
                let i = opts.iter().position(|&o| o == cur).unwrap_or(0);
                let next = opts[if fwd { (i + 1) % 5 } else { (i + 4) % 5 }];
                self.set_quality(next);
            }
            SetKey::Layout => {
                let all = Preset::ALL;
                let i = all.iter().position(|&p| p == self.preset).unwrap_or(0);
                let n = all.len();
                self.preset = all[if fwd { (i + 1) % n } else { (i + n - 1) % n }];
                self.zoomed = false;
                self.relayout(true);
            }
            SetKey::KioskScene(_)
            | SetKey::KioskDwell
            | SetKey::KioskHold
            | SetKey::KioskCamera
            | SetKey::KioskQuietFrom
            | SetKey::KioskQuietUntil
            | SetKey::KioskBrightness => {
                let mut cfg = self.kiosk_config();
                menu::step_kiosk(&mut cfg, k, fwd);
                self.opts.kiosk_cfg = cfg.clone();
                self.opts.kiosk_set = true;
                // A running rotation takes it from now on.
                if let Some(d) = &mut self.kiosk {
                    d.set_config(cfg);
                }
            }
            SetKey::Detector(d) => {
                let off = &mut self.opts.detectors_off;
                match off.iter().position(|&x| x == d) {
                    Some(i) => {
                        off.remove(i);
                    }
                    None => off.push(d),
                }
                // The running source takes it with its next packet.
                bitfrost_core::watch::switches::set_off(off);
                self.opts.detectors_set = true;
            }
            SetKey::Start => {
                let all = menu::StartMode::ALL;
                let i = all
                    .iter()
                    .position(|&m| m == self.opts.start_mode)
                    .unwrap_or(0);
                let n = all.len();
                self.opts.start_mode = all[if fwd { (i + 1) % n } else { (i + n - 1) % n }];
            }
        }
    }

    /// The window starts this (and reports back with [`Viewer::launched`]).
    pub fn take_launch(&mut self) -> Option<(menu::LaunchReq, bool)> {
        self.launch.take()
    }

    /// Quit was chosen in the menu.
    pub fn quit_requested(&self) -> bool {
        self.quit
    }

    /// Settings changed in the menu since the last call (to be saved).
    pub fn take_settings(&mut self) -> Option<menu::UiSettings> {
        std::mem::take(&mut self.settings_dirty).then(|| self.ui_settings())
    }

    /// The window started (or failed to start) a launch request. A real
    /// start closes the menu; a preview keeps it open.
    pub fn launched(&mut self, req: &menu::LaunchReq, preview: bool, result: Result<(), String>) {
        match result {
            Ok(()) => {
                self.reset_data();
                if let menu::LaunchReq::Demo(p) = req
                    && self.opts.profile != *p
                {
                    self.opts.profile = *p;
                    self.settings_dirty = true;
                }
                if !preview {
                    self.running = true;
                    self.close_menu();
                }
            }
            Err(e) => {
                self.menu.error = Some(
                    self.ui
                        .ta("menu-launch-failed", &[("error", e.as_str().into())]),
                );
            }
        }
    }

    /// A new feed replaces the old one: every scene, table and the HUD
    /// start empty (nothing of the old source stays on screen).
    pub fn reset_data(&mut self) {
        for i in 0..self.panels.len() {
            let kind = self.panels[i].scene.kind();
            self.panels[i].wf_bg = Some(Box::default());
            self.panels[i].dns_hist.clear();
            self.panels[i].tunnels.clear();
            self.panels[i].set_scene(&self.ctx, kind);
        }
        self.enc_dns.clear();
        self.picks = PickTable::default();
        self.flow_stats = FlowStatsMap::default();
        self.flow_info = FlowInfoMap::new();
        self.hosts = HostDir::new();
        self.hud = Hud::new();
        self.hud.sync(&self.ui);
        self.stats = Stats::default();
        self.card = None;
        self.anomaly_card = None;
        self.name_edit = None;
        self.selected = 0;
        self.alert_glitch = 0.0;
        self.sources.clear();
        self.demo_source = false;
        self.relayout(true);
    }

    /// Texts and boxes of the last frame that reach outside the window
    /// (the menu must fit at every size).
    pub fn items_outside(&self) -> usize {
        let (w, h) = (self.size.0 as f32 + 0.5, self.size.1 as f32 + 0.5);
        self.batch
            .items
            .iter()
            .filter(|t| {
                let r = t.rect;
                r[0] < -0.5 || r[1] < -0.5 || r[0] + r[2] > w || r[1] + r[3] > h
            })
            .count()
    }

    /// Current quality preset and why (HUD, Settings, tests).
    pub fn quality(&self) -> (quality::Preset, quality::Reason) {
        (self.qauto.preset, self.qauto.reason)
    }

    /// Settings: a fixed preset, or None for automatic.
    pub fn set_quality(&mut self, fixed: Option<quality::Preset>) {
        self.qauto.set(fixed);
        let p = self.qauto.preset;
        if p != self.shared.preset() {
            self.apply_preset(p);
        }
    }

    /// HUD badge: the preset when it is not High or was lowered.
    fn quality_badge(&self) -> String {
        let (p, r) = (self.qauto.preset, self.qauto.reason);
        let name = self.ui.t(p.key());
        match r {
            quality::Reason::LowFps => self
                .ui
                .ta("hud-quality-lowered", &[("preset", name.as_str().into())]),
            _ if p != quality::Preset::High => self
                .ui
                .ta("hud-quality", &[("preset", name.as_str().into())]),
            _ => String::new(),
        }
    }

    /// Quality level of the panels (0 = full, see `renderer::Quality`).
    pub fn quality_level(&self) -> u8 {
        self.shared.quality_level()
    }

    /// The panels stopped drawing (out of memory at the lowest quality).
    pub fn gpu_exhausted(&self) -> bool {
        self.gpu_exhausted
    }

    /// Wait for the GPU and destroy every retired texture (tests, OOM).
    pub fn collect_gpu_garbage(&self) {
        gpu::collect(&self.ctx.device, &self.ctx.queue);
    }

    /// "VRAM targets 93.4 MB, textures 21 …" (F3 overlay, logs).
    pub fn vram_line(&self) -> String {
        let m = gpu::MEM.stats();
        let hal = self.ctx.device.get_internal_counters().hal;
        let drv = hal.texture_memory.read() + hal.buffer_memory.read();
        let mut s = format!(
            "VRAM targets {:.1} MB, textures {}",
            gpu::mib(m.texture_bytes),
            m.textures
        );
        if m.graveyard > 0 {
            s.push_str(&format!(" ({} retiring)", m.graveyard));
        }
        s.push_str(&format!(" · buffers {:.1} MB", gpu::mib(m.buffer_bytes)));
        if drv > 0 {
            s.push_str(&format!(" · wgpu {:.1} MB", gpu::mib(drv as i64)));
        }
        if let Some(g) = self.ctx.guard {
            s.push_str(&format!(" · guard {:.0} MB", gpu::mib(g.limit() as i64)));
        }
        let q = self.shared.quality();
        if q != renderer::Quality::FULL {
            s.push_str(&format!(" · scale {:.0} %", q.scale * 100.0));
        }
        s
    }

    /// Apply a `[layout]` (start-up and hot reload): preset, scenes and
    /// sources of the configured panes.
    pub fn apply_layout(&mut self, cfg: LayoutConfig) {
        self.parked.clear();
        self.preset = cfg.preset;
        self.layout_cfg = cfg.clone();
        self.zoomed = false;
        self.relayout(true);
        for (i, pane) in cfg.panes.iter().enumerate() {
            let Some(p) = self.panels.get_mut(i) else {
                break;
            };
            if p.scene.kind() != pane.scene {
                p.set_scene(&self.ctx, pane.scene);
            }
            p.source = SourceSel::resolve(pane.source.as_deref(), &self.sources, &cfg.aliases);
        }
        let pr = self.opts.privacy;
        for p in &mut self.panels {
            panel_privacy(p, pr);
        }
        log::info!("layout: {}", self.preset.id());
    }

    /// New window size. Zero (minimised window) keeps the panels as they are
    /// and only stops rendering until a real size comes back.
    pub fn resize(&mut self, w: u32, h: u32) {
        if w == 0 || h == 0 {
            self.minimized = true;
            return;
        }
        self.minimized = false;
        if (w, h) == self.size {
            return;
        }
        self.size = (w, h);
        self.overlay.resize(w, h);
        if self.opts.resize_debounce > 0.0 {
            // Restart the wait on every new size; draw the old targets
            // scaled meanwhile.
            self.pending_resize = Some(None);
            self.relayout(false);
        } else {
            self.relayout(true);
        }
    }

    fn toast(&mut self, text: String) {
        log::info!("{text}");
        self.toast = Some((text, self.sim_wall));
    }

    fn scene_name(&self, kind: SceneKind) -> String {
        self.ui.t(kind.name_key())
    }

    fn source_name(&self, sel: &SourceSel) -> String {
        match sel {
            SourceSel::All => self.ui.t("panel-source-all"),
            SourceSel::Id(i) => self
                .sources
                .iter()
                .find(|s| s.id == *i)
                .map_or_else(|| format!("#{i}"), |s| self.ui.plain(&s.name)),
            SourceSel::Missing(n) => self.ui.ta(
                "panel-source-missing",
                &[("source", self.ui.plain(n).as_str().into())],
            ),
        }
    }

    /// Apply a key action; returns false for `CloseOverlay` with nothing open.
    pub fn apply(&mut self, a: Action) -> bool {
        let p = &mut self.opts.post;
        match a {
            Action::CloseOverlay => {
                if self.name_edit.take().is_some() {
                    return true;
                }
                if self.show_help || self.show_legend {
                    self.show_help = false;
                    self.show_legend = false;
                    return true;
                }
                let anomaly = self.anomaly_card.take().is_some();
                return self.card.take().is_some() || anomaly;
            }
            Action::NameDevice => return self.begin_naming(),
            Action::ToggleHelp => {
                self.show_help = !self.show_help;
                self.show_legend = false;
            }
            Action::ToggleLegend => {
                self.show_legend = !self.show_legend;
                self.show_help = false;
            }
            Action::NextLanguage => {
                self.opts.lang_explicit = true;
                self.set_lang(self.ui.i18n.lang().next());
            }
            Action::NextLayout => {
                self.preset = self.preset.next();
                self.zoomed = false;
                self.relayout(true);
                self.toast(
                    self.ui
                        .ta("toast-layout", &[("layout", self.preset.id().into())]),
                );
            }
            Action::NextPanel => {
                let n = self.preset.count();
                self.active = (self.active + 1) % n;
                if self.zoomed {
                    self.relayout(true);
                }
            }
            Action::ToggleZoom => {
                self.zoomed = !self.zoomed;
                self.relayout(true);
            }
            Action::NextSource => {
                let i = self.active;
                let next = self.panels[i].source.next(&self.sources);
                self.panels[i].source = next.clone();
                let name = self.source_name(&next);
                self.toast(
                    self.ui
                        .ta("toast-source", &[("source", name.as_str().into())]),
                );
            }
            Action::Scene(n) => match SceneKind::from_key(n) {
                Some(kind) => {
                    let i = self.active;
                    self.switch_scene(i, kind, false);
                    let name = self.scene_name(kind);
                    self.toast(
                        self.ui
                            .ta("toast-scene", &[("scene", name.as_str().into())]),
                    );
                }
                None => self.toast(self.ui.ta("toast-scene-later", &[("n", (n as u32).into())])),
            },
            Action::NextFilter => {
                let have = self.selected != 0;
                let i = self.active;
                if let SceneImpl::Trigram(t) = &mut self.panels[i].scene {
                    t.filter = t.filter.next(have);
                    t.flow = self.selected;
                    let f = self.ui.t(&format!("tri-filter-{}", t.filter.id()));
                    self.toast(self.ui.ta("toast-filter", &[("filter", f.as_str().into())]));
                } else {
                    self.toast(self.ui.t("toast-filter-none"));
                }
            }
            Action::ToggleSplit => {
                let i = self.active;
                if let SceneImpl::Trigram(t) = &mut self.panels[i].scene {
                    let on = !t.split;
                    t.set_split(on);
                    let k = if on {
                        "toast-split-on"
                    } else {
                        "toast-split-off"
                    };
                    self.toast(self.ui.t(k));
                } else {
                    self.toast(self.ui.t("toast-split-none"));
                }
            }
            Action::NextGroup => {
                let i = self.active;
                if let SceneImpl::Topology(t) = &mut self.panels[i].scene {
                    let g = t.next_group();
                    let by = self.ui.t(&format!("topo-by-{}", g.id()));
                    self.toast(
                        self.ui
                            .ta("toast-topo-group", &[("by", by.as_str().into())]),
                    );
                } else {
                    self.toast(self.ui.t("toast-group-none"));
                }
            }
            Action::ToggleHud => self.opts.show_hud = !self.opts.show_hud,
            Action::ToggleOverlay => self.opts.show_overlay = !self.opts.show_overlay,
            Action::TogglePrivacy => {
                self.opts.privacy = self.opts.privacy.next();
                self.ui.privacy = self.opts.privacy;
                let pr = self.opts.privacy;
                for panel in &mut self.panels {
                    if let SceneImpl::Rain(r) = &mut panel.scene {
                        r.privacy = pr;
                    }
                }
                log::info!("privacy: {}", pr.id());
            }
            Action::ToggleFreeze => self.frozen = !self.frozen,
            Action::ToggleBloom => p.bloom = !p.bloom,
            Action::ToggleTrails => p.trails = !p.trails,
            Action::ToggleScanlines => p.scanlines = !p.scanlines,
            Action::ToggleCrt => {
                p.crt = !p.crt;
                p.chroma = p.crt;
            }
            Action::ToggleLabels => self.opts.labels = !self.opts.labels,
            Action::ToggleSound => self.audio.toggle(),
            Action::VolumeUp => self.audio.step_volume(0.1),
            Action::VolumeDown => self.audio.step_volume(-0.1),
        }
        true
    }

    /// Put `kind` into panel `i` (nothing when it is there already);
    /// `fade`: crossfade from the old scene's last frame (kiosk).
    fn switch_scene(&mut self, i: usize, kind: SceneKind, fade: bool) {
        if self.panels[i].scene.kind() == kind {
            return;
        }
        let (pr, sel, clock) = (self.opts.privacy, self.selected, self.sim_wall);
        let panel = &mut self.panels[i];
        let old = panel.set_scene(&self.ctx, kind);
        if fade && !old.released() {
            panel.fade_from = Some((old, clock));
        }
        panel_privacy(panel, pr);
        if let SceneImpl::Trigram(t) = &mut panel.scene {
            t.flow = sel;
        }
    }

    /// Burn-in shift of the HUD at `clock` (None: off – only kiosk mode
    /// and tests have it).
    fn burn_offset(&self, clock: f64) -> Option<[f32; 2]> {
        (self.kiosk.is_some() || self.opts.burn_in).then(|| {
            burnin::offset_of(
                burnin::phase(clock, self.opts.burn_step_s),
                self.size.1 as f32,
            )
        })
    }

    /// The kiosk line of the HUD: "KIOSK · Planetarium · rotation".
    fn kiosk_text(&self) -> String {
        let Some(d) = &self.kiosk else {
            return String::new();
        };
        let why = match d.why {
            kiosk::Why::Rotation => self.ui.t("kiosk-why-rotation"),
            kiosk::Why::Key => self.ui.t("kiosk-why-key"),
            kiosk::Why::Anomaly(det) => {
                let name = self.ui.t(&format!("watch-det-{}", det.key()));
                self.ui
                    .ta("kiosk-why-anomaly", &[("detector", name.as_str().into())])
            }
        };
        let scene = self.scene_name(d.scene);
        let mut line = self.ui.ta(
            "hud-kiosk",
            &[
                ("scene", scene.as_str().into()),
                ("why", why.as_str().into()),
            ],
        );
        // What the director camera follows (3D scenes).
        if let Some(f) = self.cam_follow {
            let cam = match f {
                kiosk_cam::Follow::Overview => self.ui.t("kiosk-cam-overview"),
                kiosk_cam::Follow::NewDevice => self.ui.t("kiosk-cam-new-device"),
                kiosk_cam::Follow::BusiestFlow => self.ui.t("kiosk-cam-busiest"),
                kiosk_cam::Follow::Anomaly(det) => {
                    let name = self.ui.t(&format!("watch-det-{}", det.key()));
                    self.ui
                        .ta("kiosk-cam-anomaly", &[("detector", name.as_str().into())])
                }
            };
            line.push_str(" · ");
            line.push_str(&cam);
        }
        if self.night.quiet {
            line.push_str(" · ");
            line.push_str(&self.ui.t("kiosk-quiet"));
        }
        line
    }

    /// Panel under window pixel (x, y).
    fn panel_at(&self, x: f32, y: f32) -> Option<usize> {
        self.visible_indices()
            .into_iter()
            .find(|&i| self.panels[i].vp.contains(x, y))
    }

    /// Mouse click (window px): makes the panel active and opens the info
    /// card of the object under the cursor (GPU pick), or closes it.
    pub fn click(&mut self, x: f32, y: f32) -> Option<Card> {
        // The anomaly box (a line, or the box: the newest incident).
        if let Some(id) = self.hud.anomaly_at(x, y) {
            self.anomaly_card = Some((id, (x, y)));
            self.card = None;
            return None;
        }
        self.anomaly_card = None;
        let i = self.panel_at(x, y)?;
        self.active = i;
        let p = &mut self.panels[i];
        let (lx, ly) = ((x - p.vp.x) as u32, (y - p.vp.y) as u32);
        let Panel {
            renderer, scene, ..
        } = p;
        let pid = renderer.pick(&self.ctx, lx, ly, scene.draw3d());
        self.card = pid.and_then(|pid| {
            let key = self.picks.key(pid)?;
            Some(Card {
                key,
                pid,
                panel: i,
                at: (x, y),
            })
        });
        if let Some(c) = &self.card {
            self.selected = c.pid;
            for p in &mut self.panels {
                if let SceneImpl::Trigram(t) = &mut p.scene {
                    t.flow = c.pid;
                }
            }
        }
        self.card
    }

    /// Mouse drag over a panel: rotates its 3D camera.
    pub fn drag(&mut self, x: f32, y: f32, dx: f32, dy: f32) {
        if let Some(i) = self.panel_at(x, y)
            && let Some(cam) = self.panels[i].orbit()
        {
            cam.drag(dx, dy);
        }
    }

    /// Mouse wheel over a panel: camera zoom.
    pub fn wheel(&mut self, x: f32, y: f32, steps: f32) {
        if let Some(i) = self.panel_at(x, y)
            && let Some(cam) = self.panels[i].orbit()
        {
            cam.zoom(steps);
        }
    }

    /// Rasterise new glyphs immediately (snapshots and tests: the picture
    /// must not depend on timing).
    /// GPU time of the last measured frame (timestamp queries), if any.
    pub fn gpu_ms(&self) -> Option<f32> {
        self.overlay.gpu_ms()
    }

    pub fn set_sync_glyphs(&mut self) {
        self.atlas.set_sync(true);
        if self.opts.lang.is_cjk() {
            font::load_sc_blocking();
        }
    }

    pub fn set_lang(&mut self, lang: Lang) {
        self.opts.lang = lang;
        self.ui.i18n.set_lang(lang);
        self.atlas.set_prefer_sc(lang == Lang::ZhCn);
        if lang.is_cjk() {
            font::load_sc_async();
        }
        self.lang_switched_at = self.sim_wall;
        log::info!("language: {}", lang.code());
    }

    /// Sound state in the UI language.
    fn audio_text(&self) -> String {
        match self.audio.hud_state() {
            AudioHud::Muted => self.ui.t("audio-muted"),
            AudioHud::Quiet => self.ui.t("audio-quiet"),
            AudioHud::Volume(v) => self.ui.ta("audio-volume", &[("vol", (v as u32).into())]),
            AudioHud::NoDevice => self.ui.t("audio-no-device"),
            AudioHud::Error => self.ui.t("audio-error"),
            AudioHud::Unsupported => self.ui.t("audio-unsupported"),
        }
    }

    /// Live particles of all visible panels.
    pub fn live_particles(&self) -> (u32, u32, u32) {
        let mut t = (0, 0, 0);
        for i in self.visible_indices() {
            let p = self.panels[i].renderer.live_particles();
            t = (t.0 + p.0, t.1 + p.1, t.2 + p.2);
        }
        t
    }

    /// Advance and render one frame into `target`.
    ///
    /// `wall_dt` is the real frame interval (drives the animation unless
    /// frozen), `clock` the time base for rates (wall clock live, simulated
    /// time in snapshots).
    pub fn frame(&mut self, feed: &mut Feed, wall_dt: f64, clock: f64, target: &wgpu::TextureView) {
        let t0 = Instant::now();
        // Not measured behind the menu: the blurred panels are cheap.
        if !self.menu.open
            && let Some(p) = self.qauto.frame(wall_dt as f32, self.gpu_ms())
        {
            self.apply_preset(p);
        }
        if self.feed_name != feed.name {
            self.feed_name.clone_from(&feed.name);
        }
        let frozen = self.frozen;
        let dt = if frozen { 0.0 } else { wall_dt.clamp(0.0, 0.1) };
        self.sim_time += dt;
        self.sim_wall = clock;
        let now = self.sim_time;
        if self.sources != feed.sources {
            self.sources = feed.sources.clone();
            self.hosts.this_host = bitfrost_core::identity::ThisHost::new(feed.identity.clone());
            self.demo_source = self
                .sources
                .iter()
                .any(|s| s.kind == bitfrost_core::SourceKind::Demo);
            // A new source starts with a fresh capture mode.
            let mut n = bitfrost_core::netmodel::NetSnapshot::default();
            if self.demo_source {
                n.why = bitfrost_core::netmodel::Why::Demo;
            }
            self.hosts.set_net(n);
            self.net_gen = u64::MAX;
            // The DNS history and encrypted flows belong to the old source.
            self.enc_dns.clear();
            for p in &mut self.panels {
                p.dns_hist.clear();
                p.tunnels.clear();
            }
            let cfg = self.layout_cfg.clone();
            for (i, pane) in cfg.panes.iter().enumerate() {
                if let Some(p) = self.panels.get_mut(i) {
                    p.source =
                        SourceSel::resolve(pane.source.as_deref(), &self.sources, &cfg.aliases);
                }
            }
        }
        // Capture mode, local networks and gateways from the classifier.
        if let Some(n) = &feed.net
            && let Ok(snap) = n.lock()
            && snap.generation != self.net_gen
        {
            self.net_gen = snap.generation;
            let snap = snap.clone();
            self.hosts.set_net(snap);
        }
        if !self.minimized {
            self.settle_resize(clock);
        }
        // Our VRAM guard: tracked bytes above the share of the largest
        // device-local heap count as running out of memory.
        if let Some(g) = self.ctx.guard
            && !self.gpu_exhausted
            && !g.allows(gpu::MEM.stats().bytes())
        {
            log::warn!(
                "memory guard: {:.0} MB tracked exceeds {:.0} MB (heap {}), stepping quality down",
                gpu::mib(gpu::MEM.stats().bytes()),
                gpu::mib(g.limit() as i64),
                g.heap
            );
            self.ctx.errors.simulate_oom();
        }
        // Out of GPU memory: one quality step down per event.
        if self.ctx.errors.take_oom() && !self.gpu_exhausted {
            self.degrade();
            self.surface_reset = true;
        }
        // After an uncaptured GPU error (release builds; debug builds
        // panic): rebuild every render target once and let the window
        // reconfigure its surface. Further errors are only counted.
        if self.ctx.errors.take_rebuild() && !self.recovered {
            self.recovered = true;
            self.surface_reset = true;
            log::warn!("GPU error: rebuilding all render targets once");
            for p in &mut self.panels {
                if !p.renderer.released() {
                    p.renderer.recover(&self.ctx);
                }
            }
        }
        self.atlas.pump();
        self.hud.sync(&self.ui);
        self.shared.upload_atlas_cells(&self.ctx.queue, &self.atlas);

        // Input of this frame. The counters and per-flow aggregates keep
        // running while frozen (SCENES 7.1); the scenes get nothing then,
        // and missed events are not replayed later.
        self.events.clear();
        let events = &mut self.events;
        let drained = feed.drain_events(MAX_DRAIN_PER_FRAME, |e| events.push(*e));
        self.pids.clear();
        for e in &self.events {
            self.flow_stats.update(e, clock);
            // Encrypted DNS flows stay counted while they carry packets.
            if let Some(t) = self.enc_dns.get_mut(&(e.source_id, e.flow_id)) {
                *t = now;
            }
            self.pids
                .push(self.picks.id((e.source_id, e.flow_id.max(1))));
            if !frozen && self.kiosk.is_some() && !e.is_disk() {
                self.cam.packet(
                    (e.source_id, e.flow_id),
                    e.len as u32,
                    e.has(bitfrost_core::event::flags::ANOMALY),
                    now,
                );
            }
            if !frozen {
                // Stereo from the far side of the flow (LAN left, Internet
                // right, multicast centre).
                let side = match self.flow_info.get(e.source_id, e.flow_id) {
                    Some(r) => bitfrost_audio::Side::of_ip(&r.remote_ip, r.v6),
                    None => bitfrost_audio::Side::Unknown,
                };
                self.audio.event(e, side, now);
            }
        }
        self.strings.clear();
        self.hud_strings.clear();
        while let Some(s) = feed.pop_string() {
            self.hosts.on_string(&s);
            // Severity drives the presentation (SPEC 2.7): info = the
            // anomaly box only, notice = plus the event log and a soft
            // chime, warn = plus earcon (and the scenes), alert = plus the
            // glitch of every panel and a larger box.
            let note = (s.kind == StrKind::Anomaly)
                .then(|| watch::peek(&s.text))
                .flatten();
            if let Some((Severity::Alert, new)) = note
                && !frozen
            {
                self.alert_glitch = self.alert_glitch.max(if new { 1.0 } else { 0.5 });
                self.alert_seed =
                    watch::decode(&s.text).map_or(0, |n| n.id.wrapping_mul(0x9e37_79b9));
            }
            if note.is_none_or(|(sev, new)| new && sev >= Severity::Warn) {
                self.strings.push(s.clone());
            }
            self.hud_strings.push(s);
        }
        self.payloads.clear();
        while let Some(s) = feed.pop_payload() {
            self.payloads.push(s);
        }
        self.dns.clear();
        while let Some(s) = feed.pop_dns() {
            self.dns.push(s);
        }
        while let Some(r) = feed.pop_flow() {
            if yggdrasil::encrypted_dns(&r) {
                if self.enc_dns.len() >= 4096 {
                    self.enc_dns.retain(|_, t| now - *t < yggdrasil::QUIET_S);
                }
                self.enc_dns.insert((r.source_id, r.flow_id), now);
            }
            self.hosts.on_record(&r);
            if self.kiosk.is_some() {
                self.cam.record(&r);
            }
            self.flow_info.update(r, now);
        }
        if !frozen {
            for s in &self.strings {
                self.audio.string(s, now);
            }
            // A notice is not for the scenes, but it has its own chime.
            for s in self.hud_strings.iter().filter(|s| {
                s.kind == StrKind::Anomaly
                    && watch::peek(&s.text).is_some_and(|(sev, new)| new && sev == Severity::Notice)
            }) {
                self.audio.string(s, now);
            }
            for s in &self.hud_strings {
                self.hud.push_string(s, clock, &self.ui);
            }
            self.alert_glitch = (self.alert_glitch - dt as f32 * 1.8).max(0.0);
            self.audio.tick(now);
            self.hud.tick(dt);
        }
        let mut kiosk_switch = None;
        if !frozen && let Some(d) = &mut self.kiosk {
            // A scene chosen outside the rotation (scene key, `[layout]`
            // reload) counts as chosen with a key: the dwell restarts.
            if let Some(p) = self.panels.first()
                && p.scene.kind() != d.scene
            {
                d.key(p.scene.kind(), now);
            }
            d.observe(
                now,
                kiosk::Input {
                    any: !self.events.is_empty(),
                    packets: self.events.iter().any(|e| !e.is_disk()),
                    dns: !self.dns.is_empty(),
                    payload: !self.payloads.is_empty(),
                },
            );
            for s in &self.hud_strings {
                if s.kind == StrKind::Anomaly
                    && let Some(n) = watch::decode(&s.text)
                {
                    d.anomaly(n.det, n.sev, n.new, now);
                    self.cam.anomaly(n.det, n.sev, n.new, n.culprit(), now);
                }
            }
            // Behind the menu the screen does not change.
            if !self.menu.open {
                kiosk_switch = d.step(now);
                if let Some(f) = self.cam.step(now) {
                    log::info!("kiosk camera: {:?}", f.why);
                }
            }
        }
        // Quiet hours: the local clock is read once a second.
        if let Some(d) = &self.kiosk {
            if clock - self.local_min.0 >= 1.0 || clock < self.local_min.0 {
                self.local_min = (clock, self.opts.local_clock.and_then(|f| f()));
            }
            self.night.step(
                d.config(),
                self.local_min.1,
                d.anomaly_on_screen(now),
                wall_dt as f32,
            );
            self.audio.set_quiet(self.night.quiet);
        }
        if let Some((kind, why)) = kiosk_switch {
            log::info!("kiosk: {} ({why:?})", kind.id());
            self.switch_scene(0, kind, true);
        }
        if clock - self.last_touch >= 1.0 {
            self.last_touch = clock;
            self.flow_stats.expire(clock);
            // Flow records of flows with traffic stay alive (the 3D scenes
            // look up the remote host and the RTT of every packet).
            for key in self.flow_stats.active_since(clock - 1.5) {
                self.flow_info.touch(key.0, key.1, now);
            }
        }

        if self.minimized {
            // Nothing to draw into; the scenes skip this time like a hidden
            // panel does (missed events are not replayed).
            return;
        }
        // A panel whose targets failed to allocate this frame (out of
        // memory just reported) or no memory at all: draw only the HUD.
        let no_panels = self.gpu_exhausted || self.ctx.errors.oom_pending();
        let visible: Vec<usize> = self
            .visible_indices()
            .into_iter()
            .filter(|&i| !self.panels[i].collapsed() && !no_panels)
            .collect();
        let multi = visible.len() > 1;
        let overlay_open = self.show_help || self.show_legend || self.menu.open;
        let burn = self.burn_offset(clock);
        let preset = self.qauto.preset;
        for (vi, &i) in visible.iter().enumerate() {
            let orbit = frozen && i == self.active;
            let p = &mut self.panels[i];
            p.bt.step(orbit, wall_dt as f32);
            p.sim_time += dt;
            let pnow = p.sim_time;
            p.renderer.reclaim(pnow);
            if !frozen {
                // Anomaly notes first: a note leaves the probe before its
                // marked packet, and the predator is the note's culprit.
                if let SceneImpl::Flocks(f) = &mut p.scene {
                    for s in &self.hud_strings {
                        if s.kind == StrKind::Anomaly && p.source.accepts(s.source_id) {
                            f.on_note(&s.text);
                        }
                    }
                }
                for s in &self.hud_strings {
                    if s.kind == StrKind::Anomaly && p.source.accepts(s.source_id) {
                        p.tunnel_note(&s.text, pnow);
                    }
                }
                if let SceneImpl::Topology(t) = &mut p.scene {
                    for s in &self.hud_strings {
                        if s.kind == StrKind::Anomaly && p.source.accepts(s.source_id) {
                            t.on_note(&s.text, pnow);
                        }
                    }
                }
                for (e, &pid) in self.events.iter().zip(&self.pids) {
                    if !p.source.accepts(e.source_id) {
                        continue;
                    }
                    if let Some(h) = &mut p.wf_bg {
                        h.ingest(e, pid);
                    }
                    match &mut p.scene {
                        SceneImpl::Rain(r) => r.ingest(e, pid, pnow, &mut p.renderer),
                        SceneImpl::Waterfall(w) => w.ingest(e, pid),
                        SceneImpl::Trigram(_) => {}
                        SceneImpl::Planetarium(s) => {
                            s.ingest(e, pid, self.flow_info.get(e.source_id, e.flow_id), pnow)
                        }
                        SceneImpl::Collider(s) => {
                            s.ingest(e, pid, self.flow_info.get(e.source_id, e.flow_id), pnow)
                        }
                        SceneImpl::Flocks(s) => {
                            s.ingest(e, pid, self.flow_info.get(e.source_id, e.flow_id), pnow)
                        }
                        SceneImpl::Topology(s) => {
                            s.ingest(e, pid, self.flow_info.get(e.source_id, e.flow_id), pnow)
                        }
                        SceneImpl::Yggdrasil(_) => {}
                    }
                }
                for s in &self.dns {
                    if !p.source.accepts(s.source_id) {
                        continue;
                    }
                    let pid = self.picks.id((s.source_id, s.flow_id.max(1)));
                    p.remember_dns(pnow, pid, s);
                    if let SceneImpl::Yggdrasil(y) = &mut p.scene {
                        y.ingest(s, pid, pnow);
                    }
                }
                if let SceneImpl::Yggdrasil(y) = &mut p.scene {
                    let src = &p.source;
                    let n = self
                        .enc_dns
                        .iter()
                        .filter(|((sid, _), t)| src.accepts(*sid) && now - **t < yggdrasil::QUIET_S)
                        .count();
                    y.set_encrypted(n as u32);
                }
                for s in &self.strings {
                    if !p.source.accepts(s.source_id) {
                        continue;
                    }
                    match &mut p.scene {
                        SceneImpl::Rain(r) => {
                            let text = self.ui.render(&s.text);
                            if let Some(rec) = &mut self.batch.record {
                                rec.push(text.clone());
                            }
                            let pid = self.picks.id((s.source_id, s.flow_id.max(1)));
                            r.on_string(s, pid, &text, pnow, &self.atlas, &mut p.renderer);
                        }
                        SceneImpl::Collider(c) => {
                            let text = self.ui.render(&s.text);
                            let pid = self.picks.id((s.source_id, s.flow_id.max(1)));
                            c.on_string(s, pid, &text, pnow);
                        }
                        SceneImpl::Topology(t) if s.kind == StrKind::Device => {
                            t.on_device_string(&s.text, pnow);
                        }
                        _ => {}
                    }
                }
                for s in &self.payloads {
                    if !p.source.accepts(s.source_id) {
                        continue;
                    }
                    if let SceneImpl::Trigram(t) = &mut p.scene {
                        let pid = self.picks.id((s.source_id, s.flow_id.max(1)));
                        let origin =
                            origin::Origin::of_record(self.flow_info.get(s.source_id, s.flow_id));
                        t.ingest(s, pid, origin, pnow);
                    }
                }
            }
            match &mut p.scene {
                SceneImpl::Rain(r) => {
                    if !frozen {
                        r.tick(pnow, dt, &self.atlas, &mut p.renderer);
                    }
                    let (start, bytes) = r.take_glyph_upload();
                    p.renderer.upload_glyphs(&self.ctx.queue, start, bytes);
                    r.glyphs_uploaded();
                    if self.last_touch == clock {
                        for (src, fid) in r.active_keys() {
                            self.flow_info.touch(src, fid, now);
                        }
                    }
                }
                SceneImpl::Waterfall(w) => {
                    w.tick(pnow);
                    w.upload(&self.ctx);
                }
                SceneImpl::Trigram(t) => {
                    t.set_budget(trigram::SAMPLE_BUDGET * preset.budget());
                    t.set_fade(preset.trigram_fade_s());
                    t.tick(pnow);
                    t.set_view(p.vp.w, p.vp.h, self.opts.scale_factor);
                    t.upload(&self.ctx);
                }
                SceneImpl::Planetarium(s) => {
                    s.set_budget(planetarium::COMET_BUDGET * preset.budget());
                    s.tick(pnow);
                    s.upload(&self.ctx);
                }
                SceneImpl::Collider(s) => {
                    s.set_budget(collider::TRACK_BUDGET * preset.budget());
                    s.tick(pnow);
                    s.upload(&self.ctx);
                }
                SceneImpl::Yggdrasil(s) => {
                    s.set_budget(yggdrasil::PULSE_BUDGET * preset.budget());
                    s.tick(pnow);
                    s.upload(&self.ctx);
                }
                SceneImpl::Flocks(s) => {
                    s.tick(pnow);
                    s.upload(&self.ctx);
                }
                SceneImpl::Topology(s) => {
                    s.set_demo(self.demo_source);
                    s.tick(pnow, Some(&self.hosts));
                    s.upload(&self.ctx);
                }
            }
            let _ = vi;
            let director = i == 0
                && self
                    .kiosk
                    .as_ref()
                    .is_some_and(|d| d.config().director_camera)
                && matches!(
                    p.scene.kind(),
                    SceneKind::Planetarium
                        | SceneKind::Topology
                        | SceneKind::Yggdrasil
                        | SceneKind::Flocks
                        | SceneKind::Trigram
                );
            if i == 0 {
                self.cam_follow = None;
            }
            if director {
                // The kiosk director camera: toward a real object the scene
                // draws, else the overview (and the HUD says which).
                let goal = self.cam.focus.subject.as_ref().and_then(|s| p.locate(s));
                if !frozen {
                    p.director_frame(goal, dt as f32);
                }
                self.cam_follow = Some(match goal {
                    Some(_) => self.cam.focus.why,
                    None => kiosk_cam::Follow::Overview,
                });
            }
            if !frozen {
                if !director {
                    p.autoframe(dt as f32);
                }
                if let Some(h) = &mut p.wf_bg {
                    h.tick(pnow);
                }
            }

            p.camera = p.frame_camera();
        }

        self.stats.drained = drained as u32;
        self.stats.update_counters(clock, feed.counters.snapshot());

        // HUD
        self.batch.clear();
        let source_names: Vec<String> = feed.sources.iter().map(|s| s.name.clone()).collect();
        let demo_phase = feed
            .stage
            .as_ref()
            .and_then(|s| {
                bitfrost_probe::home::Phase::from_u8(s.load(std::sync::atomic::Ordering::Relaxed))
            })
            .map(|p| self.ui.t(p.key()))
            .unwrap_or_default();
        let adapter = format!(
            "{} ({:?}, {:?})",
            self.ctx.info.name, self.ctx.info.backend, self.ctx.info.device_type
        );
        let audio_text = if self.opts.audio_device {
            self.audio_text()
        } else {
            String::new()
        };
        let snap = feed.counters.snapshot();
        let probe_ratio = if snap.payload_samples > 0 {
            (snap.payload_packets as f64 / snap.payload_samples as f64).round() as u32
        } else {
            1
        };
        let panel_huds: Vec<PanelHud> = visible
            .iter()
            .map(|&i| {
                let p = &self.panels[i];
                let kind = p.scene.kind();
                let title = self.ui.ta(
                    "panel-title",
                    &[
                        ("n", (i as u32 + 1).into()),
                        ("scene", self.scene_name(kind).as_str().into()),
                        ("source", self.source_name(&p.source).as_str().into()),
                    ],
                );
                let status = match &p.scene {
                    SceneImpl::Rain(_) => String::new(),
                    SceneImpl::Waterfall(w) => w.status(&self.ui),
                    SceneImpl::Trigram(t) => t.status(&self.ui, probe_ratio),
                    SceneImpl::Planetarium(s) => s.status(&self.ui),
                    SceneImpl::Collider(s) => s.status(&self.ui),
                    SceneImpl::Yggdrasil(s) => s.status(&self.ui),
                    SceneImpl::Flocks(s) => s.status(&self.ui),
                    SceneImpl::Topology(s) => s.status(&self.ui),
                };
                PanelHud {
                    rect: [p.vp.x, p.vp.y, p.vp.w, p.vp.h],
                    title,
                    status,
                    active: i == self.active,
                    frozen: frozen && p.bt.active(),
                }
            })
            .collect();
        let active = &self.panels[self.active];
        let legend = active.scene.legend();
        let (sampling, flows) = match &active.scene {
            SceneImpl::Rain(r) => (r.sampling(), r.active_flows()),
            SceneImpl::Trigram(t) => ((t.sampling(), 1), self.flow_stats.len()),
            SceneImpl::Waterfall(_) => ((1, 1), self.flow_stats.len()),
            SceneImpl::Planetarium(s) => ((s.sampling(), 1), self.flow_stats.len()),
            SceneImpl::Collider(s) => ((s.sampling(), 1), self.flow_stats.len()),
            SceneImpl::Yggdrasil(s) => ((s.sampling(), 1), self.flow_stats.len()),
            SceneImpl::Flocks(s) => ((s.sampling(), 1), self.flow_stats.len()),
            SceneImpl::Topology(s) => ((s.sampling(), 1), self.flow_stats.len()),
        };
        let card_lines = self.flow_card_lines(clock);
        let card_device = self.card_device().is_some();
        let anomaly_lines = self
            .anomaly_card
            .and_then(|(id, at)| Some((at, self.hud.anomaly_card(id, &self.ui)?)));
        let card = match &anomaly_lines {
            Some((at, l)) => Some(CardHud {
                at: *at,
                lines: l,
                trigram_hint: false,
                anomaly: true,
                device: false,
                naming: false,
            }),
            None => self.card.zip(card_lines.as_ref()).map(|(c, l)| CardHud {
                at: c.at,
                lines: l,
                trigram_hint: self
                    .panels
                    .iter()
                    .any(|p| matches!(p.scene, SceneImpl::Trigram(_))),
                anomaly: false,
                device: card_device,
                naming: self.name_edit.is_some(),
            }),
        };
        let toast = self
            .toast
            .as_ref()
            .filter(|(_, t)| clock - t < TOAST_S && clock >= *t)
            .map(|(s, _)| s.as_str());
        let gpu_ms = self.overlay.gpu_ms();
        let particles = self.live_particles();
        let dropped_spawns: u64 = self
            .panels
            .iter()
            .map(|p| p.renderer.dropped_spawns())
            .sum();
        let vram = if self.opts.show_overlay {
            self.vram_line()
        } else {
            String::new()
        };
        let gpu_warn = self.gpu_warn.clone();
        let quality_badge = self.quality_badge();
        // The capture mode and why it was chosen (not for the demo).
        let mode_line = self.hosts.mode_text(&self.ui);
        let kiosk_line = self.kiosk_text();
        let source_line = if self.demo_source {
            feed.name.clone()
        } else {
            format!("{} · {mode_line}", feed.name)
        };
        let info = HudInfo {
            vram: &vram,
            gpu_warn: &gpu_warn,
            quality: &quality_badge,
            source: &source_line,
            mode: &mode_line,
            kiosk: &kiosk_line,
            // Burn-in protection: kiosk screens run for days.
            burn,
            brightness: self.night.level,
            sources: &source_names,
            frozen,
            flows,
            show_hud: self.opts.show_hud && !self.menu.open,
            show_overlay: self.opts.show_overlay && !self.menu.open,
            show_help: self.show_help && !self.menu.open,
            show_legend: self.show_legend && !self.menu.open,
            adapter: &adapter,
            resolution: self.size,
            present: &self.present_mode,
            gpu_ms,
            particles,
            dropped_spawns,
            post: self.opts.post,
            clock,
            time: now as f32,
            audio: &audio_text,
            demo: feed
                .sources
                .iter()
                .any(|s| s.kind == bitfrost_core::SourceKind::Demo),
            demo_phase: &demo_phase,
            sound_sampling: if self.opts.audio_device {
                self.audio.sampling()
            } else {
                1
            },
            sampling,
            scene_key: active.scene.kind().name_key(),
            legend: &legend,
            lang_switched: clock - self.lang_switched_at,
            panels: &panel_huds,
            multi,
            card,
            toast,
        };
        self.icons.clear();
        self.hud.build(
            &mut self.batch,
            &mut self.icons,
            &self.atlas,
            &self.stats,
            &info,
            &self.ui,
        );
        // Scene labels last: the HUD is laid out by now, so they keep off
        // its boxes where this frame draws them (a box that just appeared,
        // grew or moved included).
        for &i in &visible {
            let p = &mut self.panels[i];
            let pnow = p.sim_time;
            // Panel text: labels, 3D axis labels.
            p.text.clear();
            if self.batch.record.is_some() && p.text.record.is_none() {
                p.text.record = Some(Vec::new());
            }
            // HUD boxes of this frame over this panel, in panel px.
            let avoid: Vec<[f32; 4]> = self
                .hud
                .boxes
                .borrow()
                .iter()
                .map(|(_, b)| [b[0] - p.vp.x, b[1] - p.vp.y, b[2], b[3]])
                .filter(|b| {
                    b[0] < p.vp.w && b[1] < p.vp.h && b[0] + b[2] > 0.0 && b[1] + b[3] > 0.0
                })
                .collect();
            let cx = LabelCtx {
                atlas: &self.atlas,
                ui: &self.ui,
                view_proj: p.camera.view_proj,
                w: p.vp.w,
                h: p.vp.h,
                avoid,
                hosts: &self.hosts,
                selected: self.selected,
                dpi: self.opts.scale_factor,
            };
            self.label_px = cx.font_size();
            if !overlay_open {
                match &p.scene {
                    SceneImpl::Rain(r) => {
                        if self.opts.labels && !p.bt.active() {
                            r.labels(
                                pnow,
                                &mut p.text,
                                &cx,
                                &self.flow_info,
                                self.opts.label_count,
                            );
                        }
                    }
                    SceneImpl::Waterfall(s) => s.labels(&mut p.text, &cx),
                    SceneImpl::Trigram(s) => s.labels(&mut p.text, &cx),
                    SceneImpl::Planetarium(s) => s.labels(&mut p.text, &cx),
                    SceneImpl::Collider(s) => s.labels(&mut p.text, &cx),
                    SceneImpl::Yggdrasil(s) => s.labels(&mut p.text, &cx),
                    SceneImpl::Flocks(s) => s.labels(&mut p.text, &cx),
                    SceneImpl::Topology(s) => s.labels(&mut p.text, &cx),
                }
            }
            if let Some(rec) = &mut self.batch.record
                && let Some(r) = &mut p.text.record
            {
                rec.append(r);
            }
            let empty = WavesGpu::default();
            let waves = match &p.scene {
                SceneImpl::Rain(r) => r.waves(pnow),
                _ => empty,
            };
            let (glitch, glitch_seed) = match &p.scene {
                SceneImpl::Rain(r) if r.glitch >= self.alert_glitch => {
                    (r.glitch.min(1.0), r.glitch_seed)
                }
                _ => (self.alert_glitch.min(1.0), self.alert_seed),
            };
            // Quiet hours dim the labels with the scene.
            let bright = self.night.level;
            if bright < 1.0 {
                for it in &mut p.text.items {
                    for c in &mut it.color[..3] {
                        *c *= bright;
                    }
                }
            }
            let params = FrameParams {
                brightness: bright,
                time: pnow as f32,
                dt: dt as f32,
                post_dt: if p.bt.active() {
                    wall_dt.clamp(0.0, 0.1) as f32
                } else {
                    dt as f32
                },
                post: self.opts.post,
                glitch,
                glitch_seed,
                waves: &waves,
                text: &p.text.items,
                camera: p.camera,
            };
            p.renderer.prepare(&self.ctx, &self.atlas, &params);
        }

        if self.menu.open {
            let settings = self.ui_settings();
            let running = self.running.then(|| self.feed_name.clone());
            let cx = menu::MenuCtx {
                settings: &settings,
                running: running.as_deref(),
                quality_now: self.qauto.preset,
                live_available: cfg!(target_os = "linux"),
            };
            let (w, h) = (self.size.0 as f32, self.size.1 as f32);
            self.menu
                .draw(&mut self.batch, &self.atlas, &self.ui, &cx, w, h, clock);
        }
        self.overlay.prepare(
            &self.ctx,
            &self.atlas,
            now as f32,
            &self.batch.items,
            &self.icons.shapes,
            &self.icons.sparks,
        );

        let mut encoder = self
            .ctx
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("frame"),
            });
        self.overlay.begin(&mut encoder, target);
        for &i in &visible {
            let p = &mut self.panels[i];
            let Panel {
                renderer,
                scene,
                vp,
                fade_from,
                ..
            } = p;
            // Kiosk crossfade: the old scene's last frame, the new scene
            // mixed over it.
            let t = fade_from.as_ref().map_or(1.0, |(_, at)| {
                ((clock - at) / kiosk::FADE_S).clamp(0.0, 1.0)
            });
            if t >= 1.0 {
                *fade_from = None;
            }
            if let Some((old, _)) = fade_from {
                old.encode_last_frame(&mut encoder, target, *vp);
            }
            renderer.opacity = t as f32;
            renderer.encode(&mut encoder, target, *vp, scene.draw3d());
        }
        self.overlay.encode(&mut encoder, target);
        self.ctx.queue.submit([encoder.finish()]);
        gpu::frame_submitted(&self.ctx.device, &self.ctx.queue);
        self.overlay.after_submit(&self.ctx);
        if std::mem::take(&mut self.log_mem) {
            log::info!("{}", self.vram_line());
        }

        let cpu_ms = t0.elapsed().as_secs_f64() as f32 * 1e3;
        self.stats.frame(wall_dt, cpu_ms);
    }

    /// True when nothing should be rendered (zero-size window).
    pub fn minimized(&self) -> bool {
        self.minimized
    }

    /// True once after a GPU error: the window should reconfigure its surface.
    pub fn take_surface_reset(&mut self) -> bool {
        std::mem::take(&mut self.surface_reset)
    }

    /// Re-composite the last frame offscreen and return it as RGBA8.
    pub fn capture_last(&self) -> anyhow::Result<(u32, u32, Vec<u8>)> {
        let (w, h) = self.size;
        let fmt = self.shared.output_format;
        let tex = capture::offscreen_target(&self.ctx, w, h, fmt);
        let view = tex.create_view(&wgpu::TextureViewDescriptor {
            label: Some("capture target view"),
            ..Default::default()
        });
        let mut encoder = self
            .ctx
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("capture"),
            });
        self.overlay.clear(&mut encoder, &view);
        for i in self.visible_indices() {
            let p = &self.panels[i];
            p.renderer.encode_output_again(&mut encoder, &view, p.vp);
        }
        self.overlay.encode_again(&mut encoder, &view);
        self.ctx.queue.submit([encoder.finish()]);
        let rgba = capture::read_rgba(&self.ctx, &tex, w, h, fmt)?;
        Ok((w, h, rgba))
    }

    /// Hot reload of `[layout]` (at most once a second): a changed file is
    /// parsed; a valid layout is applied, an invalid one keeps the old
    /// layout and shows the error as a toast.
    pub fn poll_config(&mut self, clock: f64) {
        if clock - self.config_checked < 1.0 {
            return;
        }
        self.config_checked = clock;
        let Some(path) = self.opts.config_path.clone() else {
            return;
        };
        let mtime = std::fs::metadata(&path).and_then(|m| m.modified()).ok();
        if mtime == self.config_mtime {
            return;
        }
        let first = self.config_mtime.is_none() && !self.config_seen;
        self.config_mtime = mtime;
        self.config_seen = true;
        if first {
            return;
        }
        let parsed = std::fs::read_to_string(&path)
            .map_err(|e| e.to_string())
            .and_then(|t| panel::parse_layout(&t));
        match parsed {
            Ok((Some(cfg), warnings)) => {
                for w in &warnings {
                    log::warn!("{w}");
                }
                if cfg != self.layout_cfg || cfg.preset != self.preset {
                    self.apply_layout(cfg);
                    self.toast(self.ui.ta(
                        "toast-layout-reloaded",
                        &[("layout", self.preset.id().into())],
                    ));
                }
            }
            Ok((None, _)) => {}
            Err(e) => {
                log::warn!("config {}: {e}", path.display());
                self.toast(self.ui.t("toast-layout-error"));
            }
        }
    }

    /// HUD boxes of the last frame (name, window px), the card included.
    pub fn hud_boxes(&self) -> Vec<(String, [f32; 4])> {
        self.hud.boxes.borrow().clone()
    }

    /// Lit pixels of `rgba` (`w`×`h`, the last frame) outside the projected
    /// content box of the first panel, its labels and the HUD: drawing that
    /// left its object (a streak across the panel). 0 for scenes without
    /// a content box.
    pub fn stray_pixels(&self, rgba: &[u8], w: u32, h: u32) -> u64 {
        let Some(p) = self.panels.first() else {
            return 0;
        };
        let Some(c) = p.content_px() else { return 0 };
        // Room for the point size, bloom and anti-aliasing.
        let m = 0.04 * p.vp.h + 6.0;
        let bx = [
            c[0] + p.vp.x - m,
            c[1] + p.vp.y - m,
            c[2] + p.vp.x + m,
            c[3] + p.vp.y + m,
        ];
        let mut keep: Vec<[f32; 4]> = p
            .text
            .label_boxes
            .iter()
            .map(|b| {
                [
                    b[0] + p.vp.x - 4.0,
                    b[1] + p.vp.y - 4.0,
                    b[2] + 8.0,
                    b[3] + 8.0,
                ]
            })
            .collect();
        keep.extend(self.hud.boxes.borrow().iter().map(|(_, b)| *b));
        let mut n = 0u64;
        for y in 0..h {
            for x in 0..w {
                let i = ((y * w + x) * 4) as usize;
                let Some(px) = rgba.get(i..i + 3) else {
                    continue;
                };
                if px.iter().copied().max().unwrap_or(0) < 48 {
                    continue;
                }
                let (fx, fy) = (x as f32, y as f32);
                if fx >= bx[0] && fx <= bx[2] && fy >= bx[1] && fy <= bx[3] {
                    continue;
                }
                if keep
                    .iter()
                    .any(|b| fx >= b[0] && fx <= b[0] + b[2] && fy >= b[1] && fy <= b[1] + b[3])
                {
                    continue;
                }
                n += 1;
            }
        }
        n
    }

    /// Record every text drawn from now on (tests).
    pub fn record_text(&mut self) {
        self.batch.record = Some(Vec::new());
        for p in &mut self.panels {
            p.text.record = Some(Vec::new());
        }
    }

    /// The texts drawn since the last call.
    pub fn take_text(&mut self) -> Vec<String> {
        let panels = self.panels.iter_mut().map(|p| &mut p.text.record);
        std::iter::once(&mut self.batch.record)
            .chain(panels)
            .flatten()
            .flat_map(std::mem::take)
            .collect()
    }

    /// Scene labels of the last frame (window px) and every place where one
    /// covers another label or a HUD box (tests, snapshots).
    pub fn label_report(&self) -> (Vec<[f32; 4]>, Vec<String>) {
        let hud = self.hud.boxes.borrow();
        let mut labels: Vec<[f32; 4]> = Vec::new();
        for i in self.visible_indices() {
            let p = &self.panels[i];
            if p.collapsed() {
                continue;
            }
            for b in &p.text.label_boxes {
                labels.push([b[0] + p.vp.x, b[1] + p.vp.y, b[2], b[3]]);
            }
        }
        // Half a pixel of slack (rounding of the box edges).
        let shrink = |b: [f32; 4]| [b[0] + 0.5, b[1] + 0.5, b[2] - 1.0, b[3] - 1.0];
        let mut bad = Vec::new();
        for (i, a) in labels.iter().enumerate() {
            for b in &labels[i + 1..] {
                if labelstyle::overlaps(shrink(*a), shrink(*b)) {
                    bad.push(format!("label {a:?} covers label {b:?}"));
                }
            }
            for (n, b) in hud.iter() {
                if labelstyle::overlaps(shrink(*a), *b) {
                    bad.push(format!("label {a:?} covers {n} {b:?}"));
                }
            }
        }
        (labels, bad)
    }

    /// Lines of the open info card at `clock` (tests, snapshots).
    pub fn card_lines(&self, clock: f64) -> Option<Vec<(String, String)>> {
        if let Some((id, _)) = self.anomaly_card {
            return self.hud.anomaly_card(id, &self.ui);
        }
        self.flow_card_lines(clock)
    }

    /// The flow info card's lines (with the name being typed, if any).
    fn flow_card_lines(&self, clock: f64) -> Option<Vec<(String, String)>> {
        let c = self.card?;
        let src = self
            .sources
            .iter()
            .find(|s| s.id == c.key.0)
            .map_or(String::new(), |s| s.name.clone());
        let mut lines = infocard::lines(
            c.key,
            self.flow_stats.get(c.key),
            self.flow_info.get(c.key.0, c.key.1),
            &src,
            clock,
            &self.ui,
        );
        // Provider of the far side (Internet): the real snapshot, or the
        // fictional demo table, marked as demo data.
        if let Some(r) = self.flow_info.get(c.key.0, c.key.1)
            && origin::Origin::of_ip(&r.remote_ip, r.v6) == origin::Origin::Internet
            && let Some(a) = topology::provider(&r.remote_ip, r.v6, self.demo_source)
        {
            let v = if self.ui.privacy.hides() {
                "▒▒▒".to_string()
            } else if a.demo {
                format!("AS{} {} · {}", a.asn, a.name, self.ui.t("topo-demo-data"))
            } else {
                format!("AS{} {}", a.asn, a.name)
            };
            lines.push((self.ui.t("card-provider"), v));
        }
        // This host on either side: its addresses from the system (or
        // inferred) and the routing table's gateway.
        if let Some(r) = self.flow_info.get(c.key.0, c.key.1)
            && (self.hosts.this_host.is_this(&r.local_ip, r.v6)
                || self.hosts.this_host.is_this(&r.remote_ip, r.v6))
            && let Some(a) = self.hosts.this_host_text(&self.ui)
        {
            lines.push((self.ui.t("card-this-host"), a));
            if let Some(g) = self.hosts.gateway_text(&self.ui) {
                lines.push((self.ui.t("card-gateway"), g));
            }
        }
        // Mirror mode: a flow of (or through) an inferred gateway shows the
        // evidence that made it one.
        if self.hosts.net.mirror()
            && let Some(r) = self.flow_info.get(c.key.0, c.key.1)
        {
            let net = &self.hosts.net;
            let g = net
                .gateway_of(&r.local_ip, r.v6, Some(&r.local_mac))
                .or_else(|| net.gateway_of(&r.remote_ip, r.v6, Some(&r.remote_mac)));
            if let Some(g) = g {
                let who = match (g.ips.first(), g.mac) {
                    (Some(ip), _) => self.ui.render(&bitfrost_core::markup::ip(&ip.to_string())),
                    (None, Some(m)) => infocard::device_value(&m, &self.ui),
                    (None, None) => String::new(),
                };
                lines.push((self.ui.t("card-gateway"), who));
                lines.push((
                    self.ui.t("card-gateway-evidence"),
                    hosts::HostDir::gateway_evidence(g, &self.ui),
                ));
            }
        }
        if let Some(b) = &self.name_edit {
            lines.push((self.ui.t("card-name-edit"), format!("{b}▌")));
        }
        Some(lines)
    }

    /// Display scale factor changed (window moved to another monitor).
    pub fn set_scale_factor(&mut self, f: f32) {
        self.opts.scale_factor = f.clamp(0.5, 4.0);
    }

    /// Font size of the scene labels in the last frame (px).
    pub fn label_px(&self) -> f32 {
        self.label_px
    }

    /// The LAN device of the open info card (what N names).
    pub fn card_device(&self) -> Option<[u8; 6]> {
        let c = self.card?;
        infocard::lan_device(self.flow_info.get(c.key.0, c.key.1)?)
    }

    /// N: start naming the card's LAN device (its current name to edit).
    /// False (with a toast) when the card shows no LAN device.
    pub fn begin_naming(&mut self) -> bool {
        if self.card.is_none() || self.anomaly_card.is_some() {
            return false;
        }
        match self.card_device() {
            Some(mac) => {
                self.name_edit = Some(bitfrost_core::devnames::get(&mac).unwrap_or_default());
                true
            }
            None => {
                let t = self.ui.t("toast-name-lan-only");
                self.toast(t);
                false
            }
        }
    }

    /// Typed text while naming (ignored otherwise).
    pub fn naming_input(&mut self, text: &str) {
        if let Some(b) = self.name_edit.as_mut() {
            for c in text.chars().filter(|c| !c.is_control()) {
                if b.chars().count() < bitfrost_core::devnames::MAX_CHARS {
                    b.push(c);
                }
            }
        }
    }

    pub fn naming_backspace(&mut self) {
        if let Some(b) = self.name_edit.as_mut() {
            b.pop();
        }
    }

    /// Enter: save the name (empty = remove it). Live capture writes it to
    /// the known-devices state file; demo and replay keep it for this
    /// session.
    pub fn finish_naming(&mut self) -> bool {
        let Some(name) = self.name_edit.take() else {
            return false;
        };
        let Some(mac) = self.card_device() else {
            return false;
        };
        bitfrost_core::devnames::set(mac, &name, bitfrost_core::devnames::Origin::User);
        let key = match (name.trim().is_empty(), self.opts.names_saved) {
            (true, _) => "toast-name-removed",
            (false, true) => "toast-name-saved",
            (false, false) => "toast-name-session",
        };
        let t = self.ui.t(key);
        self.toast(t);
        true
    }

    /// Window size.
    /// The visible panels' rectangles (x, y, w, h in px) and the cameras of
    /// their last frame (rc9 regression tests: no black panel, no NaN).
    pub fn panel_frames(&self) -> Vec<([f32; 4], glam::Mat4, &'static str)> {
        self.visible_indices()
            .into_iter()
            .map(|i| {
                let p = &self.panels[i];
                (
                    [p.vp.x, p.vp.y, p.vp.w, p.vp.h],
                    p.camera.view_proj,
                    p.scene.kind().id(),
                )
            })
            .collect()
    }

    pub fn size(&self) -> (u32, u32) {
        self.size
    }

    /// Filter of the active panel's trigram cube (tests).
    pub fn trigram_filter(&self) -> Option<Filter> {
        match &self.panels.get(self.active)?.scene {
            SceneImpl::Trigram(t) => Some(t.filter),
            _ => None,
        }
    }
}

/// Open a web page in the system browser (About → repository).
pub fn open_url(url: &str) -> Result<(), String> {
    let mut cmd = if cfg!(windows) {
        let mut c = std::process::Command::new("explorer");
        c.arg(url);
        c
    } else if cfg!(target_os = "macos") {
        let mut c = std::process::Command::new("open");
        c.arg(url);
        c
    } else {
        let mut c = std::process::Command::new("xdg-open");
        c.arg(url);
        c
    };
    cmd.stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn()
        .map(|_| ())
        .map_err(|e| format!("cannot open {url}: {e}"))
}
