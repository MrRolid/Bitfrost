//! Settings → Detectors: a detector goes off and on while the source runs.
//! (Its own test program: the switches are process-wide.)

use bitfrost_core::parse::{self, linktype};
use bitfrost_core::watch::{self, Detector, Watch, WatchConfig, switches};
use bitfrost_core::watchgen;

fn alerts(w: &mut Watch, case: &watchgen::LoginCase, t0: u64) -> usize {
    for (t, f) in &case.frames {
        let p = parse::parse(linktype::ETHERNET, f, f.len() as u32).unwrap();
        w.check(&p, t0 + t);
    }
    w.drain_notes()
        .filter(|n| {
            watch::decode(&n.text).is_some_and(|v| v.new && v.det == Detector::CleartextLogin)
        })
        .count()
}

#[test]
fn a_detector_goes_off_and_on_while_running() {
    let cases = watchgen::logins("demo-user", "not-a-real-password");
    let mut hit = cases.iter().filter(|c| c.want.is_some());
    let mut w = Watch::new(WatchConfig::default());
    let s = 1_000_000_000;
    assert_eq!(alerts(&mut w, hit.next().unwrap(), 0), 1);
    switches::set_off(&[Detector::CleartextLogin]);
    assert_eq!(alerts(&mut w, hit.next().unwrap(), 100 * s), 0);
    switches::set_off(&[Detector::DnsTunnel]);
    assert_eq!(alerts(&mut w, hit.next().unwrap(), 200 * s), 1);
    switches::set_off(&[]);
}
