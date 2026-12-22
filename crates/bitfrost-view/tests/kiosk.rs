//! Kiosk mode (v0.11): the scene rotation is driven by data, never by
//! chance. The office demo's first ten minutes run through the real
//! generator and detectors on a simulated clock and must give exactly the
//! same scene sequence every time.

use bitfrost_core::StrKind;
use bitfrost_core::watch::{self, Detector};
use bitfrost_probe::synth::{DemoOptions, DemoProfile, SyncDemo};
use bitfrost_view::kiosk::{Director, Input, KioskConfig, Why};
use bitfrost_view::kiosk_cam::{CamDirector, Follow, Subject};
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

use Follow::{BusiestFlow, NewDevice};
use SceneKind::{Flocks, Planetarium, Rain, Topology, Yggdrasil};
use Why::{Anomaly, Rotation};

/// The office demo raises an anomaly every 10–20 s: port scans keep coming
/// back to the planetarium, the LAN anomalies to the topology map. Each
/// holds its scene 60 s; one for the scene already shown only relabels it,
/// so the two take turns and the playlist waits. The DNS tunnel (found at
/// 72 s, again at 312 s) takes its turn on the DNS tree; the unencrypted
/// login at 75 s finds the topology map already on screen.
#[test]
fn office_demo_first_ten_minutes() {
    assert_eq!(
        sequence(DemoProfile::Office, 600),
        [
            (9, Planetarium, Anomaly(Detector::PortScan)),
            (69, Topology, Anomaly(Detector::LlmnrPoison)),
            (129, Yggdrasil, Anomaly(Detector::DnsTunnel)),
            (189, Topology, Anomaly(Detector::ArpSpoof)),
            (249, Planetarium, Anomaly(Detector::PortScan)),
            (309, Topology, Anomaly(Detector::ArpSpoof)),
            (369, Yggdrasil, Anomaly(Detector::DnsTunnel)),
            (429, Planetarium, Anomaly(Detector::PortScan)),
            (489, Topology, Anomaly(Detector::NewDevice)),
            (549, Planetarium, Anomaly(Detector::PortScan)),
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

/// A subject in words: an address (or MAC) of a host, the far end and
/// name of a flow.
fn describe(s: &Option<Subject>) -> String {
    let ip = |a: &([u8; 16], bool)| {
        if a.1 {
            std::net::Ipv6Addr::from(a.0).to_string()
        } else {
            std::net::Ipv4Addr::new(a.0[0], a.0[1], a.0[2], a.0[3]).to_string()
        }
    };
    match s {
        None => "-".into(),
        Some(Subject::Host { ip: Some(a), .. }) => ip(a),
        Some(Subject::Host { mac: Some(m), .. }) => format!(
            "{:02x}:{:02x}:{:02x}:{:02x}:{:02x}:{:02x}",
            m[0], m[1], m[2], m[3], m[4], m[5]
        ),
        Some(Subject::Host { .. }) => "?".into(),
        Some(Subject::Flow { far, name, .. }) => format!(
            "flow to {}{}",
            far.as_ref().map_or("?".into(), ip),
            name.as_ref().map_or(String::new(), |n| format!(" ({n})"))
        ),
    }
}

/// (tenth of a second, what the camera follows, whom) of every change of
/// the director camera in the first `seconds` of a demo, through the real
/// generator and detectors, driven as the viewer drives it.
fn camera_sequence(profile: DemoProfile, seconds: u64) -> Vec<(u64, Follow, String)> {
    let (mut demo, mut feed) = SyncDemo::open(&DemoOptions {
        profile,
        ..DemoOptions::default()
    });
    let mut cam = CamDirector::new();
    let mut out = Vec::new();
    let mut t = 0;
    while t <= seconds * 1_000_000_000 {
        demo.advance_to(t);
        let now = t as f64 / 1e9;
        // Records first: the viewer reads them before the next frame's
        // packets, which come after them in the feed.
        while let Some(r) = feed.pop_flow() {
            cam.record(&r);
        }
        feed.drain_events(usize::MAX, |e| {
            if !e.is_disk() {
                cam.packet(
                    (e.source_id, e.flow_id),
                    e.len as u32,
                    e.has(bitfrost_core::event::flags::ANOMALY),
                    now,
                );
            }
        });
        while let Some(s) = feed.pop_string() {
            if s.kind == StrKind::Anomaly
                && let Some(n) = watch::decode(&s.text)
            {
                cam.anomaly(n.det, n.sev, n.new, n.culprit(), now);
            }
        }
        while feed.pop_dns().is_some() {}
        while feed.pop_payload().is_some() {}
        if let Some(f) = cam.step(now) {
            out.push((t / STEP_NS, f.why, describe(&f.subject)));
        }
        t += STEP_NS;
    }
    out
}

/// The director camera on the office demo's first five minutes (times in
/// tenths of a second): the office demo stages an anomaly every 20 s, so
/// the camera mostly follows the source of one – the scanner, the new
/// device, the rogue DHCP server, the LLMNR responder, the ARP poisoner
/// (known by its MAC) – each for ANOMALY_FOLLOW_S. Where a gap leaves room,
/// the busiest flow of the last seconds (a large download, then an
/// intranet transfer) is followed. A port scan from the same scanner
/// during its own hold changes nothing (189–209 s). The DNS tunnel (72 s)
/// and the unencrypted login (75 s) come while the LLMNR responder is held,
/// and a newer anomaly (the new device at 83 s) is next when it ends: the
/// two of v0.12 change nothing here.
#[test]
fn office_demo_camera_first_five_minutes() {
    let seq = camera_sequence(DemoProfile::Office, 300);
    let want: Vec<(u64, Follow, &str)> = vec![
        (3, BusiestFlow, "flow to 192.0.2.99 (www.google.com)"),
        (91, Follow::Anomaly(Detector::PortScan), "10.13.37.66"),
        (291, NewDevice, "192.168.1.158"),
        (491, Follow::Anomaly(Detector::RogueDhcp), "192.168.8.1"),
        (691, Follow::Anomaly(Detector::LlmnrPoison), "192.168.1.77"),
        (891, NewDevice, "192.168.1.135"),
        (
            1091,
            Follow::Anomaly(Detector::ArpSpoof),
            "00:14:22:6d:31:07",
        ),
        (1291, Follow::Anomaly(Detector::PortScan), "10.13.37.66"),
        (1491, Follow::Anomaly(Detector::RogueDhcp), "192.168.8.1"),
        (1691, Follow::Anomaly(Detector::PortScan), "10.13.37.66"),
        (2091, Follow::Anomaly(Detector::LlmnrPoison), "192.168.1.77"),
        (2291, Follow::Anomaly(Detector::PortScan), "10.13.37.66"),
        (2491, NewDevice, "192.168.1.198"),
        (
            2691,
            BusiestFlow,
            "flow to 2001:db8::34ab:aee4 (intranet.corp.local)",
        ),
        (2756, Follow::Anomaly(Detector::LlmnrPoison), "192.168.1.77"),
        (
            2956,
            Follow::Anomaly(Detector::ArpSpoof),
            "00:14:22:6d:31:07",
        ),
    ];
    let got: Vec<(u64, Follow, &str)> = seq.iter().map(|(t, f, s)| (*t, *f, s.as_str())).collect();
    assert_eq!(got, want);
    // Minimum hold: a subject stays at least MIN_HOLD_S, an anomaly's
    // source ANOMALY_FOLLOW_S; only a new anomaly cuts a calm subject.
    let anomaly = |f: Follow| matches!(f, Follow::Anomaly(_) | Follow::NewDevice);
    for w in seq.windows(2) {
        let gap = (w[1].0 - w[0].0) as f64 / 10.0;
        let min = if anomaly(w[0].1) {
            bitfrost_view::kiosk_cam::ANOMALY_FOLLOW_S
        } else if anomaly(w[1].1) {
            0.0
        } else {
            bitfrost_view::kiosk_cam::MIN_HOLD_S
        };
        assert!(gap >= min - 1e-9, "{w:?}");
    }
}

/// Without traffic the director camera never leaves the overview (SCENES
/// 0.1: no motion without a data reason).
#[test]
fn a_silent_demo_keeps_the_camera_still() {
    let (mut demo, mut feed) = SyncDemo::open(&DemoOptions {
        profile: DemoProfile::Office,
        traffic: 0,
        ..DemoOptions::default()
    });
    let mut cam = CamDirector::new();
    // The flows running at the start end within the first minute.
    for k in 600..=3000u64 {
        let t = k * STEP_NS;
        demo.advance_to(t);
        while let Some(r) = feed.pop_flow() {
            cam.record(&r);
        }
        feed.drain_events(usize::MAX, |e| {
            cam.packet(
                (e.source_id, e.flow_id),
                e.len as u32,
                false,
                t as f64 / 1e9,
            )
        });
        while feed.pop_string().is_some() {}
        while feed.pop_dns().is_some() {}
        while feed.pop_payload().is_some() {}
        if k > 1000 {
            assert_eq!(cam.step(t as f64 / 1e9), None, "moved at {t} ns");
        } else {
            cam.step(t as f64 / 1e9);
        }
    }
    assert_eq!(cam.focus.why, Follow::Overview);
}
