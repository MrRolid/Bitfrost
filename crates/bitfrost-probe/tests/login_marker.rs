//! The hard privacy rule of CleartextLogin: neither the password nor the
//! user name, nor a piece of them, nor the password's length leaves the
//! parser. Every login fixture runs with a unique marker user name and
//! password through the real classifier; everything it gives out is
//! searched. (JSON and text output of `bitfrost watch`:
//! `crates/bitfrost/tests/watch_fixtures.rs`; what the window draws:
//! `crates/bitfrost-view/tests/login_marker.rs`.)

use std::sync::Mutex;

use bitfrost_core::classifier::{Classifier, Config, RawPacket};
use bitfrost_core::parse::{LinkDir, linktype};
use bitfrost_core::watch::known::KnownDevices;
use bitfrost_core::watch::{self, Detector};
use bitfrost_core::{Collect, Event, StrKind, snap, watchgen};

const USER: &str = "uHg4TtR8nYcP5";
const PASS: &str = "qXz7VbK9wJfM2";

/// Everything logged by the program, at every level.
static LOG: Mutex<String> = Mutex::new(String::new());
struct Log;
impl log::Log for Log {
    fn enabled(&self, _: &log::Metadata<'_>) -> bool {
        true
    }
    fn log(&self, r: &log::Record<'_>) {
        LOG.lock()
            .unwrap()
            .push_str(&format!("{} {}\n", r.target(), r.args()));
    }
    fn flush(&self) {}
}

#[derive(Default)]
struct Run {
    events: Vec<Event>,
    out: Collect,
    devices: String,
}

/// One conversation through a new classifier; `cut` as the live capture
/// cuts it, or whole.
fn run(frames: &[watchgen::Timed], cut: bool) -> Run {
    let mut c = Classifier::new(Config {
        flow_slots: 256,
        ..Config::default()
    });
    let mut r = Run::default();
    for (ts, f) in frames {
        let n = if cut {
            snap::snap_policy(linktype::ETHERNET, f, 512) as usize
        } else {
            f.len()
        };
        r.events.extend(c.process_with(
            &RawPacket {
                ts_ns: *ts,
                linktype: linktype::ETHERNET,
                data: &f[..n.min(f.len())],
                wire_len: f.len() as u32,
                dir: LinkDir::Unknown,
                source_id: 0,
            },
            &mut r.out,
        ));
    }
    let mut k = KnownDevices::default();
    for d in c.watch.seen_devices() {
        k.merge(&d);
    }
    r.devices = k.format("eth0");
    r
}

/// Everything a run gave out, as (what, bytes).
fn given_out(r: &Run) -> Vec<(&'static str, Vec<u8>)> {
    let mut v: Vec<(&'static str, Vec<u8>)> = vec![("devices file", r.devices.clone().into())];
    for e in &r.events {
        v.push(("event sample", e.sample.to_vec()));
        v.push(("event", format!("{e:?}").into()));
    }
    // One key per packet (Telnet): what each side sent, joined without the
    // padding of the samples, both sides apart and in order.
    let mut ports: Vec<Option<u16>> = r.events.iter().map(|e| Some(e.src_port)).collect();
    ports.push(None);
    ports.sort();
    ports.dedup();
    for port in ports {
        v.push((
            "event samples, joined",
            r.events
                .iter()
                .filter(|e| port.is_none_or(|p| p == e.src_port))
                .flat_map(|e| e.sample)
                .filter(|&b| b != 0)
                .collect(),
        ));
    }
    v.push((
        "payload samples, joined",
        r.out
            .payloads
            .iter()
            .flat_map(|p| p.data[..p.len as usize].to_vec())
            .collect(),
    ));
    for s in &r.out.strings {
        v.push(("string", s.text.clone().into()));
    }
    for f in &r.out.flows {
        v.push(("flow record", f.name().into()));
        v.push(("flow record", format!("{f:?}").into()));
    }
    for p in &r.out.payloads {
        v.push(("payload sample", p.data.to_vec()));
    }
    for d in &r.out.dns {
        v.push(("dns", format!("{d:?}").into()));
    }
    v
}

#[test]
fn no_piece_of_a_login_leaves_the_parser() {
    log::set_logger(&Log).unwrap();
    log::set_max_level(log::LevelFilter::Trace);
    log::info!("logger works");
    let traces = watchgen::traces(USER, PASS);
    let cases = watchgen::logins(USER, PASS);
    // The markers really are in the traffic of every case with a login.
    for c in cases.iter().filter(|c| c.want.is_some()) {
        let sent: Vec<u8> = c.frames.iter().flat_map(|f| f.1.clone()).collect();
        assert!(
            watchgen::find_trace(&sent, &traces).is_some(),
            "{}: no marker sent",
            c.name
        );
    }
    let mut alerts = 0;
    for c in &cases {
        for cut in [false, true] {
            let r = run(&c.frames, cut);
            for (what, bytes) in given_out(&r) {
                if let Some(t) = watchgen::find_trace(&bytes, &traces) {
                    panic!(
                        "{} (cut: {cut}): {:?} in the {what}: {:?}",
                        c.name,
                        String::from_utf8_lossy(t),
                        String::from_utf8_lossy(&bytes)
                    );
                }
            }
            for s in r.out.strings.iter().filter(|s| s.kind == StrKind::Anomaly) {
                let n = watch::decode(&s.text).unwrap();
                if n.det == Detector::CleartextLogin {
                    alerts += 1;
                    let keys: Vec<&str> = n.fields.iter().map(|f| f.0).collect();
                    assert_eq!(keys, ["protocol", "client", "server", "port"], "{}", c.name);
                }
            }
        }
    }
    assert!(alerts >= 40, "{alerts} alerts");
    let log = LOG.lock().unwrap();
    assert!(log.contains("logger works"));
    if let Some(t) = watchgen::find_trace(log.as_bytes(), &traces) {
        panic!("{:?} in the log", String::from_utf8_lossy(t));
    }
}

/// Two passwords of different length: everything given out is the same.
/// Except a password typed over Telnet: each key is a packet of its own,
/// and packets are shown as packets. Nothing says that they are keys of a
/// password: the marked packets and the note are the same.
#[test]
fn the_length_of_a_password_does_not_show() {
    let short = watchgen::logins(USER, "qXz7VbK9w");
    let long = watchgen::logins(USER, "qXz7VbK9wJf");
    let mut differ = Vec::new();
    for (a, b) in short
        .iter()
        .zip(&long)
        .filter(|(a, _)| a.want.is_some() && a.name != "telnet-typed")
    {
        let (ra, rb) = (run(&a.frames, true), run(&b.frames, true));
        let same = ra.events == rb.events
            && ra.out.strings == rb.out.strings
            && ra.out.flows == rb.out.flows
            && ra.out.payloads == rb.out.payloads
            && ra.devices == rb.devices;
        if !same {
            for (x, y) in ra.events.iter().zip(&rb.events).filter(|(x, y)| x != y) {
                println!("{}: {x:?}\n    {y:?}", a.name);
            }
            differ.push(a.name);
        }
    }
    assert!(differ.is_empty(), "{differ:?}");
}

#[test]
fn a_typed_password_marks_the_same_packets_at_any_length() {
    let seen = |pass: &str| {
        let cases = watchgen::logins(USER, pass);
        let c = cases.iter().find(|c| c.name == "telnet-typed").unwrap();
        let r = run(&c.frames, true);
        let marked = r
            .events
            .iter()
            .filter(|e| e.has(bitfrost_core::flags::ANOMALY))
            .count();
        let notes: Vec<(bool, u64, u32)> = r
            .out
            .strings
            .iter()
            .filter(|s| s.kind == StrKind::Anomaly)
            .map(|s| watch::decode(&s.text).unwrap())
            .map(|n| (n.new, n.packets, n.occurrences))
            .collect();
        (marked, notes)
    };
    assert_eq!(seen("qXz7"), (1, vec![(true, 1, 1)]));
    assert_eq!(seen("qXz7"), seen("qXz7VbK9wJfM2-and-more"));
}
