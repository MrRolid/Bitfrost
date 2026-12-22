//! False positives of CleartextLogin and DnsTunnel on every capture and
//! demo that existed before them (expected: none).

use std::path::PathBuf;

use bitfrost_core::StrKind;
use bitfrost_core::classifier::{Classifier, Config, RawPacket};
use bitfrost_core::parse::LinkDir;
use bitfrost_core::watch::{self, Detector};
use bitfrost_probe::pcap::PcapReader;
use bitfrost_probe::synth::{DemoOptions, DemoProfile, SyncDemo};

const NEW: [Detector; 2] = [Detector::CleartextLogin, Detector::DnsTunnel];

/// New alerts of the two detectors in a capture: detector and evidence.
fn capture(name: &str) -> Vec<String> {
    let p = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../tests/pcap")
        .join(name);
    let mut r = PcapReader::open(&p).unwrap();
    let mut c = Classifier::new(Config::default());
    let mut out = bitfrost_core::Collect::default();
    while let Some(rec) = r.next_record().unwrap() {
        c.process_with(
            &RawPacket {
                ts_ns: rec.ts_ns,
                linktype: rec.linktype,
                data: rec.data,
                wire_len: rec.wire_len,
                dir: LinkDir::Unknown,
                source_id: rec.iface as u8,
            },
            &mut out,
        );
    }
    alerts(out.strings.iter().map(|s| (s.kind, s.text.as_str())))
}

fn alerts<'a>(strings: impl Iterator<Item = (StrKind, &'a str)>) -> Vec<String> {
    strings
        .filter(|s| s.0 == StrKind::Anomaly)
        .filter_map(|s| watch::decode(s.1))
        .filter(|n| n.new && NEW.contains(&n.det))
        .map(|n| {
            let f: Vec<String> = n
                .fields
                .iter()
                .map(|(k, _)| n.field(k).unwrap_or_default())
                .collect();
            format!("{}: {}", n.det.key(), f.join(" "))
        })
        .collect()
}

/// The generated FTP session in these files really logs in as a user (not
/// anonymous) without encryption: a true alert, not a false one.
#[test]
fn existing_captures_have_no_false_positive() {
    for name in ["office.pcap", "two-ifaces.pcapng", "cooked-sll2.pcap"] {
        let got = capture(name);
        println!("{name}: {got:?}");
        for a in &got {
            assert!(a.starts_with("cleartext-login: FTP"), "{name}: {a}");
        }
    }
}

#[test]
fn the_home_demo_stays_calm() {
    let (mut demo, mut feed) = SyncDemo::open(&DemoOptions {
        profile: DemoProfile::Home,
        ..Default::default()
    });
    let mut got = Vec::new();
    for t in 1..=6000u64 {
        demo.advance_to(t * 100_000_000);
        feed.drain_events(usize::MAX, |_| {});
        while let Some(s) = feed.pop_string() {
            got.extend(alerts([(s.kind, s.text.as_str())].into_iter()));
        }
        while feed.pop_flow().is_some() {}
        while feed.pop_dns().is_some() {}
        while feed.pop_payload().is_some() {}
    }
    assert!(got.is_empty(), "{got:?}");
}

/// `bitfrost watch --replay` reads as fast as it can: with `wait` a reader
/// that comes late still gets every alert (without it the string ring
/// overflows and drops them).
#[test]
fn a_fast_replay_waits_for_its_reader() {
    use bitfrost_probe::replay::{ReplayOptions, spawn_replay};
    let p = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../tests/pcap/dns-tunnel.pcap");
    let mut feed = spawn_replay(
        &p,
        ReplayOptions {
            speed: 1e6,
            wait: true,
            ..Default::default()
        },
    )
    .unwrap();
    std::thread::sleep(std::time::Duration::from_secs(1));
    assert!(!feed.finished(), "it fits the ring: the test shows nothing");
    let mut got = Vec::new();
    loop {
        let done = feed.finished();
        while let Some(s) = feed.pop_string() {
            got.extend(alerts([(s.kind, s.text.as_str())].into_iter()));
        }
        if done {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    assert_eq!(got.len(), 5, "{got:?}");
}
