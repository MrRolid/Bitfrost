// The program, shared by both binaries: `bitfrost` (main.rs; a GUI
// application on Windows) and `bitfrost-console` (console.rs; Windows users
// run it to see the output of `diag` and errors in the terminal). Included
// with `include!`, so no inner attributes here.

use std::path::PathBuf;
use std::process::ExitCode;

use anyhow::{Result, bail};
use clap::{Args, Parser, Subcommand};

use bitfrost_audio::{AudioSettings, Scale};
use bitfrost_probe::synth::{DemoOptions, DemoProfile};
use bitfrost_view::i18n::Lang;
use bitfrost_view::panel::{PaneConfig, Preset, SceneKind};
use bitfrost_view::ui::Privacy;
use bitfrost_view::{Post, SnapshotOptions, SnapshotSource, ViewOptions};

mod cmd;
mod config;
mod diag;
mod netid;
mod fatal;
mod launch;
mod locale;
mod watchcmd;

#[derive(Parser)]
#[command(
    name = "bitfrost",
    version = bitfrost_view::VERSION,
    about = "Bitfrost – live matrix-style visualisation of data flow"
)]
struct Cli {
    /// Without a command: the launcher menu (or what Settings → start mode
    /// says)
    #[command(subcommand)]
    cmd: Option<Cmd>,
    /// Kiosk mode for a lobby screen: fullscreen without the menu, the
    /// pointer hidden, scenes in rotation ([kiosk] in the config). Without a
    /// command it captures live (the demo where it cannot); also with
    /// demo, run and replay
    #[arg(long, global = true)]
    kiosk: bool,
}

#[derive(Subcommand)]
enum Cmd {
    /// All in one process: live capture from an interface + display
    Run(RunArgs),
    /// Probe only: capture and send to viewers (M7)
    Probe(StubArgs),
    /// Viewer only, connected to probes (M7)
    View(StubArgs),
    /// Synthetic traffic generator for all classes + display in a window
    Demo(DemoArgs),
    /// Replay a pcap/pcapng capture into a window
    Replay(ReplayArgs),
    /// Offscreen render of N frames to PNG (no window)
    Snapshot(SnapshotArgs),
    /// Benchmark the classifier on a pcap (pps, ns/packet, median, p99)
    Bench(BenchArgs),
    /// The Watcher without a window: anomalies with evidence to stdout
    Watch(WatchArgs),
    /// List interfaces, disks and WiFi adapters
    List,
    /// Check the system: GPU adapters (and which one would be used), sound
    /// devices, built-in files (on Windows run bitfrost-console.exe diag)
    Diag,
    /// Generate a synthetic pcap (all traffic classes, no real data)
    GenPcap(GenPcapArgs),
    /// Offline sound render (sonification) to WAV with the same synth as live
    AudioRender(AudioRenderArgs),
}

#[derive(Args)]
struct StubArgs {
    #[arg(trailing_var_arg = true, allow_hyphen_values = true, hide = true)]
    rest: Vec<String>,
}

#[derive(Args, Clone)]
struct Common {
    /// Privacy level: lab, office, stealth, promo (0–3 also accepted; default from the config, else office)
    #[arg(long, value_parser = parse_privacy)]
    privacy: Option<Privacy>,
    /// UI language: en, cs, ja, de, zh-CN, es (default from the config, else the system's, else en)
    #[arg(long, value_parser = parse_lang)]
    lang: Option<Lang>,
    /// Start with the legend open (as L)
    #[arg(long)]
    legend: bool,
    /// Start with the key help open (as ? / F1)
    #[arg(long)]
    help_overlay: bool,
    /// Synthetic generator seed
    #[arg(long, default_value_t = 1)]
    seed: u64,
    /// Synthetic traffic intensity multiplier
    #[arg(long, default_value_t = 1.0)]
    intensity: f32,
    /// Demo traffic: 0 silent (no new flows, running ones end), 1 calm, 2 normal, 3 busy
    #[arg(long, default_value_t = 2, value_parser = clap::value_parser!(u8).range(0..=3))]
    traffic: u8,
    /// Demo: wide port scans every 15 s (a diagonal ridge in the waterfall; office profile)
    #[arg(long)]
    scan: bool,
    /// Demo profile: home (default; a household, real packets, a timeline with staged attacks)
    /// or office (the busy office machine, every traffic class)
    #[arg(long, value_parser = parse_profile)]
    profile: Option<DemoProfile>,
    /// Panel layout: 1, 2, 1+2, 2x2, 3x3 (default from [layout], else 1)
    #[arg(long, value_parser = parse_preset)]
    layout: Option<Preset>,
    /// Scene of the first panel: rain, waterfall, trigram, planetarium, collider, yggdrasil, flocks, topology
    #[arg(long)]
    scene: Option<String>,
    /// Hide the HUD
    #[arg(long)]
    no_hud: bool,
    /// Show the performance overlay (as F3)
    #[arg(long)]
    overlay: bool,
    /// Disable bloom
    #[arg(long)]
    no_bloom: bool,
    /// Disable trails
    #[arg(long)]
    no_trails: bool,
    /// Disable scanlines
    #[arg(long)]
    no_scanlines: bool,
    /// Enable CRT curvature and chromatic aberration
    #[arg(long)]
    crt: bool,
    /// Quality preset: auto (from the measured GPU time; the window's default), low, medium, high, ultra
    #[arg(long, value_parser = parse_quality)]
    quality: Option<config::QualityChoice>,
    #[command(flatten)]
    audio: AudioArgs,
}

#[derive(Args, Clone)]
struct AudioArgs {
    /// Config file (default ~/.config/bitfrost/bitfrost.toml if it exists)
    #[arg(long, value_name = "FILE")]
    config: Option<PathBuf>,
    /// Start muted (sound is on by default; M toggles)
    #[arg(long)]
    mute: bool,
    /// Volume 0–1
    #[arg(long, value_parser = parse_unit)]
    volume: Option<f32>,
    /// Scale: minor_pentatonic, dorian, phrygian
    #[arg(long, value_parser = parse_scale)]
    scale: Option<Scale>,
    /// Tempo in BPM (sixteenth-note grid)
    #[arg(long, value_parser = clap::value_parser!(u16).range(40..=240))]
    bpm: Option<u16>,
    /// Sound scheme: ambient, retro, minimal (only anomalies and returns), off
    #[arg(long, value_parser = parse_scheme)]
    sound_scheme: Option<bitfrost_audio::Scheme>,
}

impl AudioArgs {
    fn settings(&self) -> Result<AudioSettings> {
        Ok(self.with_config(config::load(self.config.as_deref())?.audio))
    }

    fn with_config(&self, mut s: AudioSettings) -> AudioSettings {
        if self.mute {
            s.enabled = false;
        }
        if let Some(v) = self.volume {
            s.volume = v;
        }
        if let Some(sc) = self.scale {
            s.scale = sc;
        }
        if let Some(b) = self.bpm {
            s.bpm = b as f32;
        }
        if let Some(sc) = self.sound_scheme {
            s.scheme = sc;
        }
        s
    }
}

fn parse_scheme(s: &str) -> Result<bitfrost_audio::Scheme, String> {
    bitfrost_audio::Scheme::parse(s)
        .ok_or_else(|| format!("unknown sound scheme '{s}' (ambient, retro, minimal, off)"))
}

fn parse_privacy(s: &str) -> Result<Privacy, String> {
    Privacy::parse(s)
        .ok_or_else(|| format!("unknown privacy level '{s}' (lab, office, stealth, promo)"))
}

fn parse_profile(s: &str) -> Result<DemoProfile, String> {
    DemoProfile::parse(s).ok_or_else(|| format!("unknown demo profile '{s}' (home, office)"))
}

impl Common {
    /// The demo source: `--scan` alone selects the office profile (only it
    /// has the wide scans); otherwise home unless `--profile` says office.
    fn demo(&self) -> Result<DemoOptions> {
        let profile = match (self.profile, self.scan) {
            (Some(DemoProfile::Home), true) => {
                bail!("--scan belongs to --profile office (home stages its own port scan)")
            }
            (Some(p), _) => p,
            (None, true) => DemoProfile::Office,
            (None, false) => DemoProfile::Home,
        };
        Ok(DemoOptions {
            profile,
            seed: self.seed,
            intensity: self.intensity,
            traffic: self.traffic,
            scan: self.scan,
        })
    }
}

fn parse_lang(s: &str) -> Result<Lang, String> {
    Lang::parse(s).ok_or_else(|| format!("unknown language '{s}' (en, cs, ja, de, zh-CN, es)"))
}

fn parse_unit(s: &str) -> Result<f32, String> {
    match s.trim().parse::<f32>() {
        Ok(v) if (0.0..=1.0).contains(&v) => Ok(v),
        _ => Err(format!("expected a number 0–1, got '{s}'")),
    }
}

fn parse_scale(s: &str) -> Result<Scale, String> {
    Scale::parse(s)
        .ok_or_else(|| format!("unknown scale '{s}' (minor_pentatonic, dorian, phrygian)"))
}

#[derive(Args)]
struct AudioRenderArgs {
    #[command(flatten)]
    audio: AudioArgs,
    /// Source: synthetic generator (default unless --replay or --empty)
    #[arg(long, conflicts_with_all = ["replay", "empty"])]
    demo: bool,
    /// Source: pcap/pcapng file through the real classifier (looped)
    #[arg(long, value_name = "FILE", conflicts_with = "empty")]
    replay: Option<PathBuf>,
    /// Source: no events (silence test – only the cricket may sound)
    #[arg(long)]
    empty: bool,
    /// Playback speed for --replay
    #[arg(long, default_value_t = 1.0)]
    speed: f64,
    /// Demo traffic: 0 silent, 1 calm, 2 normal, 3 busy
    #[arg(long, default_value_t = 2, value_parser = clap::value_parser!(u8).range(0..=3))]
    traffic: u8,
    /// Demo profile: home (default) or office
    #[arg(long, value_parser = parse_profile)]
    profile: Option<DemoProfile>,
    /// Duration in seconds
    #[arg(long, default_value_t = 60.0)]
    seconds: f32,
    /// Output WAV (16 bit, 48 kHz, stereo)
    #[arg(long, default_value = "bitfrost-audio.wav")]
    out: PathBuf,
    /// Synthetic generator seed
    #[arg(long, default_value_t = 1)]
    seed: u64,
    /// Synthetic traffic intensity multiplier
    #[arg(long, default_value_t = 1.0)]
    intensity: f32,
}

impl Common {
    fn view(&self) -> Result<ViewOptions> {
        let cfg = config::load(self.audio.config.as_deref())?;
        let mut layout = cfg.layout.clone().unwrap_or_default();
        if let Some(p) = self.layout {
            layout.preset = p;
        }
        if let Some(s) = &self.scene {
            let scene = match SceneKind::parse(s) {
                Ok(k) => k,
                Err(true) => bail!(
                    "scene '{s}' is planned but not implemented yet (available: rain, waterfall, trigram, planetarium, collider, yggdrasil, flocks, topology)"
                ),
                Err(false) => bail!(
                    "unknown scene '{s}' (available: rain, waterfall, trigram, planetarium, collider, yggdrasil, flocks, topology)"
                ),
            };
            match layout.panes.first_mut() {
                Some(p) => p.scene = scene,
                None => layout.panes.push(PaneConfig {
                    source: None,
                    scene,
                }),
            }
        }
        let (lang, lang_explicit) = locale::resolve(self.lang, cfg.language);
        Ok(ViewOptions {
            layout,
            config_path: cfg.path.clone(),
            privacy: start_privacy(self.privacy, cfg.privacy),
            lang,
            lang_explicit,
            promo: cfg.promo,
            show_legend: self.legend,
            show_help: self.help_overlay,
            show_hud: !self.no_hud,
            show_overlay: self.overlay,
            seed: self.seed,
            post: Post {
                bloom: !self.no_bloom,
                trails: !self.no_trails,
                scanlines: !self.no_scanlines,
                crt: self.crt,
                chroma: self.crt,
            },
            audio: self.audio.with_config(cfg.audio),
            quality: self
                .quality
                .or(cfg.quality)
                .unwrap_or(config::QualityChoice::Auto)
                .fixed(),
            kiosk_cfg: cfg.kiosk.clone(),
            kiosk_set: cfg.kiosk_set,
            detectors_off: cfg.detectors_off(),
            detectors_set: cfg.detectors_set,
            local_clock: Some(locale::local_minutes),
            ..ViewOptions::default()
        })
    }
}

/// `--privacy`, else the config / Settings, else office (also in kiosk
/// mode: a lobby screen shows no more than an office one unless asked to).
fn start_privacy(flag: Option<Privacy>, config: Option<Privacy>) -> Privacy {
    flag.or(config).unwrap_or(Privacy::Office)
}

/// Kiosk mode over the window's options: fullscreen, no menu at start, the
/// `[kiosk]` rotation.
fn apply_kiosk(opts: &mut ViewOptions, kiosk: bitfrost_view::kiosk::KioskConfig) {
    opts.kiosk = Some(kiosk);
    opts.fullscreen = true;
    opts.menu_at_start = false;
}

fn parse_quality(s: &str) -> Result<config::QualityChoice, String> {
    config::QualityChoice::parse(s)
        .ok_or_else(|| format!("unknown quality '{s}' (auto, low, medium, high, ultra)"))
}

/// `--mode --gateway --local-net` (rc7); over `[capture]` in the config.
#[derive(Args, Clone, Default)]
struct NetArgs {
    /// Capture mode: auto (mirror when the interface has no address or its own addresses are in
    /// under 2 % of the packets), host, mirror (a switch mirror / SPAN port: no "this host")
    #[arg(long, value_parser = parse_mode)]
    mode: Option<bitfrost_core::netmodel::Mode>,
    /// The gateway (IP or MAC) instead of the one inferred from traffic; repeat for several
    #[arg(long, value_name = "IP|MAC", value_parser = parse_gateway)]
    gateway: Vec<bitfrost_core::netmodel::GatewaySpec>,
    /// A local network (CIDR, e.g. 10.20.0.0/16); repeat. Exactly these are LAN, the rest Internet
    #[arg(long = "local-net", value_name = "CIDR", value_parser = parse_cidr)]
    local_net: Vec<bitfrost_core::netmodel::Cidr>,
}

impl NetArgs {
    /// Put the flags over the config's `[capture]`.
    fn apply(&self, mut w: bitfrost_core::watch::WatchConfig) -> bitfrost_core::watch::WatchConfig {
        let c = &mut w.capture;
        if let Some(m) = self.mode {
            c.mode = m;
        }
        if !self.gateway.is_empty() {
            c.gateways.clone_from(&self.gateway);
        }
        if !self.local_net.is_empty() {
            c.local_nets.clone_from(&self.local_net);
        }
        w
    }
}

fn parse_mode(s: &str) -> Result<bitfrost_core::netmodel::Mode, String> {
    bitfrost_core::netmodel::Mode::parse(s)
        .ok_or_else(|| format!("unknown capture mode '{s}' (auto, host, mirror)"))
}

fn parse_gateway(s: &str) -> Result<bitfrost_core::netmodel::GatewaySpec, String> {
    bitfrost_core::netmodel::GatewaySpec::parse(s).ok_or_else(|| {
        format!("'{s}' is neither an IP address nor a MAC address (aa:bb:cc:dd:ee:ff)")
    })
}

fn parse_cidr(s: &str) -> Result<bitfrost_core::netmodel::Cidr, String> {
    bitfrost_core::netmodel::Cidr::parse(s)
        .ok_or_else(|| format!("'{s}' is not a network like 10.20.0.0/16"))
}

#[derive(Args)]
struct DemoArgs {
    #[command(flatten)]
    common: Common,
    #[command(flatten)]
    window: WindowArgs,
}

#[derive(Args, Clone)]
struct WindowArgs {
    /// Start in fullscreen
    #[arg(long)]
    fullscreen: bool,
    /// Monitor index for fullscreen
    #[arg(long)]
    monitor: Option<usize>,
}

#[derive(Args)]
struct RunArgs {
    #[command(flatten)]
    common: Common,
    #[command(flatten)]
    window: WindowArgs,
    /// Interface to capture on; repeat for more sources (default: the default-route interface)
    #[arg(long = "iface", short = 'i')]
    ifaces: Vec<String>,
    /// How many bytes of each packet to read
    #[arg(long, default_value_t = 512, value_parser = clap::value_parser!(u32).range(64..=65535))]
    snaplen: u32,
    /// Promiscuous mode (also see others' unicast on a mirrored port; requires CAP_NET_ADMIN)
    #[arg(long)]
    promisc: bool,
    #[command(flatten)]
    net: NetArgs,
}

#[derive(Args)]
struct WatchArgs {
    /// Interface to capture on; repeat for more sources (default: the default-route interface)
    #[arg(long = "iface", short = 'i')]
    ifaces: Vec<String>,
    /// How many bytes of each packet to read
    #[arg(long, default_value_t = 512, value_parser = clap::value_parser!(u32).range(64..=65535))]
    snaplen: u32,
    /// Promiscuous mode (also see others' unicast on a mirrored port; requires CAP_NET_ADMIN)
    #[arg(long)]
    promisc: bool,
    /// Read a .pcap / .pcapng file instead of capturing (as fast as possible)
    #[arg(long, value_name = "FILE", conflicts_with_all = ["ifaces", "demo"])]
    replay: Option<PathBuf>,
    /// Watch the synthetic demo (with --profile; runs in real time)
    #[arg(long, conflicts_with = "ifaces")]
    demo: bool,
    /// Demo profile: home (default) or office
    #[arg(long, value_parser = parse_profile, requires = "demo")]
    profile: Option<DemoProfile>,
    /// One JSON object per line (anomalies, updates of open incidents, summaries)
    #[arg(long)]
    json: bool,
    /// Seconds between per-detector summaries (also printed on exit)
    #[arg(long, default_value_t = 600, value_parser = clap::value_parser!(u64).range(1..))]
    summary_every: u64,
    /// Privacy level of the evidence: lab, office, stealth, promo (default from the config, else lab)
    #[arg(long, value_parser = parse_privacy)]
    privacy: Option<Privacy>,
    /// Language of the text output: en, cs, ja, de, zh-CN, es (default from the config, else the system's, else en)
    #[arg(long, value_parser = parse_lang)]
    lang: Option<Lang>,
    /// Config file (default ~/.config/bitfrost/bitfrost.toml if it exists)
    #[arg(long, value_name = "FILE")]
    config: Option<PathBuf>,
    #[command(flatten)]
    net: NetArgs,
}

#[derive(Args)]
struct ReplayArgs {
    #[command(flatten)]
    common: Common,
    #[command(flatten)]
    window: WindowArgs,
    /// A .pcap or .pcapng file
    file: PathBuf,
    /// Playback speed (2.0 = double)
    #[arg(long, default_value_t = 1.0)]
    speed: f64,
    /// Start over at the end of the file
    #[arg(long = "loop")]
    looped: bool,
    #[command(flatten)]
    net: NetArgs,
}

#[derive(Args)]
struct BenchArgs {
    /// A .pcap or .pcapng file
    file: PathBuf,
    /// Number of measured passes (each with an empty flow table)
    #[arg(long, default_value_t = 5)]
    passes: u32,
}

#[derive(Args)]
struct GenPcapArgs {
    /// Output file
    #[arg(long, default_value = "bitfrost-synth.pcap")]
    out: PathBuf,
    /// Capture length in seconds
    #[arg(long, default_value_t = 30.0)]
    seconds: f64,
    /// Connections-per-second multiplier
    #[arg(long, default_value_t = 1.0)]
    rate: f64,
    /// Generator seed
    #[arg(long, default_value_t = 1)]
    seed: u64,
}

#[derive(Args)]
struct SnapshotArgs {
    #[command(flatten)]
    common: Common,
    /// Data source: synthetic generator (default unless --replay)
    #[arg(long, conflicts_with = "replay")]
    demo: bool,
    /// Data source: pcap/pcapng file through the real classifier (looped)
    #[arg(long, value_name = "FILE")]
    replay: Option<PathBuf>,
    /// Playback speed for --replay
    #[arg(long, default_value_t = 1.0)]
    speed: f64,
    /// Resolution WxH
    #[arg(long, default_value = "1920x1080", value_parser = parse_size)]
    size: (u32, u32),
    /// Number of simulated frames (the last one is saved)
    #[arg(long, default_value_t = 360)]
    frames: u32,
    /// Simulated frame rate
    #[arg(long, default_value_t = 60.0)]
    fps: f32,
    /// Output PNG
    #[arg(long, default_value = "bitfrost-snapshot.png")]
    out: PathBuf,
    /// Silence test: render 1 more second after the last frame and check the image did not change
    #[arg(long)]
    check_still: bool,
    /// Press Space (bullet time) before this frame
    #[arg(long, value_name = "FRAME")]
    freeze_at: Option<u32>,
    /// Click at FRAME,X,Y (opens the info card of the object there)
    #[arg(long, value_name = "FRAME,X,Y", value_parser = parse_click)]
    click: Option<(u32, f32, f32)>,
    /// Also save every EVERY-th frame from FROM on as <out>-<frame>.png
    #[arg(long, value_name = "FROM,EVERY", value_parser = parse_sequence)]
    sequence: Option<(u32, u32)>,
    /// Display scale factor to render for (1.0 = 100 %, 2.0 = 200 %)
    #[arg(long, default_value_t = 1.0, value_parser = parse_scale_factor)]
    scale_factor: f32,
    /// Show the launcher menu on this page: main, demo, live, replay, settings, kiosk, detectors, devices, about
    #[arg(long, value_name = "PAGE", value_parser = parse_menu_page)]
    menu: Option<bitfrost_view::menu::Page>,
    /// Kiosk quiet hours: render as if the local time were HH:MM (snapshots never read the clock)
    #[arg(long, value_name = "HH:MM", value_parser = parse_local_time)]
    local_time: Option<u16>,
    #[command(flatten)]
    net: NetArgs,
}

fn parse_local_time(s: &str) -> Result<u16, String> {
    let bad = || format!("'{s}' is not a time like 23:30");
    let (h, m) = s.trim().split_once(':').ok_or_else(bad)?;
    if m.len() != 2 {
        return Err(bad());
    }
    match (h.parse::<u16>(), m.parse::<u16>()) {
        (Ok(h), Ok(m)) if h < 24 && m < 60 => Ok(h * 60 + m),
        _ => Err(bad()),
    }
}

/// `snapshot --local-time`: the fixed local time the snapshot renders at.
static SNAPSHOT_MINUTE: std::sync::atomic::AtomicU16 = std::sync::atomic::AtomicU16::new(0);

fn snapshot_minute() -> Option<u16> {
    Some(SNAPSHOT_MINUTE.load(std::sync::atomic::Ordering::Relaxed))
}

fn parse_menu_page(s: &str) -> Result<bitfrost_view::menu::Page, String> {
    use bitfrost_view::menu::Page;
    Ok(match s.trim().to_ascii_lowercase().as_str() {
        "main" => Page::Main,
        "demo" => Page::Demo,
        "live" => Page::Live,
        "replay" => Page::Replay,
        "settings" => Page::Settings,
        "devices" => Page::Devices,
        "about" => Page::About,
        "kiosk" => Page::Kiosk,
        "detectors" => Page::Detectors,
        _ => {
            return Err(format!(
                "unknown menu page '{s}' (main, demo, live, replay, settings, kiosk, detectors, devices, about)"
            ));
        }
    })
}

fn parse_scale_factor(s: &str) -> Result<f32, String> {
    let f: f32 = s.trim().parse().map_err(|_| format!("bad scale factor '{s}'"))?;
    if !(0.5..=4.0).contains(&f) {
        return Err("the scale factor must be 0.5–4".into());
    }
    Ok(f)
}

fn parse_sequence(s: &str) -> Result<(u32, u32), String> {
    let (a, b) = s
        .split_once(',')
        .ok_or_else(|| format!("expected FROM,EVERY, got '{s}'"))?;
    let from = a.trim().parse().map_err(|_| format!("bad frame '{a}'"))?;
    let every: u32 = b.trim().parse().map_err(|_| format!("bad step '{b}'"))?;
    if every == 0 {
        return Err("EVERY must be at least 1".into());
    }
    Ok((from, every))
}

fn parse_click(s: &str) -> Result<(u32, f32, f32), String> {
    let v: Vec<&str> = s.split(',').map(str::trim).collect();
    let [f, x, y] = v.as_slice() else {
        return Err(format!("expected FRAME,X,Y, got '{s}'"));
    };
    Ok((
        f.parse().map_err(|_| format!("bad frame '{f}'"))?,
        x.parse().map_err(|_| format!("bad x '{x}'"))?,
        y.parse().map_err(|_| format!("bad y '{y}'"))?,
    ))
}

fn parse_preset(s: &str) -> Result<Preset, String> {
    Preset::parse(s).ok_or_else(|| format!("unknown layout '{s}': known are 1, 2, 1+2, 2x2, 3x3"))
}

fn parse_size(s: &str) -> Result<(u32, u32), String> {
    let (w, h) = s
        .split_once(['x', 'X', '×'])
        .ok_or_else(|| format!("expected WxH, got '{s}'"))?;
    let w: u32 = w.trim().parse().map_err(|_| format!("bad width '{w}'"))?;
    let h: u32 = h.trim().parse().map_err(|_| format!("bad height '{h}'"))?;
    if w == 0 || h == 0 {
        return Err("size must be non-zero".into());
    }
    Ok((w, h))
}

fn stub(name: &str, milestone: &str) -> Result<()> {
    bail!("`bitfrost {name}` is not implemented yet (milestone {milestone}).")
}

impl WindowArgs {
    fn apply(&self, mut v: ViewOptions) -> ViewOptions {
        v.fullscreen = self.fullscreen;
        v.monitor = self.monitor;
        v
    }
}

/// The launcher for a window started with `common`'s options, and the
/// menu's fields of the view options.
fn window_setup(
    common: &Common,
    opts: &mut ViewOptions,
    snaplen: u32,
    promisc: bool,
    net: &NetArgs,
) -> Result<Box<dyn bitfrost_view::menu::Launcher>> {
    let cfg = config::load(common.audio.config.as_deref())?;
    let watch = live_switches(&cfg);
    opts.start_mode = cfg.start;
    opts.profile = common.profile.or(cfg.profile).unwrap_or_default();
    opts.state_dir = if cfg.watch.remember_devices {
        bitfrost_probe::known::default_state_dir()
    } else {
        None
    };
    Ok(Box::new(launch::AppLauncher {
        watch: net.apply(watch),
        snaplen,
        promisc,
        demo: DemoOptions {
            profile: opts.profile,
            seed: common.seed,
            intensity: common.intensity,
            traffic: common.traffic,
            scan: false,
        },
    }))
}

/// The Watcher's settings for a source shown in the window: which detectors
/// are off goes to the process-wide switches, so Settings → Detectors can
/// turn any of them on and off while the source runs.
fn live_switches(cfg: &config::Config) -> bitfrost_core::watch::WatchConfig {
    bitfrost_core::watch::switches::set_off(&cfg.detectors_off());
    let mut w = cfg.watch.clone();
    w.disabled.clear();
    w.ret.enabled = true;
    w
}

/// What `bitfrost` without a command starts with.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum StartPlan {
    /// The launcher menu, already open in the first frame, over the dimmed
    /// demo of the last profile.
    Menu,
    /// Settings → start mode "demo" (start directly).
    Demo,
    /// Settings → start mode "live" (start directly; the menu on failure).
    Live,
    /// `--kiosk` or Settings → start mode "kiosk": live capture (the demo
    /// when it cannot start) in kiosk mode.
    Kiosk,
}

/// The start decision: the menu unless the user chose to start directly in
/// Settings (a fresh install has no `settings.toml`, so the menu).
fn start_plan(mode: bitfrost_view::menu::StartMode, kiosk: bool) -> StartPlan {
    use bitfrost_view::menu::StartMode;
    if kiosk {
        return StartPlan::Kiosk;
    }
    match mode {
        StartMode::Menu => StartPlan::Menu,
        StartMode::Demo => StartPlan::Demo,
        StartMode::Live => StartPlan::Live,
        StartMode::Kiosk => StartPlan::Kiosk,
    }
}

/// `bitfrost` without a command: the launcher menu over the demo of the
/// last profile, or what Settings → start mode says.
fn run_default(kiosk: bool) -> Result<()> {
    use bitfrost_view::menu::LaunchReq;
    let Some(Cmd::Demo(a)) = Cli::try_parse_from(["bitfrost", "demo"])?.cmd else {
        unreachable!("demo parses");
    };
    let mut opts = a.window.apply(a.common.view()?);
    let mut launcher = window_setup(&a.common, &mut opts, 512, false, &NetArgs::default())?;
    let demo = LaunchReq::Demo(opts.profile);
    let feed = match start_plan(opts.start_mode, kiosk) {
        StartPlan::Menu => {
            opts.menu_at_start = true;
            launcher.launch(&demo)?
        }
        StartPlan::Demo => launcher.launch(&demo)?,
        StartPlan::Live => {
            let watch = live_switches(&config::load(None)?);
            opts.names_saved = watch.remember_devices;
            match cmd::start_capture(&[], 512, false, watch) {
                Ok(f) => f,
                Err(e) => {
                    log::warn!("start mode live: {e:#} – showing the menu");
                    opts.menu_at_start = true;
                    opts.start_error = Some(format!("{e:#}"));
                    launcher.launch(&demo)?
                }
            }
        }
        StartPlan::Kiosk => {
            let cfg = config::load(None)?;
            apply_kiosk(&mut opts, cfg.kiosk.clone());
            opts.names_saved = cfg.watch.remember_devices;
            let watch = live_switches(&cfg);
            match cmd::start_capture(&[], 512, false, watch) {
                Ok(f) => f,
                Err(e) => {
                    // A lobby screen has nobody to answer a menu: the
                    // demo, marked DEMO in the HUD.
                    log::warn!("kiosk: live capture failed: {e:#} – showing the demo");
                    opts.names_saved = false;
                    launcher.launch(&demo)?
                }
            }
        }
    };
    bitfrost_view::run_window(feed, opts, Some(launcher))
}

fn run(cli: Cli) -> Result<()> {
    let kiosk = cli.kiosk;
    let Some(command) = cli.cmd else {
        return run_default(kiosk);
    };
    if kiosk
        && !matches!(
            command,
            Cmd::Run(_) | Cmd::Demo(_) | Cmd::Replay(_) | Cmd::Snapshot(_)
        )
    {
        bail!("--kiosk needs a window: bitfrost --kiosk, or with demo, run or replay");
    }
    let kiosk_cfg = |c: &Common| -> Result<Option<bitfrost_view::kiosk::KioskConfig>> {
        Ok(if kiosk {
            Some(config::load(c.audio.config.as_deref())?.kiosk)
        } else {
            None
        })
    };
    match command {
        Cmd::Run(a) => {
            let watch = live_switches(&config::load(a.common.audio.config.as_deref())?);
            let watch = a.net.apply(watch);
            // Names given with N go to the known-devices state file.
            let saved = watch.remember_devices;
            let feed = cmd::start_capture(&a.ifaces, a.snaplen, a.promisc, watch)?;
            let mut opts = a.window.apply(a.common.view()?);
            opts.names_saved = saved;
            let launcher = window_setup(&a.common, &mut opts, a.snaplen, a.promisc, &a.net)?;
            if let Some(k) = kiosk_cfg(&a.common)? {
                apply_kiosk(&mut opts, k);
            }
            bitfrost_view::run_window(feed, opts, Some(launcher))
        }
        Cmd::Probe(_) => stub("probe", "M7"),
        Cmd::View(_) => stub("view", "M7"),
        Cmd::Replay(a) => {
            let feed = bitfrost_probe::replay::spawn_replay(
                &a.file,
                bitfrost_probe::replay::ReplayOptions {
                    speed: cmd::check_speed(a.speed)?,
                    looped: a.looped,
                    watch: a
                        .net
                        .apply(live_switches(&config::load(
                            a.common.audio.config.as_deref(),
                        )?)),
                    ..Default::default()
                },
            )?;
            let mut opts = a.window.apply(a.common.view()?);
            let launcher = window_setup(&a.common, &mut opts, 512, false, &a.net)?;
            if let Some(k) = kiosk_cfg(&a.common)? {
                apply_kiosk(&mut opts, k);
            }
            bitfrost_view::run_window(feed, opts, Some(launcher))
        }
        Cmd::Watch(a) => {
            let mut cfg = config::load(a.config.as_deref())?;
            cfg.watch = a.net.apply(cfg.watch);
            let (feed, what) = if let Some(path) = &a.replay {
                let feed = bitfrost_probe::replay::spawn_replay(
                    path,
                    bitfrost_probe::replay::ReplayOptions {
                        speed: 1e6,
                        wait: true,
                        watch: cfg.watch.clone(),
                        ..Default::default()
                    },
                )?;
                (feed, format!("replay {}", path.display()))
            } else if a.demo {
                let profile = a.profile.unwrap_or_default();
                let feed = bitfrost_probe::synth::spawn_demo(&DemoOptions {
                    profile,
                    seed: 1,
                    intensity: 1.0,
                    traffic: 2,
                    scan: false,
                });
                let p = match profile {
                    DemoProfile::Home => "home",
                    DemoProfile::Office => "office",
                };
                (
                    feed,
                    format!("the {p} demo (synthetic, its own [watch] settings)"),
                )
            } else {
                let feed = cmd::start_capture(&a.ifaces, a.snaplen, a.promisc, cfg.watch.clone())?;
                let name = feed.name.clone();
                (feed, name)
            };
            let ui = bitfrost_view::ui::Ui::new(
                locale::resolve(a.lang, cfg.language).0,
                a.privacy.or(cfg.privacy).unwrap_or(Privacy::Lab),
                cfg.promo,
            );
            let learn = if a.demo {
                String::new()
            } else {
                format!(
                    "; learning the network for the first {} s",
                    cfg.watch.learn_ns / 1_000_000_000
                )
            };
            eprintln!(
                "bitfrost watch: {what}{learn}. Passive only: nothing is sent or blocked. \
                 Ctrl-C ends with a summary."
            );
            watchcmd::run(
                feed,
                &ui,
                &watchcmd::Options {
                    json: a.json,
                    summary_every: std::time::Duration::from_secs(a.summary_every),
                    watch: cfg.watch,
                },
            )
        }
        Cmd::Bench(a) => cmd::bench(&a.file, a.passes),
        Cmd::List => cmd::list(),
        Cmd::Diag => diag::run(),
        Cmd::GenPcap(a) => cmd::gen_pcap(&a.out, a.seconds, a.rate, a.seed),
        Cmd::AudioRender(a) => {
            if !(0.1..=3600.0).contains(&a.seconds) {
                bail!("--seconds must be 0.1–3600");
            }
            let source = match &a.replay {
                Some(path) => bitfrost_audio::offline::Source::Replay {
                    path: path.clone(),
                    speed: cmd::check_speed(a.speed)?,
                },
                None if a.empty => bitfrost_audio::offline::Source::Empty,
                None => bitfrost_audio::offline::Source::Demo(DemoOptions {
                    profile: a.profile.unwrap_or_default(),
                    seed: a.seed,
                    intensity: a.intensity,
                    traffic: a.traffic,
                    scan: false,
                }),
            };
            cmd::audio_render(source, a.seconds, a.audio.settings()?, &a.out)
        }
        Cmd::Demo(a) => {
            let demo = a.common.demo()?;
            let feed = bitfrost_probe::synth::spawn_demo(&demo);
            let mut opts = a.window.apply(a.common.view()?);
            let launcher = window_setup(&a.common, &mut opts, 512, false, &NetArgs::default())?;
            opts.profile = demo.profile;
            if let Some(k) = kiosk_cfg(&a.common)? {
                apply_kiosk(&mut opts, k);
            }
            bitfrost_view::run_window(feed, opts, Some(launcher))
        }
        Cmd::Snapshot(a) => {
            let source = match &a.replay {
                Some(path) => SnapshotSource::Replay {
                    path: path.clone(),
                    speed: cmd::check_speed(a.speed)?,
                },
                None => SnapshotSource::Demo,
            };
            let opts = SnapshotOptions {
                source,
                scene: a.common.scene.clone().unwrap_or_else(|| "rain".into()),
                width: a.size.0,
                height: a.size.1,
                frames: a.frames,
                fps: a.fps,
                out: a.out.clone(),
                seed: a.common.seed,
                intensity: a.common.intensity,
                traffic: a.common.traffic,
                check_still: a.check_still,
                scan: a.common.scan,
                profile: a.common.demo()?.profile,
                stray_check: false,
                freeze_at: a.freeze_at,
                click: a.click,
                menu: a.menu,
                labels_every_frame: false,
                capture: a.net.apply(config::load(a.common.audio.config.as_deref())?.watch).capture,
                sequence: a.sequence,
                view: {
                    let v = a.common.view()?;
                    if let Some(m) = a.local_time {
                        SNAPSHOT_MINUTE.store(m, std::sync::atomic::Ordering::Relaxed);
                    }
                    ViewOptions {
                        kiosk: kiosk_cfg(&a.common)?,
                        // Deterministic: no real clock, only --local-time.
                        local_clock: a.local_time.map(|_| snapshot_minute as fn() -> Option<u16>),
                        scale_factor: a.scale_factor,
                        // Snapshots are deterministic: never the automatic
                        // choice from a measured GPU time.
                        quality: Some(v.quality.unwrap_or(bitfrost_view::quality::Preset::High)),
                        ..v
                    }
                },
            };
            let r = bitfrost_view::run_snapshot(&opts)?;
            println!(
                "snapshot: {} ({}x{}, {} frames = {:.1} s simulated, {:.1} s wall clock)",
                r.path.display(),
                a.size.0,
                a.size.1,
                r.frames,
                r.sim_seconds,
                r.wall_seconds
            );
            println!("adapter:  {}", r.adapter);
            println!(
                "image:    luma {:.1}/255, lit pixels {:.1} %, green bias {:+.1}",
                r.stats.mean_luma,
                r.stats.lit_fraction * 100.0,
                r.stats.green_bias
            );
            println!(
                "data:     {} events, particles drops {} / shapes {} / sparks {}",
                r.events, r.particles.0, r.particles.1, r.particles.2
            );
            println!(
                "timing:   frame {:.1} ms median ({:.1} fps), GPU {}",
                r.frame_ms,
                if r.frame_ms > 0.0 {
                    1000.0 / r.frame_ms
                } else {
                    0.0
                },
                r.gpu_ms
                    .map_or("n/a (no timestamp queries)".to_string(), |g| format!(
                        "{g:.1} ms median"
                    ))
            );
            if let Some(n) = r.menu_outside {
                println!(
                    "menu:     {}",
                    if n == 0 {
                        "fits the window".to_string()
                    } else {
                        format!("{n} items reach outside the window")
                    }
                );
            }
            if let Some(card) = &r.card {
                println!("card:");
                for (k, v) in card {
                    println!("  {k}: {v}");
                }
            } else if a.click.is_some() {
                println!("card:     nothing under the click");
            }
            if let Some(d) = r.still_diff {
                println!(
                    "silence:  {} – {d} pixels changed after 1 more simulated second",
                    if d == 0 {
                        "image is still"
                    } else {
                        "IMAGE IS MOVING"
                    }
                );
                if d > 0 {
                    bail!("silence test failed: the image changes without data");
                }
            }
            let empty_ok = a.common.traffic == 0 && a.replay.is_none();
            if r.stats.lit_fraction < 0.002 && !empty_ok {
                bail!("snapshot is almost empty – the scene draws nothing");
            }
            Ok(())
        }
    }
}

/// The arguments, with `demo` when there are none on Windows (a double
/// click in Explorer starts the demo instead of printing the usage into a
/// console window that closes at once).
fn effective_args() -> Vec<std::ffi::OsString> {
    // No command (a double click on Windows): the launcher menu.
    std::env::args_os().collect()
}

fn main() -> ExitCode {
    // `bitfrost bench x.pcap | head` must end quietly, not panic on EPIPE.
    #[cfg(unix)]
    // SAFETY: restoring the default disposition of SIGPIPE at startup.
    unsafe {
        libc::signal(libc::SIGPIPE, libc::SIG_DFL);
    }
    // Windows GUI build: print into the terminal that started us, if any.
    let console = CONSOLE_BIN || fatal::attach_parent_console() || !cfg!(windows);
    // A message box only where nobody would see stderr.
    let dialog = cfg!(windows) && !CONSOLE_BIN;
    fatal::init_logging();
    fatal::install_panic_hook();
    let cli = match Cli::try_parse_from(effective_args()) {
        Ok(c) => c,
        Err(e) => {
            use clap::error::ErrorKind;
            let ok = matches!(e.kind(), ErrorKind::DisplayHelp | ErrorKind::DisplayVersion);
            if console || ok {
                let _ = e.print();
            }
            if !ok && dialog && !console {
                fatal::message_box("Bitfrost", &e.render().to_string());
            }
            return if ok {
                ExitCode::SUCCESS
            } else {
                ExitCode::from(2)
            };
        }
    };
    let code = match std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| run(cli))) {
        Ok(Ok(())) => ExitCode::SUCCESS,
        Ok(Err(e)) => {
            if !cmd::explain_error(&e) {
                fatal::report(&format!("{e:#}"), dialog);
            }
            ExitCode::FAILURE
        }
        Err(_) => {
            fatal::report(&fatal::panic_details(), dialog);
            ExitCode::FAILURE
        }
    };
    if code != ExitCode::SUCCESS
        && CONSOLE_BIN
        && fatal::owns_console()
        && std::env::var_os("CI").is_none()
        && std::io::IsTerminal::is_terminal(&std::io::stdin())
    {
        // Started by a double click: keep the window open to be read.
        eprintln!("\nPress Enter to close this window.");
        let _ = std::io::stdin().read_line(&mut String::new());
    }
    code
}

#[cfg(test)]
mod tests {
    use super::*;
    use clap::CommandFactory;

    /// rc6: without a mode the menu comes first unless Settings says to start
    /// directly; a fresh install (no settings.toml) shows the menu, and the
    /// packaged entry points start plain `bitfrost`.
    #[test]
    fn start_without_a_mode_shows_the_menu_first() {
        use bitfrost_view::menu::StartMode;
        assert!(Cli::try_parse_from(["bitfrost"]).unwrap().cmd.is_none());
        assert!(Cli::try_parse_from(["bitfrost", "demo"]).unwrap().cmd.is_some());
        // Fresh install: no settings file at all, and an empty one.
        assert_eq!(config::Config::default().start, StartMode::Menu);
        let mut c = config::Config::default();
        c.apply_settings(&config::parse_settings(""));
        assert_eq!(start_plan(c.start, false), StartPlan::Menu);
        // Only an explicit "start directly" skips it.
        c.apply_settings(&config::parse_settings("start = \"demo\"\n"));
        assert_eq!(start_plan(c.start, false), StartPlan::Demo);
        c.apply_settings(&config::parse_settings("start = \"live\"\n"));
        assert_eq!(start_plan(c.start, false), StartPlan::Live);
        c.apply_settings(&config::parse_settings("start = \"menu\"\n"));
        assert_eq!(start_plan(c.start, false), StartPlan::Menu);
        // Kiosk: from Settings, or --kiosk whatever Settings say.
        assert_eq!(start_plan(c.start, true), StartPlan::Kiosk);
        c.apply_settings(&config::parse_settings("start = \"kiosk\"\n"));
        assert_eq!(start_plan(c.start, false), StartPlan::Kiosk);
        // The desktop entry and the AppImage add no mode.
        let desktop = include_str!("../../../packaging/bitfrost.desktop");
        let main_exec = desktop.lines().find(|l| l.starts_with("Exec=")).unwrap();
        assert_eq!(main_exec, "Exec=bitfrost");
        let apprun = include_str!("../../../packaging/appimage/AppRun");
        assert!(!apprun.contains("set -- demo"), "AppRun adds a mode");
        assert!(apprun.contains("exec \"$HERE/usr/bin/bitfrost\" \"$@\""));
    }

    #[test]
    fn cli_is_valid_and_lists_all_subcommands() {
        Cli::command().debug_assert();
        let names: Vec<String> = Cli::command()
            .get_subcommands()
            .map(|c| c.get_name().to_string())
            .collect();
        for n in [
            "run",
            "probe",
            "view",
            "snapshot",
            "bench",
            "demo",
            "replay",
            "list",
            "gen-pcap",
            "audio-render",
            "watch",
        ] {
            assert!(names.iter().any(|x| x == n), "missing {n}");
        }
    }

    #[test]
    fn run_accepts_several_ifaces() {
        let cli = Cli::try_parse_from([
            "bitfrost",
            "run",
            "--iface",
            "eth0",
            "-i",
            "wlan0",
            "--snaplen",
            "256",
        ])
        .unwrap();
        match cli.cmd {
            Some(Cmd::Run(a)) => {
                assert_eq!(a.ifaces, ["eth0", "wlan0"]);
                assert_eq!(a.snaplen, 256);
            }
            _ => panic!("expected run"),
        }
        assert!(Cli::try_parse_from(["bitfrost", "replay", "x.pcap", "--speed", "4"]).is_ok());
        assert!(Cli::try_parse_from(["bitfrost", "bench", "x.pcap"]).is_ok());
        assert!(
            Cli::try_parse_from(["bitfrost", "snapshot", "--replay", "x.pcap", "--demo"]).is_err()
        );
        for p in ["promo", "stealth", "0", "3"] {
            assert!(
                Cli::try_parse_from(["bitfrost", "demo", "--privacy", p]).is_ok(),
                "{p}"
            );
        }
        assert!(Cli::try_parse_from(["bitfrost", "demo", "--privacy", "4"]).is_err());
        assert!(Cli::try_parse_from(["bitfrost", "demo", "--lang", "zh-CN"]).is_ok());
    }

    /// `--kiosk` works before or after the command, only with a window.
    #[test]
    fn kiosk_flag_and_privacy() {
        assert!(Cli::try_parse_from(["bitfrost", "--kiosk"]).unwrap().kiosk);
        assert!(!Cli::try_parse_from(["bitfrost"]).unwrap().kiosk);
        let c = Cli::try_parse_from(["bitfrost", "demo", "--kiosk"]).unwrap();
        assert!(c.kiosk && matches!(c.cmd, Some(Cmd::Demo(_))));
        let c = Cli::try_parse_from(["bitfrost", "--kiosk", "run", "-i", "eth0"]).unwrap();
        assert!(c.kiosk && matches!(c.cmd, Some(Cmd::Run(_))));
        let c = Cli::try_parse_from(["bitfrost", "bench", "x.pcap", "--kiosk"]).unwrap();
        assert!(run(c).unwrap_err().to_string().contains("--kiosk needs a window"));
        // Office unless set explicitly (flag over config / Settings).
        assert_eq!(start_privacy(None, None), Privacy::Office);
        assert_eq!(start_privacy(None, Some(Privacy::Lab)), Privacy::Lab);
        assert_eq!(
            start_privacy(Some(Privacy::Stealth), Some(Privacy::Lab)),
            Privacy::Stealth
        );
        let mut o = ViewOptions {
            menu_at_start: true,
            ..ViewOptions::default()
        };
        apply_kiosk(&mut o, bitfrost_view::kiosk::KioskConfig::default());
        assert!(o.fullscreen && !o.menu_at_start && o.kiosk.is_some());
        assert_eq!(o.privacy, Privacy::Office);
    }

    /// The autostart example runs kiosk mode, and the README shows the same
    /// entry.
    #[test]
    fn kiosk_autostart_example() {
        // A Windows checkout may have CRLF line endings.
        let file = include_str!("../../../packaging/bitfrost-kiosk.desktop").replace('\r', "");
        let entry: Vec<&str> = file.lines().filter(|l| !l.starts_with('#')).collect();
        assert!(entry.contains(&"Exec=bitfrost --kiosk"));
        let readme = include_str!("../../../README.md").replace('\r', "");
        let start = readme.find("```ini\n[Desktop Entry]").expect("README block");
        let block = &readme[start + "```ini\n".len()..];
        let block: Vec<&str> = block[..block.find("```").unwrap()].lines().collect();
        assert_eq!(block, entry);
        let c = Cli::try_parse_from(["bitfrost", "--kiosk"]).unwrap();
        assert!(c.kiosk && c.cmd.is_none());
    }

    #[test]
    fn size_parsing() {
        assert_eq!(parse_size("1920x1080"), Ok((1920, 1080)));
        assert_eq!(parse_size("640×360"), Ok((640, 360)));
        assert!(parse_size("0x10").is_err());
        assert!(parse_size("abc").is_err());
    }
}
