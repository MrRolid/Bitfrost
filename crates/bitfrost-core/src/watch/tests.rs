//! Detector tests: for every detector a positive fixture and the benign
//! look-alikes it must stay quiet on.

use super::*;
use crate::markup::plain;
use crate::parse::{self, linktype};
use crate::pktgen::{self, Eth, Ip, Proto};

const MS: u64 = 1_000_000;

const ROUTER: [u8; 6] = [0x50, 0xc7, 0xbf, 0x5e, 0x10, 0x01];
const NAS: [u8; 6] = [0x00, 0x11, 0x32, 0x8c, 0x4e, 0x20];
const LAPTOP: [u8; 6] = [0x00, 0x1b, 0x21, 0x3a, 0x6c, 0x70];
const CAM: [u8; 6] = [0x3c, 0x22, 0xfb, 0x11, 0x22, 0x33];
const TRAVEL: [u8; 6] = [0x94, 0x83, 0xc4, 0x01, 0x02, 0x03];
const GW: [u8; 4] = [192, 168, 1, 1];

fn lan(last: u8) -> [u8; 4] {
    [192, 168, 1, last]
}

fn ll6(last: u8) -> [u8; 16] {
    let mut a = [0u8; 16];
    a[0] = 0xfe;
    a[1] = 0x80;
    a[15] = last;
    a
}

/// Short learning window for the tests.
fn cfg() -> WatchConfig {
    WatchConfig {
        learn_ns: 10 * S,
        ..WatchConfig::default()
    }
}

struct T {
    w: Watch,
    notes: Vec<Note>,
    marked: u64,
}

impl T {
    fn new(c: WatchConfig) -> T {
        T {
            w: Watch::new(c),
            notes: Vec::new(),
            marked: 0,
        }
    }

    fn feed(&mut self, f: &[u8], ts: u64) -> bool {
        let p = parse::parse(linktype::ETHERNET, f, f.len() as u32).unwrap();
        let v = self.w.check(&p, ts);
        for n in self.w.drain_notes() {
            check_ids(&n);
            self.notes.push(n);
        }
        self.marked += v.mark as u64;
        v.mark
    }

    /// New occurrences (not updates).
    fn new_notes(&self) -> Vec<&Note> {
        self.notes.iter().filter(|n| n.new).collect()
    }

    fn of(&self, d: Detector) -> Vec<NoteView<'_>> {
        self.notes
            .iter()
            .filter(|n| n.det == d && n.new)
            .map(|n| decode(&n.text).expect("note decodes"))
            .collect()
    }

    fn quiet(&self) {
        let n: Vec<String> = self.new_notes().iter().map(|n| plain(&n.text)).collect();
        assert!(n.is_empty(), "unexpected anomalies: {n:?}");
        assert_eq!(self.marked, 0, "packets marked");
    }
}

fn udp(
    src_mac: [u8; 6],
    dst_mac: [u8; 6],
    src: [u8; 4],
    dst: [u8; 4],
    sp: u16,
    dp: u16,
    pl: &[u8],
) -> Vec<u8> {
    pktgen::frame(
        &Eth::new(src_mac, dst_mac),
        Ip::v4(src, dst),
        Proto::Udp {
            sport: sp,
            dport: dp,
        },
        pl,
    )
}

fn tcp(src_mac: [u8; 6], src: [u8; 4], dst: [u8; 4], sp: u16, dp: u16, flags: u8) -> Vec<u8> {
    pktgen::frame(
        &Eth::new(src_mac, ROUTER),
        Ip::v4(src, dst),
        Proto::Tcp {
            sport: sp,
            dport: dp,
            flags,
            seq: 1,
            ack: 0,
        },
        b"",
    )
}

/// The router brings in traffic from a public address (gateway learning)
/// and keeps its MAC active.
fn router_traffic(t: &mut T, ts: u64) {
    let f = pktgen::frame(
        &Eth::new(ROUTER, NAS),
        Ip::v4([203, 0, 113, 7], lan(40)),
        Proto::Udp {
            sport: 443,
            dport: 50_000,
        },
        b"x",
    );
    t.feed(&f, ts);
}

fn home(t: &mut T) {
    // Learning: the router answers, the NAS and the laptop are known.
    for k in 0..25u64 {
        router_traffic(t, k * 100 * MS);
    }
    t.feed(&pktgen::arp_request(ROUTER, GW, lan(40)), 3 * S);
    t.feed(&pktgen::arp_reply(NAS, lan(40), ROUTER, GW), 3 * S + MS);
    t.feed(&pktgen::arp_request(LAPTOP, lan(70), GW), 4 * S);
    t.feed(&pktgen::arp_request(CAM, lan(66), GW), 4 * S);
}

/// Every id a note uses is a listed one (the viewer translates them).
fn check_ids(n: &Note) {
    let v = decode(&n.text).expect("decodes");
    assert!(RULES.contains(&v.rule), "rule {}", v.rule);
    for (k, val) in &v.fields {
        assert!(FIELD_IDS.contains(k), "field {k}");
        for p in crate::markup::pieces(val) {
            if let crate::markup::Piece::Span(crate::markup::SpanKind::Word, w) = p {
                assert!(WORDS.contains(&w), "word {w}");
            }
        }
    }
    for p in crate::markup::pieces(v.summary) {
        if let crate::markup::Piece::Span(crate::markup::SpanKind::Word, w) = p {
            assert!(WORDS.contains(&w), "word {w}");
        }
    }
}

// ---------------------------------------------------------------- notes

#[test]
fn notes_round_trip_and_display_only_the_summary() {
    let mut t = T::new(cfg());
    home(&mut t);
    for k in 0..3u64 {
        t.feed(
            &pktgen::arp_reply(LAPTOP, GW, NAS, lan(40)),
            20 * S + k * 2 * S,
        );
    }
    let n: Vec<Note> = t.new_notes().into_iter().cloned().collect();
    assert_eq!(n.len(), 1);
    assert_eq!(peek(&n[0].text), Some((Severity::Alert, true)));
    let v = decode(&n[0].text).unwrap();
    assert_eq!(v.det, Detector::ArpSpoof);
    assert_eq!(v.rule, "arp-gateway");
    assert_eq!((v.occurrences, v.packets), (1, 1));
    assert_eq!(v.first_ns, 20 * S);
    let p = plain(&n[0].text);
    assert!(p.starts_with("arp-spoof 192.168.1.1"), "{p}");
    assert!(!p.contains("v1|"), "trailer leaked: {p}");
    let keys: Vec<&str> = v.fields.iter().map(|f| f.0).collect();
    assert!(
        keys.contains(&"claimed-ip") && keys.contains(&"owner-mac"),
        "{keys:?}"
    );
    // MACs carry their vendor; the values are marked up (privacy, promo).
    let owner = v.fields.iter().find(|f| f.0 == "owner-mac").unwrap().1;
    assert!(owner.contains("(TP-Link)"), "{owner}");
    assert!(owner.starts_with('\u{1}'), "{owner}");
    // Repeats aggregate: an update with the packet count, not a new line.
    t.w.flush(40 * S);
    t.notes.extend(t.w.drain_notes());
    let u = t.notes.iter().rev().find(|n| !n.new).expect("update");
    let u = decode(&u.text).unwrap();
    assert_eq!((u.id, u.occurrences, u.packets), (v.id, 1, 3));
    assert_eq!(u.last_ns, 24 * S);
}

#[test]
fn disabled_detectors_stay_silent() {
    let mut c = cfg();
    c.disabled = vec![Detector::ArpSpoof];
    let mut t = T::new(c);
    home(&mut t);
    t.feed(&pktgen::arp_reply(LAPTOP, GW, NAS, lan(40)), 20 * S);
    t.quiet();
    assert_eq!(Detector::from_key("rogue_dhcp"), Some(Detector::RogueDhcp));
}

// ---------------------------------------------------------------- port scan

fn syn(src_mac: [u8; 6], src: [u8; 4], dst: [u8; 4], dport: u16) -> Vec<u8> {
    tcp(src_mac, src, dst, 50_000, dport, tcpflag::SYN)
}

#[test]
fn many_ports_from_one_source_is_a_scan_once() {
    let mut t = T::new(WatchConfig::default());
    let mut marked = 0;
    for port in 1..=60u16 {
        let m = t.feed(&syn(CAM, lan(66), lan(40), port), port as u64 * 50 * MS);
        marked += m as u32;
        if port < SCAN_PORTS as u16 {
            assert!(!m, "port {port}");
        }
    }
    assert_eq!(t.of(Detector::PortScan).len(), 1);
    assert_eq!(marked, 60 - SCAN_PORTS as u32 + 1);
    // After a pause longer than the hold, the scan is a new occurrence of
    // the same incident (one line with a counter).
    for port in 100..140u16 {
        t.feed(
            &syn(CAM, lan(66), lan(40), port),
            40 * S + port as u64 * 10 * MS,
        );
    }
    let v = t.of(Detector::PortScan);
    assert_eq!(v.len(), 2);
    assert_eq!((v[1].id, v[1].occurrences), (v[0].id, 2));
    assert_eq!(v[0].sev, Severity::Warn);
}

#[test]
fn many_connections_to_one_port_and_slow_ports_are_not_a_scan() {
    let mut t = T::new(WatchConfig::default());
    for i in 0..200u64 {
        t.feed(
            &syn(LAPTOP, lan(70), [203, 0, 113, (i % 200) as u8], 443),
            i * 10 * MS,
        );
    }
    for port in 1..100u16 {
        t.feed(
            &syn(LAPTOP, lan(70), GW, port),
            10 * S + port as u64 * 2 * S,
        );
    }
    t.quiet();
}

// ---------------------------------------------------------------- new device

#[test]
fn new_device_only_after_learning_and_with_two_frames() {
    let mut t = T::new(WatchConfig {
        known_macs: vec![[0x00, 0x0e, 0x58, 9, 9, 9]],
        ..WatchConfig::default()
    });
    let arp = pktgen::arp_request(NAS, lan(40), GW);
    t.feed(&arp, 0);
    // First seen during learning: known.
    let late = [0x00, 0x17, 0x88, 1, 2, 3];
    t.feed(&pktgen::arp_request(late, lan(53), GW), 100 * S);
    t.feed(&arp, 300 * S);
    // Listed in the config: known.
    let listed = [0x00, 0x0e, 0x58, 9, 9, 9];
    t.feed(&pktgen::arp_request(listed, lan(52), GW), 300 * S);
    t.feed(&pktgen::arp_request(listed, lan(52), GW), 301 * S);
    // A lone frame from an address is not a device.
    let lone = [0x00, 0x14, 0x22, 7, 7, 7];
    t.feed(&pktgen::arp_request(lone, lan(90), GW), 305 * S);
    t.quiet();
    // A new device: reported at its second frame, with vendor and address.
    let guest = [0x5a, 0x10, 0x20, 0x30, 0x40, 0x50];
    let arp3 = pktgen::arp_request(guest, lan(120), GW);
    assert!(!t.feed(&arp3, 400 * S));
    assert!(t.feed(&arp3, 400 * S + 20 * MS));
    let v = t.of(Detector::NewDevice);
    assert_eq!(v.len(), 1);
    let p = plain(v[0].summary);
    assert!(
        p.contains("randomized-mac") && p.contains("192.168.1.120"),
        "{p}"
    );
    assert_eq!((v[0].first_ns, v[0].packets), (400 * S, 1));
    assert!(!t.feed(&arp3, 401 * S));
    assert_eq!(t.of(Detector::NewDevice).len(), 1);
}

// ---------------------------------------------------------------- ARP

/// A quiet device (a Raspberry Pi that only announces itself over mDNS
/// now and then): known once seen, across silence and across runs.
#[test]
fn known_device_silent_then_talking_and_remembered_across_runs() {
    let pi = [0x02, 0x42, 0xac, 0x11, 0x00, 0x07];
    let guest = [0x5a, 0x10, 0x20, 0x30, 0x40, 0x50];
    let t0 = 1_800_000_000 * S; // live capture stamps Unix time
    // Run 1: the device talks during learning, is silent for 10 minutes,
    // then talks again: nothing.
    let mut t = T::new(cfg());
    t.feed(&pktgen::arp_request(NAS, lan(40), GW), t0);
    t.feed(&mdns_announce(pi, lan(77), "sensor.local", lan(77)), t0 + S);
    for k in 0..3 {
        let ts = t0 + 601 * S + k * S;
        t.feed(&mdns_announce(pi, lan(77), "sensor.local", lan(77)), ts);
        t.feed(&pktgen::arp_request(pi, lan(77), GW), ts);
    }
    t.quiet();
    // Its record for the state file: first / last seen and its name.
    let seen = t.w.seen_devices();
    let d = seen.iter().find(|d| d.mac == pi).expect("pi recorded");
    assert_eq!((d.first_ns, d.last_ns), (t0 + S, t0 + 603 * S));
    assert_eq!(d.names, vec!["sensor.local"]);
    let mut store = known::KnownDevices::default();
    for d in &seen {
        store.merge(d);
    }
    let text = store.format("eth0");

    // Run 2 with the state file: the device is silent through the whole
    // learning window and only talks 10 minutes later: still nothing.
    let store = known::KnownDevices::parse(&text);
    let mut t = T::new(WatchConfig {
        remembered: store.macs().collect(),
        ..cfg()
    });
    let t1 = t0 + 86_400 * S;
    t.feed(&pktgen::arp_request(NAS, lan(40), GW), t1);
    for k in 0..3 {
        let ts = t1 + 600 * S + k * S;
        t.feed(&mdns_announce(pi, lan(77), "sensor.local", lan(77)), ts);
        t.feed(&pktgen::arp_request(pi, lan(77), GW), ts);
    }
    t.quiet();
    // The same run without the state file reports it (the original false
    // positive), and a device never seen before is still new.
    t.feed(&pktgen::arp_request(guest, lan(120), GW), t1 + 700 * S);
    assert!(t.feed(&pktgen::arp_request(guest, lan(120), GW), t1 + 701 * S));
    assert_eq!(t.of(Detector::NewDevice).len(), 1);
    let mut t = T::new(cfg());
    t.feed(&pktgen::arp_request(NAS, lan(40), GW), t1);
    t.feed(&pktgen::arp_request(pi, lan(77), GW), t1 + 600 * S);
    assert!(t.feed(&pktgen::arp_request(pi, lan(77), GW), t1 + 601 * S));
    // Remembered devices that stay silent are not part of this run's record.
    let t2 = T::new(WatchConfig {
        remembered: vec![pi],
        ..cfg()
    });
    assert!(t2.w.seen_devices().is_empty());
}

#[test]
fn arp_gateway_redirect_is_an_alert() {
    let mut t = T::new(cfg());
    home(&mut t);
    // The compromised laptop tells the NAS that it is the gateway.
    for k in 0..10u64 {
        router_traffic(&mut t, 20 * S + k * S);
        assert!(t.feed(
            &pktgen::arp_reply(LAPTOP, GW, NAS, lan(40)),
            20 * S + k * S + MS
        ));
    }
    let v = t.of(Detector::ArpSpoof);
    assert_eq!(v.len(), 1, "one incident for the repeats");
    assert_eq!((v[0].sev, v[0].rule), (Severity::Alert, "arp-gateway"));
    let msg = v[0].fields.iter().find(|f| f.0 == "arp-message").unwrap().1;
    assert_eq!(plain(msg), "arp-unsolicited-reply");
    assert_eq!(t.marked, 10);
    // The binding is not taken over: the real router still owns it.
    router_traffic(&mut t, 31 * S);
    t.feed(&pktgen::arp_request(ROUTER, GW, lan(40)), 31 * S);
    assert_eq!(t.of(Detector::ArpSpoof).len(), 1);
}

#[test]
fn two_macs_for_one_ip_is_a_warning() {
    let mut t = T::new(cfg());
    home(&mut t);
    // The NAS is active; the camera claims its address.
    t.feed(&pktgen::arp_request(NAS, lan(40), GW), 20 * S);
    t.feed(&pktgen::arp_request(ROUTER, GW, lan(40)), 21 * S);
    t.feed(&pktgen::arp_reply(NAS, lan(40), ROUTER, GW), 21 * S + MS);
    t.feed(
        &pktgen::arp_reply(CAM, lan(40), ROUTER, GW),
        21 * S + 2 * MS,
    );
    let v = t.of(Detector::ArpSpoof);
    assert_eq!(v.len(), 1);
    assert_eq!((v[0].sev, v[0].rule), (Severity::Warn, "arp-conflict"));
    let msg = v[0].fields.iter().find(|f| f.0 == "arp-message").unwrap().1;
    assert_eq!(plain(msg), "arp-reply", "answered a real question");
}

#[test]
fn arp_benign_look_alikes() {
    let mut t = T::new(cfg());
    home(&mut t);
    let ts = 20 * S;
    // Boot gratuitous ARP of a known device (same MAC): nothing.
    t.feed(&pktgen::arp_request(NAS, lan(40), lan(40)), ts);
    // ARP probe (sender 0.0.0.0) for a taken address: claims nothing.
    t.feed(&pktgen::arp_request(CAM, [0; 4], lan(40)), ts);
    // A DHCP lease handed to a new device after the old one went quiet.
    let old = [0x00, 0x14, 0x22, 1, 1, 1];
    let new = [0x00, 0x14, 0x22, 2, 2, 2];
    t.feed(&pktgen::arp_request(old, lan(80), GW), ts);
    t.feed(&pktgen::arp_request(new, lan(80), lan(80)), ts + 400 * S);
    t.feed(&pktgen::arp_request(new, lan(80), lan(80)), ts + 401 * S);
    // A lease that moved: the old device took another address first.
    let a = [0x00, 0x14, 0x22, 3, 3, 3];
    let b = [0x00, 0x14, 0x22, 4, 4, 4];
    let t0 = ts + 500 * S;
    t.feed(&pktgen::arp_request(a, lan(81), GW), t0);
    t.feed(&pktgen::arp_request(a, lan(82), lan(82)), t0 + S);
    t.feed(&pktgen::arp_request(b, lan(81), lan(81)), t0 + 2 * S);
    t.feed(&pktgen::arp_request(b, lan(81), lan(81)), t0 + 3 * S);
    // VRRP / CARP failover: the virtual MAC and a member's physical MAC.
    let vrrp = [0x00, 0x00, 0x5e, 0x00, 0x01, 0x07];
    let phys = [0x00, 0x1b, 0x21, 9, 9, 9];
    let t1 = t0 + 10 * S;
    for k in 0..4u64 {
        let (m, d) = if k % 2 == 0 {
            (vrrp, phys)
        } else {
            (phys, vrrp)
        };
        t.feed(
            &pktgen::arp_reply(m, lan(254), [0xff; 6], lan(254)),
            t1 + k * S,
        );
        t.feed(
            &pktgen::arp_reply(d, lan(253), [0xff; 6], lan(253)),
            t1 + k * S,
        );
    }
    // HSRP too.
    let hsrp = [0x00, 0x00, 0x0c, 0x07, 0xac, 0x01];
    t.feed(
        &pktgen::arp_reply(hsrp, lan(252), [0xff; 6], lan(252)),
        t1 + 5 * S,
    );
    t.feed(
        &pktgen::arp_reply(phys, lan(252), [0xff; 6], lan(252)),
        t1 + 6 * S,
    );
    let news: Vec<_> = t
        .new_notes()
        .into_iter()
        .filter(|n| n.det != Detector::NewDevice)
        .map(|n| plain(&n.text))
        .collect();
    assert!(news.is_empty(), "{news:?}");
    assert!(virtual_router_mac(&[0x00, 0x00, 0x0c, 0x9f, 0xf0, 0x01]));
    assert!(!virtual_router_mac(&ROUTER));
}

// ---------------------------------------------------------------- DHCP

fn ack(
    server_mac: [u8; 6],
    server: [u8; 4],
    router: [u8; 4],
    dns: [u8; 4],
    client: [u8; 6],
    ip: [u8; 4],
) -> Vec<u8> {
    let d = pktgen::dhcp_v4_server(5, client, ip, server, router, dns);
    udp(server_mac, client, server, ip, 67, 68, &d)
}

#[test]
fn rogue_dhcp_server_is_an_alert() {
    let mut t = T::new(cfg());
    t.feed(&ack(ROUTER, GW, GW, GW, NAS, lan(40)), S);
    // A guest's travel router answers a DISCOVER with itself as gateway.
    let tr = [192, 168, 8, 1];
    let offer = pktgen::dhcp_v4_server(2, LAPTOP, [192, 168, 8, 100], tr, tr, tr);
    assert!(t.feed(
        &udp(TRAVEL, [0xff; 6], tr, [255; 4], 67, 68, &offer),
        30 * S
    ));
    assert!(t.feed(
        &udp(TRAVEL, [0xff; 6], tr, [255; 4], 67, 68, &offer),
        31 * S
    ));
    let v = t.of(Detector::RogueDhcp);
    assert_eq!(v.len(), 1);
    assert_eq!(
        (v[0].sev, v[0].rule),
        (Severity::Alert, "dhcp-rogue-server")
    );
    let get = |k: &str| v[0].fields.iter().find(|f| f.0 == k).map(|f| plain(f.1));
    assert_eq!(get("router-option").as_deref(), Some("192.168.8.1"));
    assert_eq!(get("trusted-server").as_deref(), Some("192.168.1.1"));
    assert_eq!(
        get("server-mac").as_deref(),
        Some("94:83:c4:01:02:03 (GL.iNet)")
    );
}

#[test]
fn trusted_server_handing_out_another_router_is_an_alert() {
    let mut t = T::new(cfg());
    t.feed(&ack(ROUTER, GW, GW, GW, NAS, lan(40)), S);
    // Later the same server (or someone using its address) changes DNS.
    t.feed(
        &ack(ROUTER, GW, GW, [192, 168, 1, 66], LAPTOP, lan(70)),
        60 * S,
    );
    let v = t.of(Detector::RogueDhcp);
    assert_eq!(v.len(), 1);
    assert_eq!(v[0].rule, "dhcp-options-changed");
    // The changed DNS server is not learned as a resolver.
    assert!(
        !t.w.resolvers
            .iter()
            .flatten()
            .any(|r| r.0[..4] == [192, 168, 1, 66])
    );
}

#[test]
fn dhcp_renewals_and_configured_servers_are_fine() {
    let mut c = cfg();
    c.dhcp_servers = vec![GW, [192, 168, 1, 2]];
    let mut t = T::new(c);
    for k in 0..20u64 {
        t.feed(&ack(ROUTER, GW, GW, GW, NAS, lan(40)), k * 30 * S);
        // The failover partner from the config.
        t.feed(
            &ack(NAS, [192, 168, 1, 2], GW, GW, LAPTOP, lan(70)),
            k * 30 * S + S,
        );
        // Client messages are not server messages.
        let req = pktgen::dhcp_v4(3, LAPTOP, Some("laptop"), None, [0; 4]);
        t.feed(
            &udp(LAPTOP, [0xff; 6], [0; 4], [255; 4], 68, 67, &req),
            k * 30 * S + 2 * S,
        );
    }
    t.quiet();
    // Without options the source address is the server (the home router).
    let mut t = T::new(cfg());
    let plain_ack = pktgen::dhcp_v4(5, NAS, None, None, lan(40));
    for k in 0..5u64 {
        t.feed(
            &udp(ROUTER, NAS, GW, lan(40), 67, 68, &plain_ack),
            k * 60 * S,
        );
    }
    t.quiet();
}

// ---------------------------------------------------------------- RA

fn pf(b: u8) -> [u8; 16] {
    let mut a = [0u8; 16];
    a[..4].copy_from_slice(&[0x20, 0x01, 0x0d, 0xb8]);
    a[7] = b;
    a
}

#[test]
fn rogue_router_advertisements() {
    let mut t = T::new(cfg());
    let rdnss = ll6(1);
    // Learning: the home router announces its prefix and DNS.
    for k in 0..3u64 {
        t.feed(
            &pktgen::router_adv(ROUTER, ll6(1), 1800, Some(pf(1)), Some(rdnss)),
            k * 3 * S,
        );
    }
    // Periodic advertisements and a clean shutdown (lifetime 0): fine.
    t.feed(
        &pktgen::router_adv(ROUTER, ll6(1), 1800, Some(pf(1)), Some(rdnss)),
        60 * S,
    );
    t.feed(
        &pktgen::router_adv(ROUTER, ll6(1), 0, Some(pf(1)), None),
        70 * S,
    );
    // An unknown source with lifetime 0 and nothing else changes nothing.
    t.feed(&pktgen::router_adv(CAM, ll6(66), 0, None, None), 71 * S);
    t.quiet();
    // A new router.
    t.feed(
        &pktgen::router_adv(CAM, ll6(66), 1800, Some(pf(66)), None),
        80 * S,
    );
    // The real router's address from another MAC, lifetime 0 (kills the
    // default route).
    t.feed(&pktgen::router_adv(LAPTOP, ll6(1), 0, None, None), 81 * S);
    // Lifetime 0 but a DNS server: configures without being a router.
    t.feed(
        &pktgen::router_adv(NAS, ll6(40), 0, None, Some(ll6(40))),
        82 * S,
    );
    // The trusted router with another prefix.
    t.feed(
        &pktgen::router_adv(ROUTER, ll6(1), 1800, Some(pf(9)), Some(rdnss)),
        83 * S,
    );
    let rules: Vec<(Severity, &str)> = t
        .of(Detector::RogueRa)
        .iter()
        .map(|v| (v.sev, v.rule))
        .collect();
    assert_eq!(
        rules,
        [
            (Severity::Alert, "ra-rogue-router"),
            (Severity::Alert, "ra-spoofed"),
            (Severity::Alert, "ra-lifetime-zero"),
            (Severity::Warn, "ra-prefix-changed"),
        ]
    );
    let v = &t.of(Detector::RogueRa)[0];
    let pfx = v.fields.iter().find(|f| f.0 == "prefix").unwrap().1;
    assert_eq!(plain(pfx), "2001:db8:0:42::");
}

// ---------------------------------------------------------------- names

fn mdns_announce(mac: [u8; 6], ip: [u8; 4], host: &str, addr: [u8; 4]) -> Vec<u8> {
    let a = pktgen::mdns_announce("Box", "_smb._tcp.local", host, addr);
    udp(
        mac,
        [0x01, 0, 0x5e, 0, 0, 0xfb],
        ip,
        [224, 0, 0, 251],
        5353,
        5353,
        &a,
    )
}

fn dhcp_hostname(mac: [u8; 6], ip: [u8; 4], name: &str) -> Vec<u8> {
    let req = pktgen::dhcp_v4(3, mac, Some(name), None, [0; 4]);
    udp(mac, ROUTER, ip, GW, 68, 67, &req)
}

fn llmnr_answer(mac: [u8; 6], ip: [u8; 4], to_mac: [u8; 6], to: [u8; 4], name: &str) -> Vec<u8> {
    let a = pktgen::llmnr_response(0x4242, name, ip);
    udp(mac, to_mac, ip, to, 5355, 54_000, &a)
}

#[test]
fn llmnr_answer_for_a_name_the_responder_does_not_own() {
    let mut t = T::new(cfg());
    t.feed(&dhcp_hostname(CAM, lan(66), "garage-cam"), S);
    t.feed(&dhcp_hostname(LAPTOP, lan(70), "DESKTOP-7Q2"), S);
    // The laptop asks for a mistyped share; the camera answers it.
    let q = pktgen::llmnr_query(0x4242, "nass");
    t.feed(
        &udp(
            LAPTOP,
            [0x01, 0, 0x5e, 0, 0, 0xfc],
            lan(70),
            [224, 0, 0, 252],
            54_000,
            5355,
            &q,
        ),
        30 * S,
    );
    assert!(t.feed(
        &llmnr_answer(CAM, lan(66), LAPTOP, lan(70), "nass"),
        30 * S + MS
    ));
    assert!(t.feed(&llmnr_answer(CAM, lan(66), LAPTOP, lan(70), "wpad"), 32 * S));
    let v = t.of(Detector::LlmnrPoison);
    assert_eq!(v.len(), 1);
    assert_eq!((v[0].sev, v[0].rule), (Severity::Alert, "name-not-own"));
    let own = v[0].fields.iter().find(|f| f.0 == "own-name").unwrap().1;
    assert_eq!(plain(own), "garage-cam");
    // The second name joins the evidence of the same incident.
    t.w.flush(40 * S);
    t.notes.extend(t.w.drain_notes());
    let u = t.notes.iter().rev().find(|n| !n.new).unwrap();
    let names: Vec<String> = decode(&u.text)
        .unwrap()
        .fields
        .iter()
        .filter(|f| f.0 == "name")
        .map(|f| plain(f.1))
        .collect();
    assert_eq!(names, ["nass", "wpad"]);
}

#[test]
fn answering_many_names_and_names_of_others() {
    // No own name known: three names in a minute.
    let mut t = T::new(cfg());
    for (k, n) in ["files", "wpad", "printer2"].iter().enumerate() {
        t.feed(
            &llmnr_answer(CAM, lan(66), LAPTOP, lan(70), n),
            30 * S + k as u64 * S,
        );
    }
    let v = t.of(Detector::LlmnrPoison);
    assert_eq!(v.len(), 1);
    assert_eq!(v[0].rule, "names-many");
    // NBNS: the NAS registered its name; the camera answers for it.
    let mut t = T::new(cfg());
    let reg = pktgen::nbns_register("NAS", 0x20, lan(40));
    t.feed(
        &udp(NAS, [0xff; 6], lan(40), [192, 168, 1, 255], 137, 137, &reg),
        S,
    );
    let r = pktgen::nbns_response(0x1234, "NAS", 0x20, lan(66));
    assert!(t.feed(&udp(CAM, LAPTOP, lan(66), lan(70), 137, 137, &r), 30 * S));
    let v = t.of(Detector::LlmnrPoison);
    assert_eq!((v.len(), v[0].rule), (1, "name-owned-by-other"));
    let owner = v[0].fields.iter().find(|f| f.0 == "name-owner").unwrap().1;
    assert_eq!(plain(owner), "192.168.1.40");
    // mDNS: announcing the NAS's host name with its own address (warn).
    let mut t = T::new(cfg());
    t.feed(&mdns_announce(NAS, lan(40), "nas.local", lan(40)), S);
    assert!(t.feed(&mdns_announce(CAM, lan(66), "nas.local", lan(66)), 30 * S));
    let v = t.of(Detector::LlmnrPoison);
    assert_eq!((v.len(), v[0].sev), (1, Severity::Warn));
}

#[test]
fn normal_name_traffic_is_fine() {
    let mut t = T::new(cfg());
    home(&mut t);
    t.feed(&dhcp_hostname(NAS, lan(40), "nas"), S);
    for k in 0..30u64 {
        let ts = 20 * S + k * 10 * S;
        // Hosts announce their own names, again and again.
        t.feed(&mdns_announce(NAS, lan(40), "nas.local", lan(40)), ts);
        t.feed(
            &mdns_announce(CAM, lan(66), "garage-cam.local", lan(66)),
            ts,
        );
        // A host answers its own name over LLMNR and NBNS.
        t.feed(&llmnr_answer(NAS, lan(40), LAPTOP, lan(70), "NAS"), ts + MS);
        let r = pktgen::nbns_response(1, "NAS", 0x20, lan(40));
        t.feed(
            &udp(NAS, LAPTOP, lan(40), lan(70), 137, 137, &r),
            ts + 2 * MS,
        );
        // A sleep proxy answers for the NAS with the NAS's address.
        let a = pktgen::mdns_announce("Box", "_smb._tcp.local", "nas.local", lan(40));
        t.feed(
            &udp(
                ROUTER,
                [0x01, 0, 0x5e, 0, 0, 0xfb],
                GW,
                [224, 0, 0, 251],
                5353,
                5353,
                &a,
            ),
            ts + 3 * MS,
        );
    }
    // The NAS gets a new address from DHCP: same device, same names.
    t.feed(&mdns_announce(NAS, lan(41), "nas.local", lan(41)), 400 * S);
    t.feed(&llmnr_answer(NAS, lan(41), LAPTOP, lan(70), "nas"), 401 * S);
    t.quiet();
}

// ---------------------------------------------------------------- floods

#[test]
fn mac_flood_is_one_alert_and_no_new_devices() {
    let mut t = T::new(cfg());
    home(&mut t);
    let mut ts = 30 * S;
    for i in 0..2000u32 {
        let m = [0x02, 0xaa, (i >> 16) as u8, (i >> 8) as u8, i as u8, 0x01];
        let f = udp(m, [0xff; 6], [0; 4], [255; 4], 68, 67, b"");
        t.feed(&f, ts);
        ts += 500_000;
    }
    let v = t.of(Detector::MacFlood);
    assert_eq!(v.len(), 1);
    assert_eq!(v[0].sev, Severity::Alert);
    assert!(t.of(Detector::NewDevice).is_empty());
    // The flood did not fill the device table.
    assert!(t.w.mac_count < 100, "{}", t.w.mac_count);
    assert!(t.marked > 1500, "{}", t.marked);
}

#[test]
fn devices_joining_now_and_then_and_warmup_are_not_a_flood() {
    let mut t = T::new(cfg());
    // Every address is new in the first seconds of a capture.
    for i in 0..300u32 {
        let m = [0x00, 0x14, 0x22, 0, (i >> 8) as u8, i as u8];
        t.feed(
            &udp(m, [0xff; 6], [0; 4], [255; 4], 68, 67, b""),
            i as u64 * 10 * MS,
        );
    }
    // Later a device every few seconds (each twice: a device).
    for i in 0..20u32 {
        let m = [0x00, 0x14, 0x22, 1, 0, i as u8];
        let ts = 60 * S + i as u64 * 3 * S;
        t.feed(&udp(m, [0xff; 6], [0; 4], [255; 4], 68, 67, b""), ts);
        t.feed(
            &udp(m, [0xff; 6], [0; 4], [255; 4], 68, 67, b""),
            ts + 5 * MS,
        );
    }
    assert!(t.of(Detector::MacFlood).is_empty());
    assert_eq!(t.of(Detector::NewDevice).len(), 20);
}

#[test]
fn syn_flood_against_one_target() {
    let mut t = T::new(cfg());
    let mut ts = 20 * S;
    for i in 0..1500u32 {
        let src = [198, 51, 100, (i % 250) as u8];
        t.feed(
            &tcp(ROUTER, src, lan(40), 1024 + i as u16, 443, tcpflag::SYN),
            ts,
        );
        ts += 1_000_000;
    }
    let v = t.of(Detector::SynFlood);
    assert_eq!(v.len(), 1);
    assert_eq!(v[0].sev, Severity::Alert);
    let target = v[0].fields.iter().find(|f| f.0 == "target").unwrap().1;
    assert_eq!(plain(target), "192.168.1.40");
    assert!(t.of(Detector::RstStorm).is_empty());
}

#[test]
fn busy_server_with_completed_handshakes_is_not_a_flood() {
    let mut t = T::new(cfg());
    let mut ts = 20 * S;
    // 400 connections per second, every handshake completed.
    for i in 0..4000u32 {
        let src = [192, 168, 1, 100 + (i % 50) as u8];
        let sp = 20_000 + (i % 40_000) as u16;
        t.feed(&tcp(LAPTOP, src, lan(40), sp, 443, tcpflag::SYN), ts);
        t.feed(
            &tcp(LAPTOP, src, lan(40), sp, 443, tcpflag::ACK),
            ts + 300_000,
        );
        ts += 2_500_000;
    }
    t.quiet();
}

#[test]
fn rst_storm_and_normal_resets() {
    let mut t = T::new(cfg());
    // A few resets a second: normal.
    for i in 0..200u64 {
        t.feed(
            &tcp(ROUTER, [203, 0, 113, 5], lan(70), 443, 50_000, tcpflag::RST),
            20 * S + i * 200 * MS,
        );
    }
    t.quiet();
    let mut ts = 70 * S;
    for i in 0..1000u32 {
        let src = [203, 0, 113, (i % 200) as u8];
        t.feed(
            &tcp(
                ROUTER,
                src,
                lan(70),
                443,
                50_000 + i as u16,
                tcpflag::RST | tcpflag::ACK,
            ),
            ts,
        );
        ts += 1_000_000;
    }
    let v = t.of(Detector::RstStorm);
    assert_eq!(v.len(), 1);
    assert_eq!(v[0].sev, Severity::Warn);
}

// ---------------------------------------------------------------- DNS

fn dns_q(mac: [u8; 6], src: [u8; 4], resolver: [u8; 4], sp: u16) -> Vec<u8> {
    let q = pktgen::dns_query(sp, "updates.example.com", 1);
    udp(mac, ROUTER, src, resolver, sp, 53, &q)
}

#[test]
fn hardcoded_resolver_is_one_info_line_per_device() {
    let mut t = T::new(cfg());
    home(&mut t);
    // Everyone uses the router during learning.
    t.feed(&dns_q(NAS, lan(40), GW, 40_000), S);
    t.feed(&dns_q(LAPTOP, lan(70), GW, 40_001), 2 * S);
    // A media player with 8.8.8.8 hard-coded, a query every few seconds.
    for k in 0..100u64 {
        let m = t.feed(
            &dns_q(CAM, lan(66), [8, 8, 8, 8], 41_000 + k as u16),
            30 * S + k * 5 * S,
        );
        assert!(!m, "info never marks packets");
    }
    t.feed(&dns_q(CAM, lan(66), [8, 8, 4, 4], 42_000), 600 * S);
    let v = t.of(Detector::ForeignDns);
    assert_eq!(v.len(), 1, "grouped per device");
    assert_eq!((v[0].sev, v[0].rule), (Severity::Info, "foreign-dns"));
    assert!(t.new_notes().iter().all(|n| n.det == Detector::ForeignDns));
    // The second resolver joins the evidence.
    t.w.flush(700 * S);
    t.notes.extend(t.w.drain_notes());
    let u = decode(&t.notes.iter().rev().find(|n| !n.new).unwrap().text).unwrap();
    let rs: Vec<String> = u
        .fields
        .iter()
        .filter(|f| f.0 == "resolver")
        .map(|f| plain(f.1))
        .collect();
    assert_eq!(rs, ["8.8.8.8", "8.8.4.4"]);
    assert_eq!(u.packets, 101);
}

#[test]
fn configured_learned_and_announced_resolvers_are_fine() {
    let mut c = cfg();
    c.resolvers = vec![(ip16([8, 8, 8, 8]), false)];
    let mut t = T::new(c);
    home(&mut t);
    t.feed(&ack(ROUTER, GW, GW, [192, 168, 1, 53], NAS, lan(40)), S);
    for k in 0..50u64 {
        let ts = 30 * S + k * S;
        t.feed(&dns_q(CAM, lan(66), [8, 8, 8, 8], 41_000 + k as u16), ts);
        t.feed(
            &dns_q(NAS, lan(40), [192, 168, 1, 53], 42_000 + k as u16),
            ts,
        );
        // The resolver itself forwarding upstream.
        t.feed(
            &dns_q(NAS, [192, 168, 1, 53], [9, 9, 9, 9], 43_000 + k as u16),
            ts,
        );
        // mDNS and LLMNR are not DNS to a resolver.
        let q = pktgen::dns_query(0, "nas.local", 1);
        t.feed(
            &udp(
                CAM,
                [0x01, 0, 0x5e, 0, 0, 0xfb],
                lan(66),
                [224, 0, 0, 251],
                5353,
                5353,
                &q,
            ),
            ts,
        );
    }
    t.quiet();
}

// ---------------------------------------------------------------- memory

#[test]
fn tables_are_fixed() {
    let w = Watch::default();
    assert_eq!(w.incidents.len(), INCIDENTS);
    assert_eq!(w.macs.len(), MAC_SLOTS);
    assert!(w.notes.capacity() >= 16);
}

#[test]
fn a_fast_scan_is_a_scan_not_a_flood() {
    let mut t = T::new(cfg());
    let mut ts = 20 * S;
    for port in 1..3000u16 {
        t.feed(&syn(CAM, lan(66), lan(40), port), ts);
        ts += 500_000;
    }
    assert_eq!(t.of(Detector::PortScan).len(), 1);
    assert!(t.of(Detector::SynFlood).is_empty());
}

fn ret_cfg() -> WatchConfig {
    WatchConfig {
        ret: ReturnConfig {
            enabled: true,
            ..ReturnConfig::default()
        },
        ..cfg()
    }
}

#[test]
fn device_back_after_two_hours_is_a_notice_once() {
    let t0 = 1_800_000_000 * S;
    let mut t = T::new(ret_cfg());
    t.feed(&pktgen::arp_request(NAS, lan(40), GW), t0);
    t.feed(&pktgen::arp_request(LAPTOP, lan(50), GW), t0 + S);
    t.feed(&pktgen::arp_request(CAM, lan(60), GW), t0 + 2 * S);
    // The camera is back after 1 h 50 min: nothing.
    let cam_back = t0 + 2 * S + (110 * 60) * S;
    assert!(!t.feed(&pktgen::arp_request(CAM, lan(60), GW), cam_back));
    t.quiet();
    // The laptop is back after 2 h 5 min: one notice, nothing marked.
    let back = t0 + S + (125 * 60) * S;
    assert!(!t.feed(&pktgen::arp_request(LAPTOP, lan(50), GW), back));
    for k in 1..20 {
        t.feed(&pktgen::arp_request(LAPTOP, lan(50), GW), back + k * 30 * S);
    }
    let r = t.of(Detector::Return);
    assert_eq!(r.len(), 1, "{:?}", t.notes);
    assert_eq!(r[0].sev, Severity::Notice);
    assert_eq!(r[0].first_ns, back);
    assert_eq!(r[0].field("away").as_deref(), Some("2 h 5 min"));
    assert_eq!(r[0].field("ip").as_deref(), Some("192.168.1.50"));
    assert!(parse_mac(&r[0].field("device-mac").unwrap()) == Some(LAPTOP));
    assert!(crate::markup::has_word(r[0].summary, "back-after"));
    assert!(r[0].summary.contains("2 h 5 min"), "{}", r[0].summary);
    assert_eq!(r[0].culprit(), None, "a returning device is not a culprit");
    assert_eq!(t.marked, 0);
    assert_eq!(t.w.stats.count(Detector::Return), 1);
    assert_eq!(peek(&t.notes[0].text), Some((Severity::Notice, true)));
    // Gone again for 3 h: the second occurrence of the same incident.
    let again = back + 19 * 30 * S + 3 * 3600 * S;
    t.feed(&pktgen::arp_request(LAPTOP, lan(50), GW), again);
    let r = t.of(Detector::Return);
    assert_eq!(r.len(), 2);
    assert_eq!((r[1].id, r[1].occurrences), (r[0].id, 2));
    assert_eq!(r[1].field("away").as_deref(), Some("3 h 0 min"));
}

#[test]
fn return_is_on_by_default_and_follows_the_watch_list() {
    let t0 = 1_800_000_000 * S;
    let late = t0 + 3 * 3600 * S;
    // On by default; switched off it stays quiet.
    assert!(ReturnConfig::default().enabled);
    let mut t = T::new(WatchConfig {
        ret: ReturnConfig {
            enabled: false,
            ..ReturnConfig::default()
        },
        ..cfg()
    });
    t.feed(&pktgen::arp_request(LAPTOP, lan(50), GW), t0);
    t.feed(&pktgen::arp_request(LAPTOP, lan(50), GW), late);
    t.quiet();
    // Only the NAS is watched, by the name it announces.
    let mut t = T::new(WatchConfig {
        ret: ReturnConfig {
            enabled: true,
            watch_names: vec!["NAS".into()],
            ..ReturnConfig::default()
        },
        ..cfg()
    });
    t.feed(&mdns_announce(NAS, lan(40), "nas.local", lan(40)), t0);
    t.feed(&pktgen::arp_request(LAPTOP, lan(50), GW), t0);
    t.feed(&pktgen::arp_request(LAPTOP, lan(50), GW), late);
    t.feed(&pktgen::arp_request(NAS, lan(40), GW), late);
    let r = t.of(Detector::Return);
    assert_eq!(r.len(), 1, "{:?}", t.notes);
    assert_eq!(parse_mac(&r[0].field("device-mac").unwrap()), Some(NAS));
    assert_eq!(r[0].field("name").as_deref(), Some("nas.local"));
    assert!(r[0].summary.contains("nas.local"), "{}", r[0].summary);
    // By MAC, and the user's name wins in the summary (a local-name span).
    let tv = [0x02, 0x7e, 0x11, 0x22, 0x33, 0x44];
    crate::devnames::set(tv, "Living room TV", crate::devnames::Origin::Config);
    let mut t = T::new(WatchConfig {
        ret: ReturnConfig {
            enabled: true,
            watch_macs: vec![tv],
            ..ReturnConfig::default()
        },
        ..cfg()
    });
    t.feed(&pktgen::arp_request(tv, lan(70), GW), t0);
    t.feed(&pktgen::arp_request(tv, lan(70), GW), late);
    let r = t.of(Detector::Return);
    assert_eq!(r.len(), 1);
    assert!(
        r[0].summary
            .contains(&crate::markup::host("Living room TV")),
        "{}",
        r[0].summary
    );
    assert!(r[0].field("device-mac").unwrap().contains("Living room TV"));
    crate::devnames::set(tv, "", crate::devnames::Origin::Config);
    // A remembered device that is silent since the capture began counts
    // as absent from the start: back after 1 h is nothing, after 2 h 5 min
    // it is a notice.
    let pi = [0x02, 0x42, 0xac, 0x11, 0x00, 0x07];
    let mut t = T::new(WatchConfig {
        remembered: vec![pi],
        ..ret_cfg()
    });
    t.feed(&pktgen::arp_request(NAS, lan(40), GW), t0);
    t.feed(&pktgen::arp_request(pi, lan(77), GW), t0 + 3600 * S);
    t.quiet();
    let mut t = T::new(WatchConfig {
        remembered: vec![pi],
        ..ret_cfg()
    });
    t.feed(&pktgen::arp_request(NAS, lan(40), GW), t0);
    t.feed(&pktgen::arp_request(pi, lan(77), GW), t0 + 125 * 60 * S);
    assert_eq!(t.of(Detector::Return).len(), 1);
    assert_eq!(duration_text(45), "45 s");
    assert_eq!(duration_text(45 * 60 + 7), "45 min");
}

// ---------------------------------------------------------------- logins

/// Feeds frames as the live capture would deliver them.
fn feed_cut(t: &mut T, f: &[u8], ts: u64) -> bool {
    let n = crate::snap::snap_policy(linktype::ETHERNET, f, 512) as usize;
    let p = parse::parse(linktype::ETHERNET, &f[..f.len().min(n)], f.len() as u32).unwrap();
    let v = t.w.check(&p, ts);
    for n in t.w.drain_notes() {
        check_ids(&n);
        t.notes.push(n);
    }
    t.marked += v.mark as u64;
    v.mark
}

#[test]
fn every_plain_login_alerts_once_and_the_lookalikes_never() {
    for c in crate::watchgen::logins("kim", "s3cret pw") {
        let mut t = T::new(WatchConfig::default());
        for (ts, f) in &c.frames {
            feed_cut(&mut t, f, *ts);
        }
        t.w.flush(u64::MAX / 2);
        t.notes.extend(t.w.drain_notes());
        let got = t.of(Detector::CleartextLogin);
        let Some(want) = c.want else {
            assert!(got.is_empty(), "{}: {got:?}", c.name);
            assert_eq!(t.marked, 0, "{}", c.name);
            continue;
        };
        assert_eq!(got.len(), 1, "{}: exactly one alert", c.name);
        assert_eq!(got[0].sev, Severity::Warn);
        let keys: Vec<&str> = got[0].fields.iter().map(|f| f.0).collect();
        assert_eq!(keys, ["protocol", "client", "server", "port"], "{}", c.name);
        assert_eq!(
            got[0].field("protocol").as_deref(),
            Some(want),
            "{}",
            c.name
        );
        assert!(got[0].culprit().unwrap().ip.is_some());
        assert_eq!(t.marked, c.logins as u64, "{}: marked packets", c.name);
        let last = t
            .notes
            .iter()
            .rev()
            .find(|n| n.det == Detector::CleartextLogin)
            .and_then(|n| decode(&n.text))
            .unwrap();
        assert_eq!(last.occurrences, c.logins, "{}: counter", c.name);
    }
}

#[test]
fn repeated_logins_only_count_even_with_many_servers() {
    // A monitoring server that polls 100 devices with HTTP Basic: more
    // than there are incident slots; still one alert per device.
    let mut t = T::new(WatchConfig::default());
    let req = b"GET / HTTP/1.1\r\nAuthorization: Basic eDp5\r\n\r\n";
    for round in 0..5u64 {
        for k in 0..100u8 {
            let f = pktgen::frame(
                &Eth::new(LAPTOP, ROUTER),
                Ip::v4(lan(9), [198, 51, 100, k]),
                Proto::Tcp {
                    sport: 40_000 + k as u16,
                    dport: 80,
                    flags: tcpflag::ACK | tcpflag::PSH,
                    seq: 1 + round as u32 * 100,
                    ack: 1,
                },
                req,
            );
            assert!(t.feed(&f, round * 60 * S + k as u64 * 10 * MS));
        }
    }
    assert_eq!(t.of(Detector::CleartextLogin).len(), 100);
}

// ---------------------------------------------------------------- DNS tunnel

#[test]
fn dns_tunnels_are_found_and_the_lookalikes_stay_quiet() {
    for c in crate::watchgen::dns() {
        let mut cfg = WatchConfig::default();
        cfg.tunnel_ignore.extend(c.ignore.map(str::to_string));
        let mut t = T::new(cfg);
        for (ts, f) in &c.frames {
            feed_cut(&mut t, f, *ts);
        }
        let got = t.of(Detector::DnsTunnel);
        match c.want {
            None => {
                assert!(got.is_empty(), "{}: {got:?}", c.name);
                assert_eq!(t.marked, 0, "{}", c.name);
            }
            Some(domain) => {
                assert_eq!(got.len(), 1, "{}: {got:?}", c.name);
                let n = &got[0];
                assert_eq!(n.field("domain").as_deref(), Some(domain), "{}", c.name);
                assert_eq!(
                    n.culprit().unwrap().ip,
                    parse_ip(&n.field("client").unwrap()),
                );
                assert!(n.field("client").unwrap().starts_with("192.0.2.1"));
                for k in ["unique-names", "bytes", "window-s"] {
                    assert!(n.field(k).unwrap().parse::<u64>().unwrap() > 0);
                }
                assert!(n.summary.contains("looks-like-dns-tunnel"));
                assert!(t.marked > 10, "{}: marked {}", c.name, t.marked);
            }
        }
    }
}

#[test]
fn no_single_dns_signal_is_enough() {
    let run = |mut ask: Box<dyn FnMut(u32) -> (String, u16, usize)>| {
        let mut t = T::new(WatchConfig::default());
        for k in 0..600u32 {
            let (name, qtype, answer) = ask(k);
            let data = vec![7u8; answer];
            let p = crate::watchgen::dns_pair(
                Eth::new(LAPTOP, ROUTER),
                [192, 0, 2, 9],
                [192, 0, 2, 1],
                k as u16,
                &name,
                qtype,
                &[pktgen::DnsRr::Raw(&name, 16, &data, 1)],
            );
            t.feed(&p.question, k as u64 * 100 * MS);
            t.feed(&p.answer, k as u64 * 100 * MS + MS);
        }
        t.quiet();
    };
    // Many unique names.
    run(Box::new(|k| (format!("h{k}.example.com"), 1, 0)));
    // Long encoded labels (a few names, or the encoded share would come
    // with many names).
    run(Box::new(|k| {
        let l = format!("{}a7f3c9e1b5d2084f6ea1c3b7d9f2", k % 30);
        (format!("{l}.example.com"), 1, 0)
    }));
    // TXT questions only.
    run(Box::new(|_| ("policy.sub.example.com".into(), 16, 0)));
    // Large answers only.
    run(Box::new(|_| ("big.sub.example.com".into(), 1, 900)));
}
