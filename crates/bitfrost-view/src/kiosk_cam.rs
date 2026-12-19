//! Director camera of kiosk mode (SCENES 7.2, 0.1/9): in the 3D scenes the
//! camera moves only toward real things and otherwise rests on a calm
//! overview.
//!
//! [`CamDirector`] picks *what* to follow, by identity, never by position:
//!
//! 1. the source of a new anomaly (a warning or an alert): its culprit from
//!    the Watcher note, or, for a flood without a culprit (SYN flood, RST
//!    storm, MAC flood), the flow that carried the most marked packets in
//!    the last [`BUSY_S`] seconds. A new device is followed as such;
//! 2. the busiest flow of the last [`BUSY_S`] seconds, when it really stands
//!    out: at least [`BUSY_SHARE`] of the bytes and [`BUSY_MIN_BYTES`];
//! 3. otherwise the overview, where it stays still.
//!
//! Every subject is held at least [`MIN_HOLD_S`] (an anomaly
//! [`ANOMALY_FOLLOW_S`]) so the picture stays readable from across a room;
//! only a new anomaly cuts a calmer subject short. A busier flow replaces
//! the followed one only when it carries [`BUSY_MARGIN`] times its bytes.
//! The scene then looks the identity up ([`crate::panel::Panel::locate`]);
//! a subject it does not draw (sampled out, not grown yet, a scene without
//! hosts such as the trigram cube) leaves the camera on the overview and
//! the HUD says "overview". Pure logic on the simulated clock, like the
//! scene rotation: the demo timeline gives the same sequence every time.

use std::collections::{BTreeMap, VecDeque};

use bitfrost_core::FlowRecord;
use bitfrost_core::watch::{Culprit, Detector, Severity};

/// The busiest flow is measured over this many seconds.
pub const BUSY_S: usize = 10;
/// A flow stands out with at least this share of the bytes …
pub const BUSY_SHARE: f64 = 0.25;
/// … and at least this many bytes in [`BUSY_S`] (about 10 kB/s).
pub const BUSY_MIN_BYTES: u64 = 100_000;
/// A busier flow takes over only with this many times the bytes of the one
/// followed (no flapping between two similar flows).
pub const BUSY_MARGIN: f64 = 1.5;
/// Every subject (and the overview after one) stays at least this long.
pub const MIN_HOLD_S: f64 = 12.0;
/// The source of an anomaly is followed this long.
pub const ANOMALY_FOLLOW_S: f64 = 20.0;
/// Flow records are pruned to the window's flows from this many on.
const RECORDS_PRUNE: usize = 8192;
/// An anomaly waiting for a hold to end is dropped after this long.
const PENDING_S: f64 = ANOMALY_FOLLOW_S;
/// The camera glides toward its subject: 1/e in this many seconds (slow,
/// readable from across a room).
pub const GLIDE_S: f32 = 2.5;
/// A followed subject fills this share of the overview's extent.
pub const FOLLOW_SHARE: f32 = 0.3;

/// Who or what the camera follows (identities, not positions).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Subject {
    /// A host by address and / or MAC (the culprit of an anomaly, a new
    /// device).
    Host {
        ip: Option<([u8; 16], bool)>,
        mac: Option<[u8; 6]>,
    },
    /// A flow (source, flow id) with its two ends and the name the probe
    /// saw for it, when its record is known.
    Flow {
        key: (u8, u32),
        far: Option<([u8; 16], bool)>,
        near: Option<([u8; 16], bool)>,
        name: Option<String>,
    },
}

/// Why the camera is where it is (the HUD caption).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Follow {
    /// The calm overview of the whole scene.
    Overview,
    /// The source of an anomaly of this detector.
    Anomaly(Detector),
    /// A new device on the LAN.
    NewDevice,
    /// The busiest flow of the last seconds.
    BusiestFlow,
}

/// What the camera follows.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Focus {
    pub why: Follow,
    /// None for the overview.
    pub subject: Option<Subject>,
}

impl Focus {
    pub const OVERVIEW: Focus = Focus {
        why: Follow::Overview,
        subject: None,
    };
}

/// Bytes of one flow in one second.
#[derive(Clone, Copy, Debug, Default)]
struct Tally {
    bytes: u64,
    /// Packets marked by a detector (ANOMALY flag).
    marked: u32,
}

/// Bytes and marked packets per flow (source, flow id).
type Tallies = BTreeMap<(u8, u32), Tally>;

/// The camera's subject picker.
#[derive(Clone, Debug)]
pub struct CamDirector {
    pub focus: Focus,
    /// When the current focus was chosen.
    since: f64,
    /// The current focus may not change before this.
    hold_until: f64,
    /// Per second: bytes and marked packets of every flow.
    window: VecDeque<(i64, Tallies)>,
    /// Ends of flows seen in the window (from their records).
    records: BTreeMap<(u8, u32), FlowRecord>,
    /// `records` is pruned to the window's flows at this size.
    prune_at: usize,
    /// New anomalies waiting (detector, culprit, when): the newest last.
    pending: VecDeque<(Detector, Option<Culprit>, f64)>,
}

impl Default for CamDirector {
    fn default() -> Self {
        CamDirector::new()
    }
}

fn ip_of(a: &[u8; 16], v6: bool) -> Option<([u8; 16], bool)> {
    (a.iter().any(|&b| b != 0)).then_some((*a, v6))
}

impl CamDirector {
    pub fn new() -> CamDirector {
        CamDirector {
            focus: Focus::OVERVIEW,
            since: f64::NEG_INFINITY,
            hold_until: f64::NEG_INFINITY,
            window: VecDeque::new(),
            records: BTreeMap::new(),
            prune_at: RECORDS_PRUNE,
            pending: VecDeque::new(),
        }
    }

    /// A packet: its flow's bytes in this second (`marked`: a detector
    /// marked it as part of an anomaly).
    pub fn packet(&mut self, key: (u8, u32), bytes: u32, marked: bool, now: f64) {
        let sec = now.floor() as i64;
        if self.window.back().is_none_or(|w| w.0 != sec) {
            self.window.push_back((sec, BTreeMap::new()));
        }
        while self
            .window
            .front()
            .is_some_and(|w| w.0 <= sec - BUSY_S as i64)
        {
            self.window.pop_front();
        }
        let t = self
            .window
            .back_mut()
            .expect("pushed above")
            .1
            .entry(key)
            .or_default();
        t.bytes += bytes as u64;
        t.marked += marked as u32;
    }

    /// A flow's record (its ends and name).
    pub fn record(&mut self, r: &FlowRecord) {
        if self.records.len() >= self.prune_at {
            // Keep the flows of the window; the next pruning waits until
            // the map doubled (amortised, also with many live flows).
            let live: std::collections::BTreeSet<(u8, u32)> = self
                .window
                .iter()
                .flat_map(|w| w.1.keys().copied())
                .collect();
            self.records.retain(|k, _| live.contains(k));
            self.prune_at = (self.records.len() * 2).max(RECORDS_PRUNE);
        }
        self.records.insert((r.source_id, r.flow_id), *r);
    }

    /// A Watcher note: only the first report of a warning or an alert
    /// moves the camera (the same rule as for the scenes).
    pub fn anomaly(
        &mut self,
        det: Detector,
        sev: Severity,
        new: bool,
        culprit: Option<Culprit>,
        now: f64,
    ) {
        if !new || sev < Severity::Warn {
            return;
        }
        // A returning device caused nothing: no scene blames it.
        if det == Detector::Return {
            return;
        }
        self.pending.push_back((det, culprit, now));
        while self.pending.len() > 4 {
            self.pending.pop_front();
        }
    }

    /// Bytes and marked packets per flow over the window ending at `now`.
    fn totals(&self, now: f64) -> BTreeMap<(u8, u32), Tally> {
        let sec = now.floor() as i64;
        let mut out: BTreeMap<(u8, u32), Tally> = BTreeMap::new();
        for (s, m) in &self.window {
            if *s <= sec - BUSY_S as i64 || *s > sec {
                continue;
            }
            for (k, t) in m {
                let o = out.entry(*k).or_default();
                o.bytes += t.bytes;
                o.marked += t.marked;
            }
        }
        out
    }

    fn flow_subject(&self, key: (u8, u32)) -> Subject {
        let r = self.records.get(&key);
        Subject::Flow {
            key,
            far: r.and_then(|r| ip_of(&r.remote_ip, r.v6)),
            near: r.and_then(|r| ip_of(&r.local_ip, r.v6)),
            name: r.and_then(|r| {
                let n = r.name();
                (!n.is_empty()).then(|| n.to_string())
            }),
        }
    }

    /// The busiest flow if it stands out: (flow, bytes).
    fn busiest(totals: &BTreeMap<(u8, u32), Tally>) -> Option<((u8, u32), u64)> {
        let all: u64 = totals.values().map(|t| t.bytes).sum();
        // The first of equals (BTreeMap order): deterministic.
        let (k, t) = totals
            .iter()
            .fold(None::<(&(u8, u32), &Tally)>, |best, kv| match best {
                Some(b) if b.1.bytes >= kv.1.bytes => Some(b),
                _ => Some(kv),
            })?;
        (t.bytes >= BUSY_MIN_BYTES && t.bytes as f64 >= all as f64 * BUSY_SHARE)
            .then_some((*k, t.bytes))
    }

    /// The source of an anomaly: its culprit, else the flow that carried
    /// the most marked packets (floods name no culprit).
    fn anomaly_focus(
        &self,
        det: Detector,
        culprit: Option<Culprit>,
        totals: &BTreeMap<(u8, u32), Tally>,
    ) -> Option<Focus> {
        let why = if det == Detector::NewDevice {
            Follow::NewDevice
        } else {
            Follow::Anomaly(det)
        };
        let subject = match culprit {
            Some(c) if c.ip.is_some() || c.mac.is_some() => Subject::Host {
                ip: c.ip,
                mac: c.mac,
            },
            _ => {
                let (k, _) = totals.iter().filter(|(_, t)| t.marked > 0).fold(
                    None::<(&(u8, u32), &Tally)>,
                    |best, kv| match best {
                        Some(b) if b.1.marked >= kv.1.marked => Some(b),
                        _ => Some(kv),
                    },
                )?;
                self.flow_subject(*k)
            }
        };
        Some(Focus {
            why,
            subject: Some(subject),
        })
    }

    fn set(&mut self, f: Focus, now: f64, hold: f64) -> bool {
        self.hold_until = now + hold;
        if f == self.focus {
            return false;
        }
        self.focus = f;
        self.since = now;
        true
    }

    /// Advance to `now`; returns the new focus when it changed.
    pub fn step(&mut self, now: f64) -> Option<Focus> {
        self.pending.retain(|p| now - p.2 <= PENDING_S);
        let totals = self.totals(now);
        let calm = !matches!(self.focus.why, Follow::Anomaly(_) | Follow::NewDevice);
        // A new anomaly cuts a calmer subject short; another anomaly waits
        // for the hold.
        if !self.pending.is_empty() && (calm || now >= self.hold_until) {
            // The newest anomaly first (the screen shows what just happened).
            while let Some((det, culprit, _)) = self.pending.pop_back() {
                if let Some(f) = self.anomaly_focus(det, culprit, &totals) {
                    self.pending.clear();
                    return self
                        .set(f, now, ANOMALY_FOLLOW_S)
                        .then(|| self.focus.clone());
                }
            }
        }
        if now < self.hold_until {
            return None;
        }
        let busiest = Self::busiest(&totals);
        let next = match (&self.focus.subject, busiest) {
            // The followed flow stays unless a clearly busier one came.
            (Some(Subject::Flow { key, .. }), Some((k, bytes)))
                if self.focus.why == Follow::BusiestFlow =>
            {
                let cur = totals.get(key).map_or(0, |t| t.bytes);
                let cur_ok = cur >= BUSY_MIN_BYTES
                    && cur as f64
                        >= totals.values().map(|t| t.bytes).sum::<u64>() as f64 * BUSY_SHARE;
                if k == *key || (cur_ok && (bytes as f64) < cur as f64 * BUSY_MARGIN) {
                    return None;
                }
                Focus {
                    why: Follow::BusiestFlow,
                    subject: Some(self.flow_subject(k)),
                }
            }
            (_, Some((k, _))) => Focus {
                why: Follow::BusiestFlow,
                subject: Some(self.flow_subject(k)),
            },
            (_, None) => Focus::OVERVIEW,
        };
        if next == self.focus {
            return None;
        }
        self.set(next, now, MIN_HOLD_S).then(|| self.focus.clone())
    }

    /// Seconds the current focus has been on.
    pub fn age(&self, now: f64) -> f64 {
        now - self.since
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rec(flow: u32, far: u8) -> FlowRecord {
        let mut r = FlowRecord {
            flow_id: flow,
            ..FlowRecord::default()
        };
        r.local_ip[..4].copy_from_slice(&[192, 168, 1, 10]);
        r.remote_ip[..4].copy_from_slice(&[198, 51, 100, far]);
        r
    }

    /// Feed flows at constant rates (bytes per 0.1 s) from `from` to `to`
    /// and return the focus changes.
    fn run(
        d: &mut CamDirector,
        from: f64,
        to: f64,
        rates: &[(u32, u32)],
        notes: &[(f64, Detector, Option<Culprit>)],
    ) -> Vec<(f64, Follow, Option<Subject>)> {
        let mut out = Vec::new();
        let mut k = (from * 10.0).round() as i64;
        while k as f64 / 10.0 <= to {
            let now = k as f64 / 10.0;
            for &(flow, b) in rates {
                d.record(&rec(flow, flow as u8));
                d.packet((0, flow), b, false, now);
            }
            for (at, det, c) in notes {
                if (*at - now).abs() < 1e-9 {
                    d.anomaly(*det, Severity::Warn, true, *c, now);
                }
            }
            if let Some(f) = d.step(now) {
                out.push(((now * 10.0).round() / 10.0, f.why, f.subject));
            }
            k += 1;
        }
        out
    }

    fn flow(n: u32) -> Option<Subject> {
        let mut far = [0u8; 16];
        far[..4].copy_from_slice(&[198, 51, 100, n as u8]);
        let mut near = [0u8; 16];
        near[..4].copy_from_slice(&[192, 168, 1, 10]);
        Some(Subject::Flow {
            key: (0, n),
            far: Some((far, false)),
            near: Some((near, false)),
            name: None,
        })
    }

    #[test]
    fn without_data_the_camera_stays_on_the_overview() {
        let mut d = CamDirector::new();
        for k in 0..6000 {
            assert_eq!(d.step(k as f64 / 10.0), None);
        }
        assert_eq!(d.focus, Focus::OVERVIEW);
    }

    #[test]
    fn even_traffic_is_an_overview() {
        // Ten flows of the same size: none stands out.
        let mut d = CamDirector::new();
        let rates: Vec<(u32, u32)> = (1..=10).map(|f| (f, 4000)).collect();
        assert!(run(&mut d, 0.0, 120.0, &rates, &[]).is_empty());
    }

    #[test]
    fn the_busiest_flow_is_followed_and_held() {
        let mut d = CamDirector::new();
        // Flow 1 dominates; small flows around it.
        let sw = run(&mut d, 0.0, 30.0, &[(1, 5000), (2, 500), (3, 500)], &[]);
        // Once it carried BUSY_MIN_BYTES (50 kB/s: after 2 s).
        assert_eq!(sw, [(1.9, Follow::BusiestFlow, flow(1))]);
        // Flow 2 becomes a little busier: not enough to take over.
        let sw = run(&mut d, 30.1, 60.0, &[(1, 5000), (2, 6000)], &[]);
        assert!(sw.is_empty(), "{sw:?}");
        // Flow 2 is far busier: it takes over once the window shows it.
        let sw = run(&mut d, 60.1, 90.0, &[(1, 2000), (2, 9000)], &[]);
        assert_eq!(sw.len(), 1, "{sw:?}");
        assert_eq!((sw[0].1, &sw[0].2), (Follow::BusiestFlow, &flow(2)));
        // Traffic stops: back to the overview after the window.
        let sw = run(&mut d, 90.1, 120.0, &[], &[]);
        // (when what is left in the window falls under BUSY_MIN_BYTES).
        assert_eq!(sw, [(98.0, Follow::Overview, None)]);
    }

    #[test]
    fn an_anomaly_cuts_in_and_holds() {
        let mut d = CamDirector::new();
        let mut ip = [0u8; 16];
        ip[..4].copy_from_slice(&[10, 13, 37, 66]);
        let c = Culprit {
            ip: Some((ip, false)),
            mac: None,
            claimed: None,
        };
        let sw = run(
            &mut d,
            0.0,
            60.0,
            &[(1, 5000)],
            &[(5.0, Detector::PortScan, Some(c))],
        );
        let host = Some(Subject::Host {
            ip: Some((ip, false)),
            mac: None,
        });
        assert_eq!(
            sw,
            [
                (1.9, Follow::BusiestFlow, flow(1)),
                // During the flow's hold: an anomaly cuts in at once …
                (5.0, Follow::Anomaly(Detector::PortScan), host),
                // … and is followed for its hold, then the flow again.
                (25.0, Follow::BusiestFlow, flow(1)),
            ]
        );
    }

    #[test]
    fn a_flood_without_a_culprit_follows_its_marked_flow() {
        let mut d = CamDirector::new();
        for k in 0..20 {
            let now = k as f64 / 10.0;
            d.record(&rec(7, 7));
            d.packet((0, 7), 60, true, now);
            d.packet((0, 8), 60, false, now);
        }
        d.anomaly(Detector::SynFlood, Severity::Alert, true, None, 2.0);
        let f = d.step(2.0).unwrap();
        assert_eq!(f.why, Follow::Anomaly(Detector::SynFlood));
        assert_eq!(f.subject, flow(7));
        // Updates and notices do not move the camera.
        d.anomaly(Detector::PortScan, Severity::Alert, false, None, 3.0);
        d.anomaly(Detector::NewDevice, Severity::Info, true, None, 3.0);
        assert_eq!(d.step(3.0), None);
    }

    #[test]
    fn records_stay_bounded_by_the_window() {
        let mut d = CamDirector::new();
        for k in 0..100_000u32 {
            let now = k as f64 * 0.001;
            d.record(&rec(k, 1));
            d.packet((0, k), 60, false, now);
        }
        // 10 s of window at 1000 flows a second, at most twice that kept.
        assert!(d.records.len() <= 2 * 11_000, "{}", d.records.len());
    }

    #[test]
    fn a_second_anomaly_waits_for_the_hold() {
        let mut d = CamDirector::new();
        let host = |n: u8| Culprit {
            ip: None,
            mac: Some([2, 0, 0, 0, 0, n]),
            claimed: None,
        };
        let sw = run(
            &mut d,
            0.0,
            60.0,
            &[],
            &[
                (1.0, Detector::NewDevice, Some(host(1))),
                (10.0, Detector::ArpSpoof, Some(host(2))),
                // Comes during the second hold: waits a second.
                (40.0, Detector::LlmnrPoison, Some(host(3))),
            ],
        );
        let h = |n: u8| {
            Some(Subject::Host {
                ip: None,
                mac: Some([2, 0, 0, 0, 0, n]),
            })
        };
        assert_eq!(
            sw,
            [
                (1.0, Follow::NewDevice, h(1)),
                (21.0, Follow::Anomaly(Detector::ArpSpoof), h(2)),
                (41.0, Follow::Anomaly(Detector::LlmnrPoison), h(3)),
            ]
        );
    }
}
