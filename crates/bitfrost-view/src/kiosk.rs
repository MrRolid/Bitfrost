//! Kiosk mode (a lobby or kitchen screen): the active panel rotates through
//! a playlist of scenes. The rotation is driven by data and a clock, never
//! by chance (SCENES 0.1/4, 7.2):
//!
//! - every `dwell` seconds the next playlist scene that has something to
//!   show takes over; a scene without its data (Yggdrasil without plain
//!   DNS, the trigram cube without payload samples) is skipped while it
//!   stays empty, and the current scene is left early when it runs empty;
//! - a new anomaly (warning or alert) switches at once to the scene that
//!   highlights its culprit ([`scene_for`]) and stays there at least
//!   `anomaly_hold` seconds; then the playlist goes on where it left off.
//!   An anomaly for the scene already held only relabels it (the hold is
//!   not extended, so a stream of port scans cannot hide the other
//!   anomalies); one for another scene waits for the hold to end, and is
//!   dropped when it waited longer than `anomaly_hold`;
//! - with no data at all nothing switches: a still screen is information.
//!
//! [`Director`] is pure logic on the viewer's simulated clock (it stops in
//! bullet time), so the demo timeline gives the same sequence every time.

use bitfrost_core::watch::{Detector, Severity};

use crate::panel::SceneKind;

/// A scene has something to show when its data arrived within this many
/// seconds.
pub const CONTENT_S: f64 = 60.0;
/// Length of the crossfade between two scenes (wall-clock seconds).
pub const FADE_S: f64 = 0.8;
/// The mouse pointer hides after this many seconds without movement.
pub const CURSOR_HIDE_S: f64 = 3.0;
/// At most this many anomalies wait for the current hold to end.
const MAX_PENDING: usize = 4;

/// `[kiosk]` in the config.
#[derive(Clone, Debug, PartialEq)]
pub struct KioskConfig {
    pub playlist: Vec<SceneKind>,
    /// Seconds per playlist scene.
    pub dwell_s: f64,
    /// Seconds an anomaly keeps its scene at least.
    pub anomaly_hold_s: f64,
    /// The director camera follows real things in the 3D scenes
    /// ([`crate::kiosk_cam`]); off: automatic framing only.
    pub director_camera: bool,
    /// Quiet hours (local time; None: never quiet).
    pub quiet_hours: Option<QuietHours>,
    /// Brightness during quiet hours (0.05–1).
    pub quiet_brightness: f32,
}

impl Default for KioskConfig {
    fn default() -> Self {
        KioskConfig {
            playlist: vec![
                SceneKind::Rain,
                SceneKind::Planetarium,
                SceneKind::Topology,
                SceneKind::Yggdrasil,
                SceneKind::Flocks,
            ],
            dwell_s: 90.0,
            anomaly_hold_s: 60.0,
            director_camera: true,
            quiet_hours: Some(QuietHours::DEFAULT),
            quiet_brightness: QUIET_BRIGHTNESS,
        }
    }
}

/// Default brightness during quiet hours.
pub const QUIET_BRIGHTNESS: f32 = 0.3;
/// The brightness rises to normal for an anomaly this fast (1/e, s) …
pub const LIFT_S: f32 = 0.3;
/// … and dims again (or into quiet hours) this slowly.
pub const DIM_S: f32 = 4.0;

/// Quiet hours (SCENES 7.7): from `start` to `end`, minutes after local
/// midnight; `start > end` wraps over midnight ("22:00-07:00").
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct QuietHours {
    pub start: u16,
    pub end: u16,
}

impl QuietHours {
    pub const DEFAULT: QuietHours = QuietHours {
        start: 22 * 60,
        end: 7 * 60,
    };

    /// "22:00-07:00" (also "22:00–07:00", "7:30-8:00"); an empty string
    /// disables quiet hours (Ok(None)).
    pub fn parse(s: &str) -> Result<Option<QuietHours>, String> {
        let s = s.trim();
        if s.is_empty() {
            return Ok(None);
        }
        let err = || format!("'{s}' is not a time range like 22:00-07:00");
        let (a, b) = s.split_once(['-', '–']).ok_or_else(err)?;
        let hm = |t: &str| -> Option<u16> {
            let (h, m) = t.trim().split_once(':')?;
            if h.is_empty() || h.len() > 2 || m.len() != 2 {
                return None;
            }
            let (h, m): (u16, u16) = (h.parse().ok()?, m.parse().ok()?);
            (h < 24 && m < 60).then_some(h * 60 + m)
        };
        let (start, end) = (hm(a).ok_or_else(err)?, hm(b).ok_or_else(err)?);
        if start == end {
            return Err(format!(
                "'{s}': quiet hours must not start and end at the same time"
            ));
        }
        Ok(Some(QuietHours { start, end }))
    }

    /// Whether `minute` (after local midnight) is inside.
    pub fn contains(&self, minute: u16) -> bool {
        let m = minute % (24 * 60);
        if self.start < self.end {
            (self.start..self.end).contains(&m)
        } else {
            m >= self.start || m < self.end
        }
    }

    /// "22:00-07:00".
    pub fn text(&self) -> String {
        format!(
            "{:02}:{:02}-{:02}:{:02}",
            self.start / 60,
            self.start % 60,
            self.end / 60,
            self.end % 60
        )
    }
}

/// The text of `[kiosk] quiet_hours` (empty: off).
pub fn quiet_text(q: Option<QuietHours>) -> String {
    q.map_or(String::new(), |q| q.text())
}

/// Brightness of the kiosk screen (pure logic on a local clock given by the
/// caller, so tests use a fake one): in quiet hours the whole picture dims
/// to `quiet_brightness` and the sound is muted; an anomaly still shows and
/// lifts the brightness to normal while its hold lasts, then it dims again.
/// Screen care, not a data effect; the legend says so.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Night {
    /// Current brightness 0..1 (multiplies the panels and the HUD).
    pub level: f32,
    /// In quiet hours now (sound muted).
    pub quiet: bool,
}

impl Default for Night {
    fn default() -> Self {
        Night {
            level: 1.0,
            quiet: false,
        }
    }
}

impl Night {
    /// One frame: `minute` = local minutes after midnight (None: unknown,
    /// never quiet), `anomaly`: an anomaly hold is on screen, `dt` wall
    /// seconds. Starts at the target at once on the first call.
    pub fn step(&mut self, cfg: &KioskConfig, minute: Option<u16>, anomaly: bool, dt: f32) {
        self.quiet = match (cfg.quiet_hours, minute) {
            (Some(q), Some(m)) => q.contains(m),
            _ => false,
        };
        let target = if self.quiet && !anomaly {
            cfg.quiet_brightness.clamp(0.05, 1.0)
        } else {
            1.0
        };
        let tau = if target > self.level { LIFT_S } else { DIM_S };
        let k = 1.0 - (-dt.max(0.0) / tau).exp();
        self.level += (target - self.level) * k;
        if (target - self.level).abs() < 1e-3 {
            self.level = target;
        }
    }
}

/// The scene that highlights the culprit of an anomaly best:
/// - a port scan: the planetarium, where the scanner is a rogue body
///   sweeping across the orbits;
/// - floods of SYN or RST packets: the flocks, where the sender is a
///   predator scattering the birds;
/// - everything about a LAN device (new, returning, ARP, rogue DHCP or
///   router, poisoning, MAC flood, foreign DNS, a login in plain text): the
///   topology map, where its node is marked;
/// - a DNS tunnel: the DNS tree, where the tunnel's branch is red.
pub fn scene_for(det: Detector) -> SceneKind {
    match det {
        Detector::PortScan => SceneKind::Planetarium,
        Detector::SynFlood | Detector::RstStorm => SceneKind::Flocks,
        Detector::DnsTunnel => SceneKind::Yggdrasil,
        Detector::NewDevice
        | Detector::Return
        | Detector::ArpSpoof
        | Detector::RogueDhcp
        | Detector::RogueRa
        | Detector::LlmnrPoison
        | Detector::MacFlood
        | Detector::ForeignDns
        | Detector::CleartextLogin => SceneKind::Topology,
    }
}

/// Why the current scene is on screen (the HUD says it).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Why {
    /// The playlist (also the first scene).
    Rotation,
    /// An anomaly of this detector.
    Anomaly(Detector),
    /// Chosen with a scene key (1–8); the playlist goes on after `dwell`.
    Key,
}

/// What arrived in one frame.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Input {
    /// Any event (network or disk).
    pub any: bool,
    /// Network packets.
    pub packets: bool,
    /// Plain DNS messages (what the DNS tree grows from).
    pub dns: bool,
    /// Payload samples (what the trigram cube draws).
    pub payload: bool,
}

/// The playlist and anomaly logic.
#[derive(Clone, Debug)]
pub struct Director {
    cfg: KioskConfig,
    pub scene: SceneKind,
    pub why: Why,
    /// When the current scene was chosen.
    since: f64,
    /// An anomaly keeps its scene until then.
    hold_until: f64,
    /// Playlist index of the last scene the rotation chose.
    pos: usize,
    last_any: f64,
    last_packets: f64,
    last_dns: f64,
    last_payload: f64,
    /// Anomalies waiting for the hold to end (one per scene): scene,
    /// detector, when it came.
    pending: Vec<(SceneKind, Detector, f64)>,
}

impl Director {
    /// Starts on the first playlist scene (the rain when the playlist is
    /// empty, which the config parser does not allow).
    pub fn new(cfg: KioskConfig, now: f64) -> Director {
        let scene = cfg.playlist.first().copied().unwrap_or(SceneKind::Rain);
        Director {
            cfg,
            scene,
            why: Why::Rotation,
            since: now,
            hold_until: f64::NEG_INFINITY,
            pos: 0,
            last_any: f64::NEG_INFINITY,
            last_packets: f64::NEG_INFINITY,
            last_dns: f64::NEG_INFINITY,
            last_payload: f64::NEG_INFINITY,
            pending: Vec::new(),
        }
    }

    pub fn config(&self) -> &KioskConfig {
        &self.cfg
    }

    /// Note what arrived this frame.
    pub fn observe(&mut self, now: f64, i: Input) {
        if i.any {
            self.last_any = now;
        }
        if i.packets {
            self.last_packets = now;
        }
        if i.dns {
            self.last_dns = now;
        }
        if i.payload {
            self.last_payload = now;
        }
    }

    /// A Watcher note. Only the first report of a warning or an alert
    /// moves the screen (updates and info / notice lines do not, the same
    /// rule as for the scenes).
    pub fn anomaly(&mut self, det: Detector, sev: Severity, new: bool, now: f64) {
        if !new || sev < Severity::Warn {
            return;
        }
        let scene = scene_for(det);
        if let Some(p) = self.pending.iter_mut().find(|p| p.0 == scene) {
            p.1 = det;
        } else if self.pending.len() < MAX_PENDING {
            self.pending.push((scene, det, now));
        }
    }

    /// A scene key: that scene, as long as a playlist scene would stay.
    pub fn key(&mut self, kind: SceneKind, now: f64) {
        self.scene = kind;
        self.why = Why::Key;
        self.since = now;
        self.hold_until = f64::NEG_INFINITY;
        self.pending.clear();
    }

    /// Whether `kind` has data to show at `now`.
    pub fn has_content(&self, kind: SceneKind, now: f64) -> bool {
        let last = match kind {
            SceneKind::Rain => self.last_any,
            SceneKind::Yggdrasil => self.last_dns,
            SceneKind::Trigram => self.last_payload,
            SceneKind::Waterfall
            | SceneKind::Planetarium
            | SceneKind::Collider
            | SceneKind::Flocks
            | SceneKind::Topology => self.last_packets,
        };
        now - last <= CONTENT_S
    }

    fn holding(&self, now: f64) -> bool {
        now < self.hold_until
    }

    /// An anomaly holds the screen now (quiet hours lift the brightness).
    pub fn anomaly_on_screen(&self, now: f64) -> bool {
        self.holding(now) && matches!(self.why, Why::Anomaly(_))
    }

    /// New settings (the menu): the playlist and the times take effect
    /// from now; the scene on screen stays.
    pub fn set_config(&mut self, cfg: KioskConfig) {
        if let Some(i) = cfg.playlist.iter().position(|&s| s == self.scene) {
            self.pos = i;
        } else {
            self.pos = self.pos.min(cfg.playlist.len().saturating_sub(1));
        }
        self.cfg = cfg;
    }

    /// The next playlist scene with content after `pos`, other than the
    /// current one (None: nothing else to show).
    fn next_in_playlist(&self, now: f64) -> Option<usize> {
        let n = self.cfg.playlist.len();
        (1..=n).map(|k| (self.pos + k) % n).find(|&i| {
            let s = self.cfg.playlist[i];
            s != self.scene && self.has_content(s, now)
        })
    }

    /// Advance to `now`. Returns the scene to switch to and why; the
    /// current scene and its reason are in `scene` and `why`.
    pub fn step(&mut self, now: f64) -> Option<(SceneKind, Why)> {
        let before = self.scene;
        // An anomaly for the scene already held only relabels it.
        if self.holding(now)
            && let Some(i) = self.pending.iter().position(|p| p.0 == self.scene)
        {
            let (_, det, _) = self.pending.remove(i);
            self.why = Why::Anomaly(det);
        }
        let hold = self.cfg.anomaly_hold_s;
        self.pending.retain(|p| now - p.2 <= hold);
        if !self.holding(now) && !self.pending.is_empty() {
            let (scene, det, _) = self.pending.remove(0);
            self.scene = scene;
            self.why = Why::Anomaly(det);
            self.since = now;
            self.hold_until = now + self.cfg.anomaly_hold_s;
        } else if !self.holding(now) {
            let hold_over = matches!(self.why, Why::Anomaly(_));
            let dwell_over = now - self.since >= self.cfg.dwell_s;
            let empty = !self.has_content(self.scene, now);
            if hold_over || dwell_over || empty {
                match self.next_in_playlist(now) {
                    Some(i) => {
                        self.pos = i;
                        self.scene = self.cfg.playlist[i];
                        self.why = Why::Rotation;
                        self.since = now;
                    }
                    None => {
                        // Nothing else has data: the scene stays; after an
                        // anomaly it counts as the rotation's again.
                        if hold_over || dwell_over {
                            self.why = Why::Rotation;
                            self.since = now;
                        }
                    }
                }
            }
        }
        (self.scene != before).then_some((self.scene, self.why))
    }
}

/// Parse a playlist entry ("rain", "planetarium", …).
pub fn parse_scene(s: &str) -> Option<SceneKind> {
    SceneKind::parse(s).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn all_data(d: &mut Director, now: f64) {
        d.observe(
            now,
            Input {
                any: true,
                packets: true,
                dns: true,
                payload: true,
            },
        );
    }

    /// Run with data every second (except DNS when `dns` is false) and
    /// return the switches.
    fn run(
        d: &mut Director,
        from: f64,
        to: f64,
        dns: bool,
        anomalies: &[(f64, Detector)],
    ) -> Vec<(f64, SceneKind, Why)> {
        let mut out = Vec::new();
        let mut t = from;
        while t <= to {
            d.observe(
                t,
                Input {
                    any: true,
                    packets: true,
                    dns,
                    payload: true,
                },
            );
            for &(at, det) in anomalies {
                if at == t {
                    d.anomaly(det, Severity::Warn, true, t);
                }
            }
            if let Some((s, w)) = d.step(t) {
                out.push((t, s, w));
            }
            t += 1.0;
        }
        out
    }

    #[test]
    fn rotation_follows_the_playlist_every_dwell() {
        let mut d = Director::new(KioskConfig::default(), 0.0);
        let sw = run(&mut d, 0.0, 450.0, true, &[]);
        let scenes: Vec<(f64, SceneKind)> = sw.iter().map(|s| (s.0, s.1)).collect();
        assert_eq!(
            scenes,
            [
                (90.0, SceneKind::Planetarium),
                (180.0, SceneKind::Topology),
                (270.0, SceneKind::Yggdrasil),
                (360.0, SceneKind::Flocks),
                (450.0, SceneKind::Rain),
            ]
        );
        assert!(sw.iter().all(|s| s.2 == Why::Rotation));
    }

    #[test]
    fn a_scene_without_its_data_is_skipped() {
        let mut d = Director::new(KioskConfig::default(), 0.0);
        let sw = run(&mut d, 0.0, 300.0, false, &[]);
        let scenes: Vec<SceneKind> = sw.iter().map(|s| s.1).collect();
        // Yggdrasil never comes: no plain DNS.
        assert_eq!(
            scenes,
            [
                SceneKind::Planetarium,
                SceneKind::Topology,
                SceneKind::Flocks
            ]
        );
        assert_eq!(sw[2].0, 270.0);
    }

    #[test]
    fn the_current_scene_is_left_when_it_runs_empty() {
        let cfg = KioskConfig {
            playlist: vec![SceneKind::Yggdrasil, SceneKind::Rain],
            ..KioskConfig::default()
        };
        let mut d = Director::new(cfg, 0.0);
        all_data(&mut d, 0.0);
        assert_eq!(d.step(0.0), None);
        // Packets keep coming, DNS stopped at 0: the tree is empty after
        // CONTENT_S and the rain takes over before the dwell is over.
        let sw = run(&mut d, 1.0, 80.0, false, &[]);
        assert_eq!(sw, [(61.0, SceneKind::Rain, Why::Rotation)]);
    }

    #[test]
    fn an_anomaly_switches_at_once_and_holds() {
        let mut d = Director::new(KioskConfig::default(), 0.0);
        let sw = run(&mut d, 0.0, 200.0, true, &[(30.0, Detector::PortScan)]);
        assert_eq!(
            sw,
            [
                (
                    30.0,
                    SceneKind::Planetarium,
                    Why::Anomaly(Detector::PortScan)
                ),
                // Held 60 s, then the playlist goes on after the rain.
                (90.0, SceneKind::Topology, Why::Rotation),
                (180.0, SceneKind::Yggdrasil, Why::Rotation),
            ]
        );
    }

    #[test]
    fn anomalies_during_a_hold_wait_or_relabel_it() {
        let mut d = Director::new(KioskConfig::default(), 0.0);
        let sw = run(
            &mut d,
            0.0,
            200.0,
            true,
            &[
                (10.0, Detector::NewDevice),
                // Same scene: relabelled, the hold still ends at 70.
                (20.0, Detector::ArpSpoof),
                // Another scene: waits for the hold.
                (30.0, Detector::PortScan),
                // Waits too, but longer than the hold: dropped.
                (40.0, Detector::SynFlood),
                (150.0, Detector::RstStorm),
            ],
        );
        assert_eq!(
            sw,
            [
                (10.0, SceneKind::Topology, Why::Anomaly(Detector::NewDevice)),
                (
                    70.0,
                    SceneKind::Planetarium,
                    Why::Anomaly(Detector::PortScan)
                ),
                (130.0, SceneKind::Topology, Why::Rotation),
                (150.0, SceneKind::Flocks, Why::Anomaly(Detector::RstStorm)),
            ]
        );
    }

    #[test]
    fn a_relabelled_hold_names_the_latest_anomaly() {
        let mut d = Director::new(KioskConfig::default(), 0.0);
        run(
            &mut d,
            0.0,
            30.0,
            true,
            &[(10.0, Detector::NewDevice), (20.0, Detector::ArpSpoof)],
        );
        assert_eq!(d.why, Why::Anomaly(Detector::ArpSpoof));
    }

    #[test]
    fn updates_and_notices_do_not_move_the_screen() {
        let mut d = Director::new(KioskConfig::default(), 0.0);
        all_data(&mut d, 0.0);
        d.anomaly(Detector::PortScan, Severity::Alert, false, 0.0);
        d.anomaly(Detector::Return, Severity::Notice, true, 0.0);
        d.anomaly(Detector::NewDevice, Severity::Info, true, 0.0);
        assert_eq!(d.step(1.0), None);
        assert_eq!(d.why, Why::Rotation);
    }

    #[test]
    fn without_data_nothing_switches() {
        let mut d = Director::new(KioskConfig::default(), 0.0);
        for t in 0..1000 {
            assert_eq!(d.step(t as f64), None, "t = {t}");
        }
        assert_eq!(d.scene, SceneKind::Rain);
    }

    #[test]
    fn a_scene_key_restarts_the_dwell() {
        let mut d = Director::new(KioskConfig::default(), 0.0);
        all_data(&mut d, 0.0);
        d.key(SceneKind::Collider, 50.0);
        let sw = run(&mut d, 50.0, 140.0, true, &[]);
        assert_eq!(sw, [(140.0, SceneKind::Planetarium, Why::Rotation)]);
    }

    #[test]
    fn quiet_hours_parse_and_wrap_over_midnight() {
        let q = QuietHours::parse("22:00-07:00").unwrap().unwrap();
        assert_eq!(q, QuietHours::DEFAULT);
        assert_eq!(q.text(), "22:00-07:00");
        for (m, inside) in [
            (21 * 60 + 59, false),
            (22 * 60, true),
            (23 * 60 + 59, true),
            (0, true),
            (6 * 60 + 59, true),
            (7 * 60, false),
            (12 * 60, false),
        ] {
            assert_eq!(q.contains(m), inside, "{m}");
        }
        let day = QuietHours::parse(" 7:30 – 12:00 ").unwrap().unwrap();
        assert!(day.contains(8 * 60) && !day.contains(12 * 60) && !day.contains(7 * 60));
        assert_eq!(QuietHours::parse(""), Ok(None));
        for bad in [
            "22-07",
            "25:00-07:00",
            "22:00",
            "22:00-22:00",
            "22:60-01:00",
            "x",
        ] {
            assert!(QuietHours::parse(bad).is_err(), "{bad}");
        }
    }

    /// A fake clock walks through an evening, a night with an anomaly and
    /// a morning.
    #[test]
    fn quiet_hours_dim_mute_and_lift_for_an_anomaly() {
        let cfg = KioskConfig::default();
        let mut n = Night::default();
        let mut d = Director::new(cfg.clone(), 0.0);
        // (local minute, sim seconds) – one frame a second; the clock jumps
        // over the hours nothing happens in.
        let at = |n: &mut Night, d: &Director, minute: u16, now: f64, frames: u32| {
            for _ in 0..frames {
                n.step(&cfg, Some(minute), d.anomaly_on_screen(now), 1.0);
            }
        };
        at(&mut n, &d, 21 * 60 + 50, 0.0, 30);
        assert_eq!((n.level, n.quiet), (1.0, false));
        at(&mut n, &d, 22 * 60, 30.0, 1);
        assert!(
            n.quiet && n.level < 1.0 && n.level > QUIET_BRIGHTNESS,
            "{n:?}"
        );
        at(&mut n, &d, 22 * 60 + 1, 31.0, 60);
        assert_eq!((n.level, n.quiet), (QUIET_BRIGHTNESS, true));
        // An anomaly at 03:00: back to normal at once for its hold …
        all_data(&mut d, 100.0);
        d.anomaly(Detector::PortScan, Severity::Alert, true, 100.0);
        d.step(100.0);
        assert!(d.anomaly_on_screen(100.0));
        n.step(&cfg, Some(180), d.anomaly_on_screen(100.0), 1.0 / 60.0);
        assert!(n.level > 0.3 && n.quiet, "{n:?}");
        at(&mut n, &d, 180, 101.0, 5);
        assert_eq!(n.level, 1.0);
        // … still quiet (muted), then dim again after the hold.
        assert!(n.quiet);
        let after = 100.0 + cfg.anomaly_hold_s;
        assert!(!d.anomaly_on_screen(after));
        at(&mut n, &d, 181, after, 60);
        assert_eq!(n.level, QUIET_BRIGHTNESS);
        // Morning.
        at(&mut n, &d, 7 * 60, after + 1.0, 5);
        assert_eq!((n.level, n.quiet), (1.0, false));
        // No local clock or quiet hours off: never quiet.
        let mut n = Night::default();
        n.step(&cfg, None, false, 10.0);
        assert_eq!((n.level, n.quiet), (1.0, false));
        let off = KioskConfig {
            quiet_hours: None,
            ..cfg.clone()
        };
        n.step(&off, Some(23 * 60), false, 10.0);
        assert_eq!((n.level, n.quiet), (1.0, false));
    }

    #[test]
    fn new_settings_keep_the_scene_on_screen() {
        let mut d = Director::new(KioskConfig::default(), 0.0);
        let sw = run(&mut d, 0.0, 100.0, true, &[]);
        assert_eq!(sw, [(90.0, SceneKind::Planetarium, Why::Rotation)]);
        d.set_config(KioskConfig {
            playlist: vec![SceneKind::Flocks, SceneKind::Planetarium, SceneKind::Rain],
            dwell_s: 30.0,
            ..KioskConfig::default()
        });
        let sw = run(&mut d, 101.0, 130.0, true, &[]);
        assert_eq!(sw, [(120.0, SceneKind::Rain, Why::Rotation)]);
    }

    #[test]
    fn every_detector_has_a_scene_in_the_default_playlist_or_the_tree() {
        let pl = KioskConfig::default().playlist;
        for det in Detector::ALL {
            assert!(pl.contains(&scene_for(det)), "{det:?}");
        }
    }
}
