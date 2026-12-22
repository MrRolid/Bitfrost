//! Launcher menu (rc5): shown at start (unless a mode was given on the
//! command line or Settings say "start directly") and again with F10 or
//! Esc. Behind it the chosen mode keeps running, dimmed and blurred (the
//! panels render at a fraction of their resolution and are scaled up), so
//! the background is real (or demo) data, never a decorative animation.
//!
//! Pages: Main (start demo / live capture / replay, Settings, Devices,
//! About, Quit), the demo profile, the interface picker (default route
//! preselected), the pcap replay, Settings, the known devices from the
//! state files (name, return alert, known) and About (what Bitfrost does
//! and does not do, measured hardware, the repository, a donation QR code).
//! Every row is reachable by keyboard (arrows, Enter, Esc) and mouse.
//!
//! Starting a mode, saving settings and listing interfaces are done by the
//! program through [`Launcher`]; the menu only says what was chosen.

use std::path::{Path, PathBuf};

use bitfrost_core::watch::Detector;
use bitfrost_core::watch::known::KnownDevices;
use bitfrost_probe::Feed;
use bitfrost_probe::synth::DemoProfile;

use crate::font::{Atlas, text_cols};
use crate::hud::{ADV, TextBatch, take_cols, wrap};
use crate::i18n::Lang;
use crate::panel::Preset as Layout;
use crate::quality::Preset as Quality;
use crate::ui::{Privacy, Ui};

/// The project's repository (About).
pub const REPO_URL: &str = "https://github.com/MrRolid/Bitfrost";
/// The owner's Bitcoin donation address (About; given by the owner).
pub const BTC_ADDRESS: &str = "bc1qs6ex6rc7j4nceg0k6dhvf3hypgrksnddpshmny";

/// What the user chose to start.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LaunchReq {
    Demo(DemoProfile),
    /// Live capture on this interface.
    Live(String),
    Replay(PathBuf),
}

/// Settings → start mode: what a start without a mode on the command line
/// does next time.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum StartMode {
    #[default]
    Menu,
    /// The demo with the last profile, without the menu.
    Demo,
    /// Live capture on the default-route interface, without the menu.
    Live,
    /// Kiosk mode (a lobby screen): fullscreen, live capture (the demo
    /// where it cannot start), scenes in rotation.
    Kiosk,
}

impl StartMode {
    pub const ALL: [StartMode; 4] = [
        StartMode::Menu,
        StartMode::Demo,
        StartMode::Live,
        StartMode::Kiosk,
    ];

    pub fn id(self) -> &'static str {
        match self {
            StartMode::Menu => "menu",
            StartMode::Demo => "demo",
            StartMode::Live => "live",
            StartMode::Kiosk => "kiosk",
        }
    }

    pub fn parse(s: &str) -> Option<StartMode> {
        StartMode::ALL
            .into_iter()
            .find(|m| m.id() == s.trim().to_ascii_lowercase())
    }
}

/// Kiosk page: one step of a kiosk setting (`fwd`: right / Enter).
/// Values set in the config between two steps go to the next step.
pub fn step_kiosk(k: &mut crate::kiosk::KioskConfig, key: SetKey, fwd: bool) {
    use crate::kiosk::QuietHours;
    fn step_list(cur: f64, list: &[f64], fwd: bool) -> f64 {
        if fwd {
            list.iter()
                .copied()
                .find(|&x| x > cur + 1e-6)
                .unwrap_or(list[0])
        } else {
            list.iter()
                .rev()
                .copied()
                .find(|&x| x < cur - 1e-6)
                .unwrap_or(list[list.len() - 1])
        }
    }
    const HALF_HOURS: u16 = 48;
    let half = |m: u16, fwd: bool| -> u16 {
        let i = m / 30;
        let j = if fwd { i + 1 } else { i + HALF_HOURS - 1 };
        (j % HALF_HOURS) * 30
    };
    match key {
        SetKey::KioskScene(kind) => {
            if let Some(i) = k.playlist.iter().position(|&p| p == kind) {
                // The playlist keeps at least one scene.
                if k.playlist.len() > 1 {
                    k.playlist.remove(i);
                }
            } else {
                k.playlist.push(kind);
            }
        }
        SetKey::KioskDwell => {
            k.dwell_s = step_list(
                k.dwell_s,
                &[30.0, 45.0, 60.0, 90.0, 120.0, 180.0, 300.0, 600.0],
                fwd,
            )
        }
        SetKey::KioskHold => {
            k.anomaly_hold_s = step_list(
                k.anomaly_hold_s,
                &[0.0, 30.0, 45.0, 60.0, 90.0, 120.0, 180.0, 300.0],
                fwd,
            )
        }
        SetKey::KioskCamera => k.director_camera = !k.director_camera,
        SetKey::KioskQuietFrom => {
            // off → 00:00 → … → 23:30 → off (backwards the other way).
            k.quiet_hours = match k.quiet_hours {
                None => {
                    let start = if fwd { 0 } else { 23 * 60 + 30 };
                    let q = QuietHours::DEFAULT;
                    let end = if q.end == start {
                        half(start, true)
                    } else {
                        q.end
                    };
                    Some(QuietHours { start, end })
                }
                Some(q) => {
                    let wraps = if fwd {
                        q.start / 30 == HALF_HOURS - 1
                    } else {
                        q.start == 0
                    };
                    if wraps {
                        None
                    } else {
                        let mut start = half(q.start, fwd);
                        if start == q.end {
                            start = half(start, fwd);
                        }
                        Some(QuietHours { start, end: q.end })
                    }
                }
            };
        }
        SetKey::KioskQuietUntil => {
            if let Some(q) = &mut k.quiet_hours {
                let mut end = half(q.end, fwd);
                if end == q.start {
                    end = half(end, fwd);
                }
                q.end = end;
            }
        }
        SetKey::KioskBrightness => {
            let tenths = (k.quiet_brightness * 10.0).round() as i32;
            let next = if fwd {
                tenths % 10 + 1
            } else {
                (tenths + 8) % 10 + 1
            };
            k.quiet_brightness = next as f32 / 10.0;
        }
        _ => {}
    }
}

pub fn profile_id(p: DemoProfile) -> &'static str {
    match p {
        DemoProfile::Home => "home",
        DemoProfile::Office => "office",
    }
}

/// Settings saved from the menu (the program writes them, see
/// [`Launcher::save_settings`]).
#[derive(Clone, Debug, PartialEq)]
pub struct UiSettings {
    pub lang: Lang,
    /// The language was chosen (Settings, F2, `--lang`, the config) rather
    /// than taken from the system locale; only a chosen one is saved.
    pub lang_set: bool,
    pub privacy: Privacy,
    pub scheme: bitfrost_audio::Scheme,
    pub volume: f32,
    /// None = automatic.
    pub quality: Option<Quality>,
    pub layout: Layout,
    pub start: StartMode,
    pub profile: DemoProfile,
    /// Kiosk mode (the Kiosk page).
    pub kiosk: crate::kiosk::KioskConfig,
    /// The kiosk settings were changed in the menu (only then saved, so a
    /// hand-written `[kiosk]` in the config is not frozen).
    pub kiosk_set: bool,
    /// Detectors switched off (the Detectors page).
    pub detectors_off: Vec<Detector>,
    /// Changed in the menu (only then saved, like `kiosk_set`).
    pub detectors_set: bool,
}

/// A network interface for the live picker.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct IfaceRow {
    pub name: String,
    /// Type, state and addresses, in one line.
    pub detail: String,
    pub default_route: bool,
}

/// Done by the program for the menu.
pub trait Launcher {
    /// Start a mode; the new feed replaces the running one.
    fn launch(&mut self, req: &LaunchReq) -> anyhow::Result<Feed>;
    /// Interfaces for the live picker (empty where live capture is not
    /// available).
    fn interfaces(&self) -> Vec<IfaceRow>;
    /// Save the settings (next start).
    fn save_settings(&mut self, s: &UiSettings) -> anyhow::Result<()>;
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Page {
    Main,
    Demo,
    Live,
    Replay,
    Settings,
    Devices,
    /// One device of the Devices list.
    Device(usize),
    About,
    /// Settings → Kiosk mode.
    Kiosk,
    /// Settings → Detectors.
    Detectors,
}

/// A Settings row.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SetKey {
    Lang,
    Privacy,
    Scheme,
    Volume,
    Quality,
    Layout,
    Start,
    /// Kiosk page: a scene in or out of the playlist.
    KioskScene(crate::panel::SceneKind),
    KioskDwell,
    KioskHold,
    KioskCamera,
    /// Quiet hours: start (one step past 23:30 is "off") and end.
    KioskQuietFrom,
    KioskQuietUntil,
    KioskBrightness,
    /// Detectors page: one detector on or off.
    Detector(Detector),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum DevField {
    Name,
    Alert,
    Known,
}

/// What activating a row does.
#[derive(Clone, Debug, PartialEq)]
enum Act {
    /// Not selectable (information).
    None,
    Go(Page),
    Launch(LaunchReq),
    Resume,
    Quit,
    Back,
    Set(SetKey),
    EditReplay,
    Device(usize, DevField),
    OpenRepo,
    CopyAddress,
}

/// What the viewer must do after an input.
#[derive(Clone, Debug, PartialEq)]
pub enum MenuOut {
    Launch(LaunchReq),
    /// Run this demo behind the menu (the selected profile).
    Preview(DemoProfile),
    Resume,
    Quit,
    /// Change a setting one step (+1 / -1).
    Set(SetKey, i32),
    OpenRepo,
    CopyAddress,
}

struct Row {
    label: String,
    value: String,
    /// Shown beside the rows for the selected one.
    hint: String,
    act: Act,
}

impl Row {
    fn new(label: String, act: Act) -> Row {
        Row {
            label,
            value: String::new(),
            hint: String::new(),
            act,
        }
    }

    fn value(mut self, v: String) -> Row {
        self.value = v;
        self
    }

    fn hint(mut self, h: String) -> Row {
        self.hint = h;
        self
    }

    fn selectable(&self) -> bool {
        self.act != Act::None
    }
}

/// Keys the menu understands.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MenuKey {
    Up,
    Down,
    Left,
    Right,
    Enter,
    Back,
    Backspace,
    Home,
    End,
}

/// A device of the known-devices state files.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DeviceRow {
    pub iface: String,
    pub mac: [u8; 6],
    pub vendor: String,
    pub names: Vec<String>,
    pub label: String,
    pub first_seen: u64,
    pub last_seen: u64,
    pub return_alert: bool,
    pub known: bool,
}

impl DeviceRow {
    /// A locally administered address: most likely a randomized (private)
    /// MAC of a phone or laptop, not the maker's.
    pub fn randomized(&self) -> bool {
        self.mac[0] & 0x02 != 0
    }
}

/// The devices of every `devices-*.tsv` in `dir`, most recently seen
/// first.
pub fn load_devices(dir: &Path) -> Vec<DeviceRow> {
    let mut out = Vec::new();
    let Ok(rd) = std::fs::read_dir(dir) else {
        return out;
    };
    let mut files: Vec<(String, PathBuf)> = rd
        .flatten()
        .filter_map(|e| {
            let name = e.file_name().to_string_lossy().to_string();
            let iface = name
                .strip_prefix("devices-")?
                .strip_suffix(".tsv")?
                .to_string();
            Some((iface, e.path()))
        })
        .collect();
    files.sort();
    for (iface, path) in files {
        let Ok(text) = std::fs::read_to_string(&path) else {
            continue;
        };
        for d in KnownDevices::parse(&text).devices.into_values() {
            out.push(DeviceRow {
                iface: iface.clone(),
                mac: d.mac,
                vendor: d.vendor,
                names: d.names,
                label: d.label,
                first_seen: d.first_seen,
                last_seen: d.last_seen,
                return_alert: d.return_alert,
                known: d.known,
            });
        }
    }
    out.sort_by(|a, b| b.last_seen.cmp(&a.last_seen).then(a.mac.cmp(&b.mac)));
    out
}

/// Write one device's name and switches back to its interface's file.
pub fn save_device(dir: &Path, row: &DeviceRow) -> std::io::Result<()> {
    let mut k = bitfrost_probe::known::load(dir, &row.iface);
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs());
    k.set_label(row.mac, &row.label, now);
    if let Some(d) = k.devices.get_mut(&row.mac) {
        d.return_alert = row.return_alert;
        d.known = row.known;
    }
    bitfrost_probe::known::save(dir, &row.iface, &k)
}

/// pcap / pcapng files in the working directory and the Downloads folder
/// (replay page), newest first.
pub fn replay_candidates() -> Vec<PathBuf> {
    let mut dirs = vec![std::env::current_dir().unwrap_or_default()];
    if let Some(h) = std::env::var_os("HOME").or_else(|| std::env::var_os("USERPROFILE")) {
        dirs.push(PathBuf::from(h).join("Downloads"));
    }
    let mut v: Vec<(std::time::SystemTime, PathBuf)> = Vec::new();
    for d in dirs {
        let Ok(rd) = std::fs::read_dir(&d) else {
            continue;
        };
        for e in rd.flatten() {
            let p = e.path();
            let ext = p
                .extension()
                .map(|x| x.to_string_lossy().to_ascii_lowercase())
                .unwrap_or_default();
            if matches!(ext.as_str(), "pcap" | "pcapng" | "cap") && p.is_file() {
                let t = e
                    .metadata()
                    .and_then(|m| m.modified())
                    .unwrap_or(std::time::UNIX_EPOCH);
                v.push((t, p));
            }
        }
    }
    v.sort_by_key(|e| std::cmp::Reverse(e.0));
    v.into_iter().take(8).map(|(_, p)| p).collect()
}

/// Unix seconds as "2026-12-05 14:03 UTC".
pub fn utc_text(secs: u64) -> String {
    let days = (secs / 86_400) as i64;
    let rem = secs % 86_400;
    // Civil from days (H. Hinnant).
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + i64::from(m <= 2);
    format!(
        "{y:04}-{m:02}-{d:02} {:02}:{:02} UTC",
        rem / 3600,
        (rem % 3600) / 60
    )
}

/// What the rows show (the viewer's state).
pub struct MenuCtx<'a> {
    pub settings: &'a UiSettings,
    /// The running mode's name (None at the first start: only a background
    /// preview runs).
    pub running: Option<&'a str>,
    /// The quality preset in effect (shown beside "automatic").
    pub quality_now: Quality,
    /// Live capture is available on this system.
    pub live_available: bool,
}

/// Text editing in the menu.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Edit {
    ReplayPath,
    DeviceName(usize),
}

pub struct Menu {
    pub open: bool,
    page: Page,
    /// Selected row per page (Device pages share one).
    sel: [usize; 10],
    /// First visible row of long lists (devices, interfaces).
    scroll: usize,
    edit: Option<(Edit, String)>,
    pub replay_path: String,
    replays: Vec<PathBuf>,
    pub ifaces: Vec<IfaceRow>,
    pub devices: Vec<DeviceRow>,
    /// Known-devices directory (None: no state directory).
    pub state_dir: Option<PathBuf>,
    /// An error from the last launch (shown until the next input).
    pub error: Option<String>,
    /// A short confirmation ("address copied") and when it was set.
    note: Option<(String, f64)>,
    /// Row rectangles of the last draw (mouse), with the row index.
    hits: Vec<([f32; 4], usize)>,
    /// QR code of the donation address: modules (true = dark), width.
    qr: Option<(Vec<bool>, usize)>,
    /// QR rectangle of the last draw (tests).
    pub qr_rect: Option<[f32; 4]>,
    clipboard: Option<arboard::Clipboard>,
}

fn page_slot(p: Page) -> usize {
    match p {
        Page::Main => 0,
        Page::Demo => 1,
        Page::Live => 2,
        Page::Replay => 3,
        Page::Settings => 4,
        Page::Devices => 5,
        Page::Device(_) => 6,
        Page::About => 7,
        Page::Kiosk => 8,
        Page::Detectors => 9,
    }
}

impl Default for Menu {
    fn default() -> Self {
        Menu::new()
    }
}

impl Menu {
    pub fn new() -> Menu {
        let qr = qrcode::QrCode::with_error_correction_level(BTC_ADDRESS, qrcode::EcLevel::M)
            .ok()
            .map(|c| {
                let w = c.width();
                let m: Vec<bool> = c
                    .to_colors()
                    .into_iter()
                    .map(|x| x == qrcode::Color::Dark)
                    .collect();
                (m, w)
            });
        Menu {
            open: false,
            page: Page::Main,
            sel: [0; 10],
            scroll: 0,
            edit: None,
            replay_path: String::new(),
            replays: Vec::new(),
            ifaces: Vec::new(),
            devices: Vec::new(),
            state_dir: None,
            error: None,
            note: None,
            hits: Vec::new(),
            qr,
            qr_rect: None,
            clipboard: None,
        }
    }

    pub fn page(&self) -> Page {
        self.page
    }

    /// Typing goes to the menu (a text field is being edited).
    pub fn editing(&self) -> bool {
        self.open && self.edit.is_some()
    }

    /// Open on the main page (lists are read again).
    pub fn show(&mut self) {
        self.open = true;
        self.go(Page::Main);
    }

    /// Open a page directly (snapshots, tests).
    pub fn show_page(&mut self, p: Page) {
        self.open = true;
        self.go(p);
    }

    fn go(&mut self, p: Page) {
        self.page = p;
        self.edit = None;
        self.scroll = 0;
        match p {
            Page::Devices => {
                self.devices = self
                    .state_dir
                    .as_deref()
                    .map(load_devices)
                    .unwrap_or_default();
            }
            Page::Replay => {
                self.replays = replay_candidates();
            }
            Page::Device(_) => self.sel[page_slot(p)] = 0,
            _ => {}
        }
        if p == Page::Live {
            // The default route is preselected.
            if let Some(i) = self.ifaces.iter().position(|i| i.default_route) {
                self.sel[page_slot(p)] = i;
            }
        }
    }

    fn parent(&self) -> Option<Page> {
        match self.page {
            Page::Main => None,
            Page::Device(_) => Some(Page::Devices),
            Page::Kiosk | Page::Detectors => Some(Page::Settings),
            _ => Some(Page::Main),
        }
    }

    /// The rows of the current page.
    fn rows(&self, ui: &Ui, cx: &MenuCtx<'_>) -> Vec<Row> {
        let s = cx.settings;
        let mut v = Vec::new();
        match self.page {
            Page::Main => {
                if let Some(name) = cx.running {
                    v.push(Row::new(ui.t("menu-resume"), Act::Resume).hint(ui.ta(
                        "menu-resume-hint",
                        &[("source", ui.plain(name).as_str().into())],
                    )));
                }
                v.push(
                    Row::new(ui.t("menu-demo"), Act::Go(Page::Demo))
                        .value(ui.t(&format!("menu-profile-{}", profile_id(s.profile))))
                        .hint(ui.t("menu-demo-hint")),
                );
                v.push(Row::new(ui.t("menu-live"), Act::Go(Page::Live)).hint(ui.t(
                    if cx.live_available {
                        "menu-live-hint"
                    } else {
                        "menu-live-unavailable"
                    },
                )));
                v.push(
                    Row::new(ui.t("menu-replay"), Act::Go(Page::Replay))
                        .hint(ui.t("menu-replay-hint")),
                );
                v.push(
                    Row::new(ui.t("menu-settings"), Act::Go(Page::Settings))
                        .hint(ui.t("menu-settings-hint")),
                );
                v.push(
                    Row::new(ui.t("menu-devices"), Act::Go(Page::Devices))
                        .hint(ui.t("menu-devices-hint")),
                );
                v.push(
                    Row::new(ui.t("menu-about"), Act::Go(Page::About))
                        .hint(ui.t("menu-about-hint")),
                );
                v.push(Row::new(ui.t("menu-quit"), Act::Quit).hint(ui.t("menu-quit-hint")));
            }
            Page::Demo => {
                for p in [DemoProfile::Home, DemoProfile::Office] {
                    let id = profile_id(p);
                    v.push(
                        Row::new(
                            ui.t(&format!("menu-profile-{id}")),
                            Act::Launch(LaunchReq::Demo(p)),
                        )
                        .hint(ui.t(&format!("menu-profile-{id}-hint"))),
                    );
                }
                v.push(Row::new(ui.t("menu-back"), Act::Back));
            }
            Page::Live => {
                if !cx.live_available {
                    v.push(Row::new(ui.t("menu-live-unavailable"), Act::None));
                } else if self.ifaces.is_empty() {
                    v.push(Row::new(ui.t("menu-live-none"), Act::None));
                }
                for i in &self.ifaces {
                    let mut r =
                        Row::new(i.name.clone(), Act::Launch(LaunchReq::Live(i.name.clone())))
                            .hint(i.detail.clone());
                    if i.default_route {
                        r = r.value(ui.t("menu-live-default"));
                    }
                    v.push(r);
                }
                v.push(Row::new(ui.t("menu-back"), Act::Back));
            }
            Page::Replay => {
                let path = match &self.edit {
                    Some((Edit::ReplayPath, t)) => format!("{t}_"),
                    _ if self.replay_path.is_empty() => ui.t("menu-replay-path-empty"),
                    _ => self.replay_path.clone(),
                };
                v.push(
                    Row::new(ui.t("menu-replay-path"), Act::EditReplay)
                        .value(path)
                        .hint(ui.t("menu-replay-path-hint")),
                );
                if !self.replay_path.trim().is_empty() {
                    v.push(Row::new(
                        ui.t("menu-replay-start"),
                        Act::Launch(LaunchReq::Replay(PathBuf::from(self.replay_path.trim()))),
                    ));
                }
                if !self.replays.is_empty() {
                    v.push(Row::new(ui.t("menu-replay-found"), Act::None));
                }
                for p in &self.replays {
                    let name = p
                        .file_name()
                        .map(|n| n.to_string_lossy().to_string())
                        .unwrap_or_default();
                    v.push(
                        Row::new(
                            format!("  {name}"),
                            Act::Launch(LaunchReq::Replay(p.clone())),
                        )
                        .hint(p.display().to_string()),
                    );
                }
                v.push(Row::new(ui.t("menu-back"), Act::Back));
            }
            Page::Settings => {
                let lang = ui.t(&format!("lang-name-{}", s.lang.code()));
                v.push(Row::new(ui.t("menu-set-lang"), Act::Set(SetKey::Lang)).value(lang));
                v.push(
                    Row::new(ui.t("menu-set-privacy"), Act::Set(SetKey::Privacy))
                        .value(ui.t(&format!("privacy-{}", s.privacy.id())))
                        .hint(ui.t("menu-set-privacy-hint")),
                );
                v.push(
                    Row::new(ui.t("menu-set-scheme"), Act::Set(SetKey::Scheme))
                        .value(ui.t(&format!("scheme-{}", s.scheme.id())))
                        .hint(ui.t(&format!("scheme-{}-hint", s.scheme.id()))),
                );
                v.push(
                    Row::new(ui.t("menu-set-volume"), Act::Set(SetKey::Volume))
                        .value(format!("{:.0} %", s.volume * 100.0)),
                );
                let q = match s.quality {
                    Some(q) => ui.t(q.key()),
                    None => ui.ta(
                        "menu-quality-auto",
                        &[("preset", ui.t(cx.quality_now.key()).as_str().into())],
                    ),
                };
                v.push(
                    Row::new(ui.t("menu-set-quality"), Act::Set(SetKey::Quality))
                        .value(q)
                        .hint(ui.t("menu-set-quality-hint")),
                );
                v.push(
                    Row::new(ui.t("menu-set-layout"), Act::Set(SetKey::Layout))
                        .value(s.layout.id().to_string())
                        .hint(ui.t("menu-set-layout-hint")),
                );
                v.push(
                    Row::new(ui.t("menu-set-start"), Act::Set(SetKey::Start))
                        .value(ui.t(&format!("menu-start-{}", s.start.id())))
                        .hint(ui.t("menu-set-start-hint")),
                );
                v.push(
                    Row::new(ui.t("menu-detectors"), Act::Go(Page::Detectors))
                        .hint(ui.t("menu-detectors-hint")),
                );
                v.push(
                    Row::new(ui.t("menu-kiosk"), Act::Go(Page::Kiosk))
                        .hint(ui.t("menu-kiosk-hint")),
                );
                v.push(Row::new(ui.t("menu-back"), Act::Back));
            }
            Page::Detectors => {
                for d in Detector::ALL {
                    let on = !s.detectors_off.contains(&d);
                    v.push(
                        Row::new(
                            ui.t(&format!("watch-det-{}", d.key())),
                            Act::Set(SetKey::Detector(d)),
                        )
                        .value(ui.t(if on { "state-on" } else { "state-off" }))
                        .hint(ui.t(&format!("watch-rule-{}", d.rule()))),
                    );
                }
                v.push(Row::new(ui.t("menu-back"), Act::Back));
            }
            Page::Kiosk => {
                let k = &s.kiosk;
                let yes_no = |b: bool| ui.t(if b { "menu-kiosk-in" } else { "menu-kiosk-out" });
                for kind in crate::panel::SceneKind::ALL {
                    let pos = k.playlist.iter().position(|&p| p == kind);
                    let value = match pos {
                        Some(i) => format!("{} · {}", yes_no(true), i + 1),
                        None => yes_no(false),
                    };
                    v.push(
                        Row::new(
                            ui.ta(
                                "menu-kiosk-scene",
                                &[("scene", ui.t(kind.name_key()).as_str().into())],
                            ),
                            Act::Set(SetKey::KioskScene(kind)),
                        )
                        .value(value)
                        .hint(ui.t("menu-kiosk-scene-hint")),
                    );
                }
                let secs =
                    |x: f64| ui.ta("menu-kiosk-seconds", &[("s", (x.round() as u32).into())]);
                v.push(
                    Row::new(ui.t("menu-kiosk-dwell"), Act::Set(SetKey::KioskDwell))
                        .value(secs(k.dwell_s))
                        .hint(ui.t("menu-kiosk-dwell-hint")),
                );
                v.push(
                    Row::new(ui.t("menu-kiosk-hold"), Act::Set(SetKey::KioskHold))
                        .value(secs(k.anomaly_hold_s))
                        .hint(ui.t("menu-kiosk-hold-hint")),
                );
                v.push(
                    Row::new(ui.t("menu-kiosk-camera"), Act::Set(SetKey::KioskCamera))
                        .value(ui.t(if k.director_camera {
                            "state-on"
                        } else {
                            "state-off"
                        }))
                        .hint(ui.t("menu-kiosk-camera-hint")),
                );
                let hm = |m: u16| format!("{:02}:{:02}", m / 60, m % 60);
                v.push(
                    Row::new(
                        ui.t("menu-kiosk-quiet-from"),
                        Act::Set(SetKey::KioskQuietFrom),
                    )
                    .value(match k.quiet_hours {
                        Some(q) => hm(q.start),
                        None => ui.t("state-off"),
                    })
                    .hint(ui.t("menu-kiosk-quiet-hint")),
                );
                if let Some(q) = k.quiet_hours {
                    v.push(
                        Row::new(
                            ui.t("menu-kiosk-quiet-until"),
                            Act::Set(SetKey::KioskQuietUntil),
                        )
                        .value(hm(q.end))
                        .hint(ui.t("menu-kiosk-quiet-hint")),
                    );
                    v.push(
                        Row::new(
                            ui.t("menu-kiosk-brightness"),
                            Act::Set(SetKey::KioskBrightness),
                        )
                        .value(format!("{:.0} %", k.quiet_brightness * 100.0))
                        .hint(ui.t("menu-kiosk-brightness-hint")),
                    );
                }
                v.push(Row::new(ui.t("menu-back"), Act::Back));
            }
            Page::Devices => {
                if matches!(ui.privacy, Privacy::Stealth | Privacy::Promo) {
                    v.push(Row::new(
                        ui.ta(
                            "menu-devices-hidden",
                            &[(
                                "level",
                                ui.t(&format!("privacy-{}", ui.privacy.id()))
                                    .as_str()
                                    .into(),
                            )],
                        ),
                        Act::None,
                    ));
                } else if self.state_dir.is_none() || self.devices.is_empty() {
                    v.push(Row::new(ui.t("menu-devices-none"), Act::None));
                } else {
                    for (i, d) in self.devices.iter().enumerate() {
                        let name = if !d.label.is_empty() {
                            d.label.clone()
                        } else if let Some(n) = d.names.first() {
                            n.clone()
                        } else if !d.vendor.is_empty() {
                            d.vendor.clone()
                        } else {
                            ui.t("menu-device-unnamed")
                        };
                        let mut flags = Vec::new();
                        if d.randomized() {
                            flags.push(ui.t("menu-device-randomized-short"));
                        }
                        if !d.known {
                            flags.push(ui.t("menu-device-not-known-short"));
                        }
                        if !d.return_alert {
                            flags.push(ui.t("menu-device-no-alert-short"));
                        }
                        v.push(
                            Row::new(name, Act::Go(Page::Device(i)))
                                .value(bitfrost_core::watch::mac_text(&d.mac))
                                .hint(
                                    [
                                        d.vendor.clone(),
                                        ui.ta(
                                            "menu-device-last",
                                            &[("time", utc_text(d.last_seen).as_str().into())],
                                        ),
                                        flags.join(" · "),
                                    ]
                                    .into_iter()
                                    .filter(|x| !x.is_empty())
                                    .collect::<Vec<_>>()
                                    .join(" · "),
                                ),
                        );
                    }
                }
                v.push(Row::new(ui.t("menu-back"), Act::Back));
            }
            Page::Device(i) => {
                if let Some(d) = self.devices.get(i) {
                    let on_off = |b: bool| ui.t(if b { "menu-on" } else { "menu-off" });
                    let name = match &self.edit {
                        Some((Edit::DeviceName(_), t)) => format!("{t}_"),
                        _ if d.label.is_empty() => ui.t("menu-device-noname"),
                        _ => d.label.clone(),
                    };
                    v.push(
                        Row::new(ui.t("menu-device-name"), Act::Device(i, DevField::Name))
                            .value(name)
                            .hint(ui.t("menu-device-name-hint")),
                    );
                    v.push(
                        Row::new(ui.t("menu-device-alert"), Act::Device(i, DevField::Alert))
                            .value(on_off(d.return_alert))
                            .hint(ui.t("menu-device-alert-hint")),
                    );
                    v.push(
                        Row::new(ui.t("menu-device-known"), Act::Device(i, DevField::Known))
                            .value(on_off(d.known))
                            .hint(ui.t("menu-device-known-hint")),
                    );
                    let info = |k: &str, val: String| Row::new(ui.t(k), Act::None).value(val);
                    v.push(info(
                        "menu-device-mac",
                        bitfrost_core::watch::mac_text(&d.mac),
                    ));
                    v.push(info(
                        "menu-device-vendor",
                        if d.vendor.is_empty() {
                            "–".into()
                        } else {
                            d.vendor.clone()
                        },
                    ));
                    v.push(info(
                        "menu-device-randomized",
                        ui.t(if d.randomized() {
                            "menu-yes"
                        } else {
                            "menu-no"
                        }),
                    ));
                    if !d.names.is_empty() {
                        v.push(info("menu-device-names", d.names.join(", ")));
                    }
                    v.push(info("menu-device-first", utc_text(d.first_seen)));
                    v.push(info("menu-device-last-seen", utc_text(d.last_seen)));
                    v.push(info("menu-device-iface", d.iface.clone()));
                }
                v.push(Row::new(ui.t("menu-back"), Act::Back));
            }
            Page::About => {
                v.push(
                    Row::new(ui.t("menu-about-repo"), Act::OpenRepo).value(REPO_URL.to_string()),
                );
                v.push(Row::new(ui.t("menu-about-copy"), Act::CopyAddress));
                v.push(Row::new(ui.t("menu-back"), Act::Back));
            }
        }
        v
    }

    fn sel_mut(&mut self) -> &mut usize {
        &mut self.sel[page_slot(self.page)]
    }

    /// Keep the selection on a selectable row (moving in `dir`).
    fn settle(&mut self, rows: &[Row], dir: i32) {
        if rows.is_empty() {
            return;
        }
        let n = rows.len();
        let mut i = (*self.sel_mut()).min(n - 1);
        for _ in 0..n {
            if rows[i].selectable() {
                break;
            }
            i = if dir < 0 {
                (i + n - 1) % n
            } else {
                (i + 1) % n
            };
        }
        *self.sel_mut() = i;
    }

    fn step(&mut self, rows: &[Row], dir: i32) {
        let n = rows.len();
        if n == 0 {
            return;
        }
        let mut i = (*self.sel_mut()).min(n - 1);
        for _ in 0..n {
            i = if dir < 0 {
                (i + n - 1) % n
            } else {
                (i + 1) % n
            };
            if rows[i].selectable() {
                break;
            }
        }
        *self.sel_mut() = i;
    }

    /// The selected row's index (after settling).
    pub fn selected(&self) -> usize {
        self.sel[page_slot(self.page)]
    }

    /// A key; returns what the viewer must do.
    pub fn key(&mut self, k: MenuKey, ui: &Ui, cx: &MenuCtx<'_>) -> Option<MenuOut> {
        self.error = None;
        if let Some((what, text)) = &mut self.edit {
            match k {
                MenuKey::Enter => {
                    let (what, text) = (*what, std::mem::take(text));
                    self.edit = None;
                    self.finish_edit(what, text);
                }
                MenuKey::Back => self.edit = None,
                MenuKey::Backspace => {
                    text.pop();
                }
                _ => {}
            }
            return None;
        }
        let rows = self.rows(ui, cx);
        self.settle(&rows, 1);
        let before = self.selected();
        let out = match k {
            MenuKey::Up => {
                self.step(&rows, -1);
                None
            }
            MenuKey::Down => {
                self.step(&rows, 1);
                None
            }
            MenuKey::Home => {
                *self.sel_mut() = 0;
                self.settle(&rows, 1);
                None
            }
            MenuKey::End => {
                *self.sel_mut() = rows.len().saturating_sub(1);
                self.settle(&rows, -1);
                None
            }
            MenuKey::Left | MenuKey::Right => {
                let dir = if k == MenuKey::Left { -1 } else { 1 };
                match rows.get(self.selected()).map(|r| &r.act) {
                    Some(Act::Set(key)) => Some(MenuOut::Set(*key, dir)),
                    Some(Act::Device(i, f)) if *f != DevField::Name => {
                        let (i, f) = (*i, *f);
                        self.toggle_device(i, f);
                        None
                    }
                    _ if k == MenuKey::Left => self.back(cx),
                    _ => None,
                }
            }
            MenuKey::Enter => {
                let act = rows.get(self.selected()).map(|r| r.act.clone());
                act.and_then(|a| self.activate(a, cx))
            }
            MenuKey::Back | MenuKey::Backspace => self.back(cx),
        };
        if out.is_none() && self.page == Page::Demo && self.selected() != before {
            return self.preview(&self.rows(ui, cx));
        }
        out
    }

    /// The demo profile under the selection runs behind the menu.
    fn preview(&self, rows: &[Row]) -> Option<MenuOut> {
        match rows.get(self.selected()).map(|r| &r.act) {
            Some(Act::Launch(LaunchReq::Demo(p))) => Some(MenuOut::Preview(*p)),
            _ => None,
        }
    }

    /// Esc: back one page; on the main page close the menu when a mode
    /// runs.
    fn back(&mut self, cx: &MenuCtx<'_>) -> Option<MenuOut> {
        match self.parent() {
            Some(p) => {
                let from = self.page;
                self.go(p);
                if let Page::Device(i) = from {
                    self.sel[page_slot(Page::Devices)] = i;
                }
                None
            }
            None if cx.running.is_some() => Some(MenuOut::Resume),
            None => None,
        }
    }

    fn activate(&mut self, a: Act, cx: &MenuCtx<'_>) -> Option<MenuOut> {
        match a {
            Act::None => None,
            Act::Go(p) => {
                self.go(p);
                if p == Page::Demo {
                    // The running profile is preselected.
                    self.sel[page_slot(p)] = match cx.settings.profile {
                        DemoProfile::Home => 0,
                        DemoProfile::Office => 1,
                    };
                }
                None
            }
            Act::Launch(r) => {
                if let LaunchReq::Replay(p) = &r {
                    self.replay_path = p.display().to_string();
                }
                Some(MenuOut::Launch(r))
            }
            Act::Resume => Some(MenuOut::Resume),
            Act::Quit => Some(MenuOut::Quit),
            Act::Back => self.back(cx),
            Act::Set(k) => Some(MenuOut::Set(k, 1)),
            Act::EditReplay => {
                self.edit = Some((Edit::ReplayPath, self.replay_path.clone()));
                None
            }
            Act::Device(i, DevField::Name) => {
                let cur = self
                    .devices
                    .get(i)
                    .map(|d| d.label.clone())
                    .unwrap_or_default();
                self.edit = Some((Edit::DeviceName(i), cur));
                None
            }
            Act::Device(i, f) => {
                self.toggle_device(i, f);
                None
            }
            Act::OpenRepo => Some(MenuOut::OpenRepo),
            Act::CopyAddress => Some(MenuOut::CopyAddress),
        }
    }

    /// Typed text (a text field is being edited).
    pub fn text(&mut self, t: &str) {
        if let Some((_, s)) = &mut self.edit {
            for c in t.chars().filter(|c| !c.is_control()) {
                if s.chars().count() < 240 {
                    s.push(c);
                }
            }
        }
    }

    fn finish_edit(&mut self, what: Edit, text: String) {
        match what {
            Edit::ReplayPath => self.replay_path = text.trim().to_string(),
            Edit::DeviceName(i) => {
                if let Some(d) = self.devices.get_mut(i) {
                    d.label = bitfrost_core::devnames::clean(&text);
                    bitfrost_core::devnames::set(
                        d.mac,
                        &d.label,
                        bitfrost_core::devnames::Origin::User,
                    );
                }
                self.save_device(i);
            }
        }
    }

    fn toggle_device(&mut self, i: usize, f: DevField) {
        if let Some(d) = self.devices.get_mut(i) {
            match f {
                DevField::Alert => d.return_alert = !d.return_alert,
                DevField::Known => d.known = !d.known,
                DevField::Name => {}
            }
        }
        self.save_device(i);
    }

    fn save_device(&mut self, i: usize) {
        let (Some(dir), Some(d)) = (&self.state_dir, self.devices.get(i)) else {
            return;
        };
        if let Err(e) = save_device(dir, d) {
            self.error = Some(format!("{e}"));
        }
    }

    /// Mouse moved: select the row under the pointer.
    pub fn hover(&mut self, x: f32, y: f32, ui: &Ui, cx: &MenuCtx<'_>) -> Option<MenuOut> {
        let i = self.hit(x, y)?;
        if i == self.selected() || self.edit.is_some() {
            return None;
        }
        *self.sel_mut() = i;
        if self.page == Page::Demo {
            return self.preview(&self.rows(ui, cx));
        }
        None
    }

    fn hit(&self, x: f32, y: f32) -> Option<usize> {
        self.hits
            .iter()
            .find(|(r, _)| x >= r[0] && x < r[0] + r[2] && y >= r[1] && y < r[1] + r[3])
            .map(|&(_, i)| i)
    }

    /// Click: activate the row under the pointer (a setting steps forward).
    pub fn click(&mut self, x: f32, y: f32, ui: &Ui, cx: &MenuCtx<'_>) -> Option<MenuOut> {
        self.error = None;
        let i = self.hit(x, y)?;
        if let Some((what, text)) = self.edit.take() {
            // A click elsewhere ends the edit and keeps the text.
            self.finish_edit(what, text);
        }
        *self.sel_mut() = i;
        self.key(MenuKey::Enter, ui, cx)
    }

    /// A short confirmation shown for a few seconds.
    pub fn note(&mut self, s: String, clock: f64) {
        self.note = Some((s, clock));
    }

    /// Put the donation address on the clipboard (kept alive by the menu:
    /// on X11 the owner must exist for others to paste).
    pub fn copy_address(&mut self) -> Result<(), String> {
        if self.clipboard.is_none() {
            self.clipboard = Some(arboard::Clipboard::new().map_err(|e| e.to_string())?);
        }
        self.clipboard
            .as_mut()
            .map(|c| c.set_text(BTC_ADDRESS.to_string()))
            .transpose()
            .map_err(|e| e.to_string())
            .map(|_| ())
    }

    /// Draw the menu over the dimmed panels.
    #[allow(clippy::too_many_arguments)]
    pub fn draw(
        &mut self,
        out: &mut TextBatch,
        atlas: &Atlas,
        ui: &Ui,
        cx: &MenuCtx<'_>,
        w: f32,
        h: f32,
        clock: f64,
    ) {
        self.hits.clear();
        self.qr_rect = None;
        let rows = self.rows(ui, cx);
        if self.edit.is_none() {
            self.settle(&rows, 1);
        }
        let sel = self.selected().min(rows.len().saturating_sub(1));
        let s = (h / 1080.0).clamp(0.5, 3.0);
        // Dim everything; the panels behind are already blurred.
        out.rect(0.0, 0.0, w, h, [0.0, 0.004, 0.002, 0.55]);
        let m = (w.min(h) * 0.05).max(8.0);
        let panel = [m, m, w - 2.0 * m, h - 2.0 * m];
        out.rounded(
            panel[0],
            panel[1],
            panel[2],
            panel[3],
            12.0 * s,
            [0.0, 0.012, 0.007, 0.84],
        );
        let accent = [0.55, 1.0, 0.7, 1.0];
        let base = [0.82, 0.95, 0.86, 0.96];
        let dim = [0.5, 0.66, 0.56, 0.92];
        let fs = (30.0 * s).clamp(10.0, 72.0);
        let adv = fs * ADV;
        let lh = fs * 1.35;
        let pad = fs * 1.2;
        let x0 = panel[0] + pad;
        let right = panel[0] + panel[2] - pad;
        let mut y = panel[1] + pad * 0.8;
        // Header.
        let tfs = fs * 1.9;
        let tx = out.text(atlas, x0, y, tfs, accent, "BITFROST");
        out.text(
            atlas,
            tx + adv * 1.5,
            y + tfs - fs * 0.95,
            fs * 0.75,
            dim,
            &format!("{}  ·  {}", crate::VERSION, ui.t("menu-tagline")),
        );
        y += tfs * 1.15;
        if let Some(name) = cx.running {
            let t = ui.ta(
                "menu-running",
                &[("source", ui.plain(name).as_str().into())],
            );
            out.text(
                atlas,
                x0,
                y,
                fs * 0.7,
                dim,
                &take_cols(&t, ((right - x0) / (fs * 0.7 * ADV)) as usize),
            );
        }
        y += fs * 1.1;
        if self.page != Page::Main {
            let title = match self.page {
                Page::Demo => ui.t("menu-demo"),
                Page::Live => ui.t("menu-live"),
                Page::Replay => ui.t("menu-replay"),
                Page::Settings => ui.t("menu-settings"),
                Page::Devices => ui.t("menu-devices"),
                Page::Device(_) => ui.t("menu-device-title"),
                Page::About => ui.t("menu-about"),
                Page::Kiosk => ui.t("menu-kiosk"),
                Page::Detectors => ui.t("menu-detectors"),
                Page::Main => String::new(),
            };
            out.text(atlas, x0, y, fs * 1.1, accent, &title);
            y += fs * 1.6;
        }
        let footer_y = panel[1] + panel[3] - pad * 0.6 - fs * 0.75;
        let hint_key = if self.edit.is_some() {
            "menu-keys-edit"
        } else {
            "menu-keys"
        };
        let ffs = fs * 0.72;
        out.text(
            atlas,
            x0,
            footer_y,
            ffs,
            dim,
            &take_cols(&ui.t(hint_key), ((right - x0) / (ffs * ADV)) as usize),
        );
        let mut bottom = footer_y - fs * 0.6;
        let msg = self
            .error
            .clone()
            .map(|e| (e, [1.0, 0.45, 0.35, 1.0]))
            .or_else(|| {
                self.note
                    .as_ref()
                    .filter(|(_, t)| clock - t < 4.0 && clock >= *t)
                    .map(|(n, _)| (n.clone(), accent))
            });
        if let Some((text, color)) = msg {
            let cols = ((right - x0) / (fs * 0.8 * ADV)) as usize;
            let lines = wrap(&text, cols.max(10));
            for (k, l) in lines.iter().take(3).enumerate().rev() {
                let ly = bottom - fs * 0.8 * 1.25 * (lines.len().min(3) - k) as f32;
                out.text(atlas, x0, ly, fs * 0.8, color, l);
            }
            bottom -= fs * 0.8 * 1.25 * lines.len().min(3) as f32 + fs * 0.4;
        }

        // Rows on the left; About has its text and QR code on the right.
        let about = self.page == Page::About;
        let col_w = if about {
            (right - x0) * 0.42
        } else {
            ((right - x0) * 0.55).max((48.0 * adv).min(right - x0))
        };
        let visible = (((bottom - y) / lh).floor() as usize).max(1);
        if sel < self.scroll {
            self.scroll = sel;
        } else if sel >= self.scroll + visible {
            self.scroll = sel + 1 - visible;
        }
        self.scroll = self.scroll.min(rows.len().saturating_sub(visible));
        let mut ry = y;
        for (i, r) in rows.iter().enumerate().skip(self.scroll).take(visible) {
            let selected = i == sel && r.selectable();
            if selected {
                out.rounded(
                    x0 - adv,
                    ry - fs * 0.15,
                    col_w + 2.0 * adv,
                    lh * 0.92,
                    6.0 * s,
                    [0.1, 0.32, 0.18, 0.75],
                );
            }
            if r.selectable() {
                self.hits
                    .push(([x0 - adv, ry - fs * 0.15, col_w + 2.0 * adv, lh * 0.92], i));
            }
            let color = if !r.selectable() {
                dim
            } else if selected {
                [1.0, 1.0, 0.9, 1.0]
            } else {
                base
            };
            let cols = (col_w / adv) as usize;
            let vcols = text_cols(&r.value);
            let lcols = text_cols(&r.label);
            if r.value.is_empty() {
                out.text(atlas, x0, ry, fs, color, &take_cols(&r.label, cols));
            } else if lcols + vcols + 2 <= cols {
                out.text(atlas, x0, ry, fs, color, &r.label);
                let vx = x0 + col_w - vcols as f32 * adv;
                out.text(
                    atlas,
                    vx,
                    ry,
                    fs,
                    if selected { accent } else { dim },
                    &r.value,
                );
            } else {
                // Not enough room: the value takes what it needs (at most
                // half), the label the rest.
                let vmax = vcols.min(cols / 2);
                let label = take_cols(&r.label, cols.saturating_sub(vmax + 1));
                out.text(atlas, x0, ry, fs, color, &label);
                let value = take_cols(&r.value, vmax);
                let vx = x0 + col_w - text_cols(&value) as f32 * adv;
                out.text(
                    atlas,
                    vx,
                    ry,
                    fs,
                    if selected { accent } else { dim },
                    &value,
                );
            }
            ry += lh;
        }
        if rows.len() > visible {
            let t = format!(
                "{}–{} / {}",
                self.scroll + 1,
                (self.scroll + visible).min(rows.len()),
                rows.len()
            );
            out.text(
                atlas,
                x0 + col_w - text_cols(&t) as f32 * fs * 0.7 * ADV,
                y - fs * 1.1,
                fs * 0.7,
                dim,
                &t,
            );
        }

        // Right column: the hint of the selected row, or About.
        let rx = x0 + col_w + pad * 1.5;
        let rw = right - rx;
        if about {
            self.draw_about(out, atlas, ui, [rx, y, rw, bottom - y], fs, ry, x0, col_w);
        } else if rw > fs * 6.0
            && let Some(r) = rows.get(sel)
            && !r.hint.is_empty()
        {
            let hfs = fs * 0.8;
            let cols = ((rw / (hfs * ADV)) as usize).max(8);
            let mut hy = y;
            for l in wrap(&r.hint, cols) {
                if hy + hfs > bottom {
                    break;
                }
                out.text(atlas, rx, hy, hfs, dim, &l);
                hy += hfs * 1.3;
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_about(
        &mut self,
        out: &mut TextBatch,
        atlas: &Atlas,
        ui: &Ui,
        area: [f32; 4],
        fs: f32,
        rows_end: f32,
        x0: f32,
        col_w: f32,
    ) {
        let dim = [0.62, 0.76, 0.66, 0.95];
        let head = [0.55, 1.0, 0.7, 1.0];
        // Left, below the rows: the donation QR code and the address.
        let qr_top = rows_end + fs * 0.6;
        let qr_room = (area[1] + area[3] - qr_top - fs * 2.6).min(col_w * 0.8);
        if let Some((mods, n)) = &self.qr
            && qr_room > (*n as f32 + 8.0) * 1.5
        {
            let quiet = 4.0;
            let cell = (qr_room / (*n as f32 + 2.0 * quiet)).floor().max(1.5);
            let size = cell * (*n as f32 + 2.0 * quiet);
            out.text(
                atlas,
                x0,
                qr_top,
                fs * 0.8,
                head,
                &ui.t("menu-about-donate"),
            );
            let qy = qr_top + fs * 1.2;
            out.rect(x0, qy, size, size, [1.0, 1.0, 1.0, 1.0]);
            for row in 0..*n {
                let mut col = 0;
                while col < *n {
                    if mods[row * n + col] {
                        let start = col;
                        while col < *n && mods[row * n + col] {
                            col += 1;
                        }
                        out.rect(
                            x0 + (quiet + start as f32) * cell,
                            qy + (quiet + row as f32) * cell,
                            (col - start) as f32 * cell,
                            cell,
                            [0.0, 0.0, 0.0, 1.0],
                        );
                    } else {
                        col += 1;
                    }
                }
            }
            self.qr_rect = Some([x0, qy, size, size]);
            let afs = (fs * 0.7).min(col_w / (BTC_ADDRESS.len() as f32 * ADV));
            out.text(
                atlas,
                x0,
                qy + size + fs * 0.4,
                afs,
                [0.9, 1.0, 0.9, 1.0],
                BTC_ADDRESS,
            );
        }
        // Right: what Bitfrost does and does not do, measured hardware.
        let paras: Vec<(bool, String)> = vec![
            (true, ui.t("menu-about-what-title")),
            (false, ui.t("menu-about-what")),
            (false, ui.t("menu-about-not")),
            (false, ui.t("menu-about-limits")),
            (true, ui.t("menu-about-hw-title")),
            (false, ui.t("menu-about-hw-1050")),
            (false, ui.t("menu-about-hw-hd520")),
            (false, ui.t("menu-about-hw-warp")),
            (false, ui.t("menu-about-hw-note")),
        ];
        // Shrink the text until it fits the column.
        let mut tfs = fs * 0.78;
        let lines = loop {
            let cols = ((area[2] / (tfs * ADV)) as usize).max(10);
            let mut v: Vec<(bool, String)> = Vec::new();
            for (title, p) in &paras {
                if *title && !v.is_empty() {
                    v.push((false, String::new()));
                }
                for l in wrap(p, cols) {
                    v.push((*title, l));
                }
            }
            if v.len() as f32 * tfs * 1.28 <= area[3] || tfs < 7.0 {
                break v;
            }
            tfs *= 0.92;
        };
        let mut y = area[1];
        for (title, l) in lines {
            if y + tfs > area[1] + area[3] {
                break;
            }
            out.text(atlas, area[0], y, tfs, if title { head } else { dim }, &l);
            y += tfs * 1.28;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn settings() -> UiSettings {
        UiSettings {
            lang: Lang::En,
            lang_set: false,
            privacy: Privacy::Office,
            scheme: bitfrost_audio::Scheme::Ambient,
            volume: 0.5,
            quality: None,
            layout: Layout::One,
            start: StartMode::Menu,
            profile: DemoProfile::Home,
            kiosk: crate::kiosk::KioskConfig::default(),
            kiosk_set: false,
            detectors_off: Vec::new(),
            detectors_set: false,
        }
    }

    #[test]
    fn kiosk_settings_step_and_keep_a_scene() {
        use crate::kiosk::{KioskConfig, QuietHours};
        use crate::panel::SceneKind;
        let mut k = KioskConfig::default();
        // Scenes in and out; the last one stays.
        step_kiosk(&mut k, SetKey::KioskScene(SceneKind::Trigram), true);
        assert_eq!(k.playlist.last(), Some(&SceneKind::Trigram));
        for s in SceneKind::ALL {
            if k.playlist.contains(&s) {
                step_kiosk(&mut k, SetKey::KioskScene(s), true);
            }
        }
        // Removed in key order: the last scene asked stays.
        assert_eq!(k.playlist, [SceneKind::Topology]);
        // Times step through their lists and wrap; a value between two
        // steps goes to the next one.
        step_kiosk(&mut k, SetKey::KioskDwell, true);
        assert_eq!(k.dwell_s, 120.0);
        k.dwell_s = 100.0;
        step_kiosk(&mut k, SetKey::KioskDwell, false);
        assert_eq!(k.dwell_s, 90.0);
        k.dwell_s = 600.0;
        step_kiosk(&mut k, SetKey::KioskDwell, true);
        assert_eq!(k.dwell_s, 30.0);
        step_kiosk(&mut k, SetKey::KioskHold, false);
        assert_eq!(k.anomaly_hold_s, 45.0);
        step_kiosk(&mut k, SetKey::KioskCamera, true);
        assert!(!k.director_camera);
        // Quiet hours in half hours; past 23:30 they are off, and on again.
        step_kiosk(&mut k, SetKey::KioskQuietFrom, true);
        assert_eq!(
            k.quiet_hours,
            Some(QuietHours {
                start: 22 * 60 + 30,
                end: 7 * 60
            })
        );
        for _ in 0..3 {
            step_kiosk(&mut k, SetKey::KioskQuietFrom, true);
        }
        assert_eq!(k.quiet_hours, None);
        step_kiosk(&mut k, SetKey::KioskQuietFrom, true);
        assert_eq!(
            k.quiet_hours,
            Some(QuietHours {
                start: 0,
                end: 7 * 60
            })
        );
        step_kiosk(&mut k, SetKey::KioskQuietUntil, false);
        assert_eq!(k.quiet_hours.unwrap().end, 6 * 60 + 30);
        // The end never equals the start.
        k.quiet_hours = Some(QuietHours { start: 60, end: 30 });
        step_kiosk(&mut k, SetKey::KioskQuietUntil, true);
        assert_eq!(k.quiet_hours.unwrap().end, 90);
        step_kiosk(&mut k, SetKey::KioskBrightness, true);
        assert!((k.quiet_brightness - 0.4).abs() < 1e-6);
        k.quiet_brightness = 1.0;
        step_kiosk(&mut k, SetKey::KioskBrightness, true);
        assert!((k.quiet_brightness - 0.1).abs() < 1e-6);
        step_kiosk(&mut k, SetKey::KioskBrightness, false);
        assert!((k.quiet_brightness - 1.0).abs() < 1e-6);
    }

    #[test]
    fn keyboard_reaches_every_page_and_back() {
        let ui = Ui::new(Lang::En, Privacy::Office, Default::default());
        let st = settings();
        let cx = MenuCtx {
            settings: &st,
            running: None,
            quality_now: Quality::High,
            live_available: true,
        };
        let mut m = Menu::new();
        m.ifaces = vec![
            IfaceRow {
                name: "lo".into(),
                detail: String::new(),
                default_route: false,
            },
            IfaceRow {
                name: "eth0".into(),
                detail: String::new(),
                default_route: true,
            },
        ];
        m.show();
        // Main: demo, live, replay, settings, devices, about, quit (no
        // resume without a running mode).
        assert_eq!(m.key(MenuKey::Enter, &ui, &cx), None);
        assert_eq!(m.page(), Page::Demo);
        // Moving to Office previews it behind the menu.
        assert_eq!(
            m.key(MenuKey::Down, &ui, &cx),
            Some(MenuOut::Preview(DemoProfile::Office))
        );
        assert_eq!(
            m.key(MenuKey::Enter, &ui, &cx),
            Some(MenuOut::Launch(LaunchReq::Demo(DemoProfile::Office)))
        );
        m.key(MenuKey::Back, &ui, &cx);
        assert_eq!(m.page(), Page::Main);
        m.key(MenuKey::Down, &ui, &cx);
        m.key(MenuKey::Enter, &ui, &cx);
        assert_eq!(m.page(), Page::Live);
        // The default route is preselected.
        assert_eq!(
            m.key(MenuKey::Enter, &ui, &cx),
            Some(MenuOut::Launch(LaunchReq::Live("eth0".into())))
        );
        m.key(MenuKey::Back, &ui, &cx);
        m.key(MenuKey::Down, &ui, &cx);
        m.key(MenuKey::Down, &ui, &cx);
        m.key(MenuKey::Enter, &ui, &cx);
        assert_eq!(m.page(), Page::Settings);
        assert_eq!(
            m.key(MenuKey::Right, &ui, &cx),
            Some(MenuOut::Set(SetKey::Lang, 1))
        );
        assert_eq!(
            m.key(MenuKey::Left, &ui, &cx),
            Some(MenuOut::Set(SetKey::Lang, -1))
        );
        m.key(MenuKey::Back, &ui, &cx);
        // Up from the top wraps to Quit.
        m.key(MenuKey::Home, &ui, &cx);
        m.key(MenuKey::Up, &ui, &cx);
        assert_eq!(m.key(MenuKey::Enter, &ui, &cx), Some(MenuOut::Quit));
        // Esc on the main page does nothing without a running mode, and
        // resumes with one.
        assert_eq!(m.key(MenuKey::Back, &ui, &cx), None);
        let cx2 = MenuCtx {
            running: Some("demo"),
            ..cx
        };
        assert_eq!(m.key(MenuKey::Back, &ui, &cx2), Some(MenuOut::Resume));
    }

    #[test]
    fn replay_path_is_typed() {
        let ui = Ui::new(Lang::En, Privacy::Office, Default::default());
        let st = settings();
        let cx = MenuCtx {
            settings: &st,
            running: Some("demo"),
            quality_now: Quality::High,
            live_available: false,
        };
        let mut m = Menu::new();
        m.show_page(Page::Replay);
        m.replays.clear();
        m.key(MenuKey::Enter, &ui, &cx);
        assert!(m.editing());
        m.text("/tmp/x.pcapX");
        m.key(MenuKey::Backspace, &ui, &cx);
        m.key(MenuKey::Enter, &ui, &cx);
        assert_eq!(m.replay_path, "/tmp/x.pcap");
        m.key(MenuKey::Down, &ui, &cx);
        assert_eq!(
            m.key(MenuKey::Enter, &ui, &cx),
            Some(MenuOut::Launch(LaunchReq::Replay("/tmp/x.pcap".into())))
        );
    }

    #[test]
    fn devices_page_edits_the_state_file() {
        let dir = std::env::temp_dir().join(format!("bitfrost-menu-dev-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let mut k = KnownDevices::default();
        k.set_label([0x02, 0, 0, 0, 0, 9], "x", 1_700_000_000);
        k.set_label([0x02, 0, 0, 0, 0, 9], "", 1_700_000_000);
        k.merge(&bitfrost_core::watch::SeenDevice {
            mac: [0x02, 0, 0, 0, 0, 9],
            source: 0,
            first_ns: 1_700_000_000_000_000_000,
            last_ns: 1_700_000_100_000_000_000,
            vendor: String::new(),
            names: vec!["tablet.local".into()],
        });
        bitfrost_probe::known::save(&dir, "eth0", &k).unwrap();
        let ui = Ui::new(Lang::En, Privacy::Office, Default::default());
        let st = settings();
        let cx = MenuCtx {
            settings: &st,
            running: Some("demo"),
            quality_now: Quality::High,
            live_available: true,
        };
        let mut m = Menu::new();
        m.state_dir = Some(dir.clone());
        m.show_page(Page::Devices);
        assert_eq!(m.devices.len(), 1);
        assert!(m.devices[0].randomized());
        m.key(MenuKey::Enter, &ui, &cx);
        assert_eq!(m.page(), Page::Device(0));
        // Name.
        m.key(MenuKey::Enter, &ui, &cx);
        m.text("Kitchen tablet");
        m.key(MenuKey::Enter, &ui, &cx);
        // Return alert off, not known.
        m.key(MenuKey::Down, &ui, &cx);
        m.key(MenuKey::Enter, &ui, &cx);
        m.key(MenuKey::Down, &ui, &cx);
        m.key(MenuKey::Right, &ui, &cx);
        let d = &bitfrost_probe::known::load(&dir, "eth0").devices[&[0x02, 0, 0, 0, 0, 9]];
        assert_eq!(d.label, "Kitchen tablet");
        assert!(!d.return_alert);
        assert!(!d.known);
        assert_eq!(d.names, vec!["tablet.local"]);
        bitfrost_core::devnames::set(
            [0x02, 0, 0, 0, 0, 9],
            "",
            bitfrost_core::devnames::Origin::User,
        );
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn utc_dates() {
        assert_eq!(utc_text(0), "1970-01-01 00:00 UTC");
        assert_eq!(utc_text(1_764_943_380), "2025-12-05 14:03 UTC");
        assert_eq!(utc_text(951_782_400), "2000-02-29 00:00 UTC");
    }

    #[test]
    fn the_qr_code_holds_the_owners_address() {
        let m = Menu::new();
        let (mods, n) = m.qr.as_ref().unwrap();
        assert_eq!(mods.len(), n * n);
        assert!(*n >= 21);
        assert_eq!(BTC_ADDRESS, "bc1qs6ex6rc7j4nceg0k6dhvf3hypgrksnddpshmny");
    }
}
