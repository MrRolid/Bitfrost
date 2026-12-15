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
        }
    }
}

/// The scene that highlights the culprit of an anomaly best:
/// - a port scan: the planetarium, where the scanner is a rogue body
///   sweeping across the orbits;
/// - floods of SYN or RST packets: the flocks, where the sender is a
///   predator scattering the birds;
/// - everything about a LAN device (new, returning, ARP, rogue DHCP or
///   router, poisoning, MAC flood, foreign DNS): the topology map, where its
///   node is marked;
/// - DNS tunnelling (reserved): the DNS tree.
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
        | Detector::ForeignDns => SceneKind::Topology,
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
    fn every_detector_has_a_scene_in_the_default_playlist_or_the_tree() {
        let pl = KioskConfig::default().playlist;
        for det in Detector::ALL {
            assert!(pl.contains(&scene_for(det)), "{det:?}");
        }
    }
}
