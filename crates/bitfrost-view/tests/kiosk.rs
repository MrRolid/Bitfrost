//! Kiosk mode (v0.11): the scene rotation is driven by data, never by
//! chance. The office demo's first ten minutes run through the real
//! generator and detectors on a simulated clock and must give exactly the
//! same scene sequence every time.

use bitfrost_core::StrKind;
use bitfrost_core::watch::{self, Detector};
use bitfrost_probe::synth::{DemoOptions, DemoProfile, SyncDemo};
use bitfrost_view::kiosk::{Director, Input, KioskConfig, Why};
use bitfrost_view::panel::SceneKind;

/// Simulated frame step (10 frames per second).
const STEP_NS: u64 = 100_000_000;

/// (second, scene, why) of every switch in the first `seconds`.
fn sequence(profile: DemoProfile, seconds: u64) -> Vec<(u64, SceneKind, Why)> {
    let (mut demo, mut feed) = SyncDemo::open(&DemoOptions {
        profile,
        ..DemoOptions::default()
    });
    let mut d = Director::new(KioskConfig::default(), 0.0);
    let mut out = Vec::new();
    let mut t = 0;
    while t <= seconds * 1_000_000_000 {
        demo.advance_to(t);
        let now = t as f64 / 1e9;
        let mut input = Input::default();
        feed.drain_events(usize::MAX, |e| {
            input.any = true;
            input.packets |= !e.is_disk();
        });
        while let Some(s) = feed.pop_string() {
            if s.kind == StrKind::Anomaly
                && let Some(n) = watch::decode(&s.text)
            {
                d.anomaly(n.det, n.sev, n.new, now);
            }
        }
        while feed.pop_dns().is_some() {
            input.dns = true;
        }
        while feed.pop_payload().is_some() {
            input.payload = true;
        }
        while feed.pop_flow().is_some() {}
        d.observe(now, input);
        if let Some((scene, why)) = d.step(now) {
            out.push((t / 1_000_000_000, scene, why));
        }
        t += STEP_NS;
    }
    out
}

use SceneKind::{Flocks, Planetarium, Rain, Topology, Yggdrasil};
use Why::{Anomaly, Rotation};

/// The office demo raises an anomaly every 10–20 s: port scans keep coming
/// back to the planetarium, the LAN anomalies to the topology map. Each
/// holds its scene 60 s; one for the scene already shown only relabels it,
/// so the two take turns and the playlist waits.
#[test]
fn office_demo_first_ten_minutes() {
    assert_eq!(
        sequence(DemoProfile::Office, 600),
        [
            (9, Planetarium, Anomaly(Detector::PortScan)),
            (69, Topology, Anomaly(Detector::LlmnrPoison)),
            (129, Planetarium, Anomaly(Detector::PortScan)),
            (189, Topology, Anomaly(Detector::ArpSpoof)),
            (249, Planetarium, Anomaly(Detector::PortScan)),
            (309, Topology, Anomaly(Detector::ArpSpoof)),
            (369, Planetarium, Anomaly(Detector::PortScan)),
            (429, Topology, Anomaly(Detector::LlmnrPoison)),
            (489, Planetarium, Anomaly(Detector::PortScan)),
            (549, Topology, Anomaly(Detector::NewDevice)),
        ]
    );
}

/// The home demo's timeline has quiet stretches: the playlist runs (90 s
/// a scene), each staged attack interrupts it, then it goes on. The ARP
/// spoofing at 153 s comes while the topology map is already on screen:
/// it stays, relabelled, and its hold delays the next rotation to 213 s.
#[test]
fn home_demo_first_ten_minutes() {
    assert_eq!(
        sequence(DemoProfile::Home, 600),
        [
            (20, Planetarium, Anomaly(Detector::PortScan)),
            (80, Topology, Rotation),
            (213, Yggdrasil, Rotation),
            (303, Flocks, Rotation),
            (343, Topology, Anomaly(Detector::NewDevice)),
            (403, Rain, Rotation),
            (483, Topology, Anomaly(Detector::LlmnrPoison)),
            (543, Planetarium, Rotation),
        ]
    );
}

/// Without traffic nothing switches (SCENES 0.1: a still screen is
/// information).
#[test]
fn a_silent_demo_never_switches() {
    let (mut demo, mut feed) = SyncDemo::open(&DemoOptions {
        profile: DemoProfile::Office,
        traffic: 0,
        ..DemoOptions::default()
    });
    let mut d = Director::new(KioskConfig::default(), 0.0);
    // The flows running at the start end within the first minute.
    for k in 0..=3000u64 {
        let t = k * STEP_NS;
        demo.advance_to(t);
        let mut input = Input::default();
        feed.drain_events(usize::MAX, |e| {
            input.any = true;
            input.packets |= !e.is_disk();
        });
        while feed.pop_string().is_some() {}
        while feed.pop_dns().is_some() {}
        while feed.pop_payload().is_some() {}
        while feed.pop_flow().is_some() {}
        d.observe(t as f64 / 1e9, input);
        assert_eq!(d.step(t as f64 / 1e9), None, "switched at {t} ns");
    }
}
