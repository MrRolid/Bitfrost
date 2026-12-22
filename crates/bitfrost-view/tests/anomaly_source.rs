//! The highlighted entity of an anomaly is its culprit (SCENES 0.1), read
//! from the incident's evidence: the scanner, the new device, the ARP
//! poisoner, the rogue DHCP server – never a bystander of the marked flow
//! (such as this host when it opened the connection to a new device).
//!
//! Real packets go through the classifier and the Watcher, notes and flow
//! records reach the scenes in the viewer's order (notes before the marked
//! packet), then:
//! - Flocks: every predator is a culprit, every culprit is a predator;
//! - Planetarium: every rogue body is a culprit's address;
//! - Rain (glitch, flashing drop) and the collision detector (trigger)
//!   highlight the marked packet's flow and print the note in it: the
//!   marked packets are sent by the culprit, and the note's flow is the
//!   marked packet's flow.

use std::collections::HashMap;

use bitfrost_core::classifier::{Classifier, Config, RawPacket};
use bitfrost_core::event::{Collect, StrKind};
use bitfrost_core::parse::{LinkDir, linktype};
use bitfrost_core::pktgen::{self, Eth, Ip, Proto};
use bitfrost_core::watch::{self, Culprit, Detector, WatchConfig};
use bitfrost_core::watchgen::{Conn, tunnel_pair};
use bitfrost_core::{FlowRecord, Palette, Rng, flags};
use bitfrost_view::flocks::Flocks;
use bitfrost_view::planetarium::Planetarium;
use bitfrost_view::topology::Topology;

type Addr = ([u8; 16], bool);

const S: u64 = 1_000_000_000;
const MS: u64 = 1_000_000;

// Documentation-style LAN; no real network's addresses.
const HOST_MAC: [u8; 6] = [0x00, 0x1b, 0x21, 0x3a, 0x6c, 0x70];
const ROUTER: [u8; 6] = [0x50, 0xc7, 0xbf, 0x5e, 0x10, 0x01];
const NAS: [u8; 6] = [0x00, 0x11, 0x32, 0x8c, 0x4e, 0x20];
const NEWDEV: [u8; 6] = [0x02, 0x42, 0xac, 0x11, 0x00, 0x07];
const SCANNER: [u8; 6] = [0x3c, 0x22, 0xfb, 0x11, 0x22, 0x33];
const POISONER: [u8; 6] = [0x94, 0x83, 0xc4, 0x01, 0x02, 0x03];
const ROGUE: [u8; 6] = [0x00, 0x14, 0x22, 0x07, 0x07, 0x07];
const LOGIN: [u8; 6] = [0x00, 0x1b, 0x21, 0x3a, 0x6c, 0x71];
const TUNNEL: [u8; 6] = [0x00, 0x1b, 0x21, 0x3a, 0x6c, 0x72];

fn lan(last: u8) -> [u8; 4] {
    [192, 168, 1, last]
}
const HOST: u8 = 10;
const GW: u8 = 1;

fn ip16(a: [u8; 4]) -> ([u8; 16], bool) {
    let mut v = [0u8; 16];
    v[..4].copy_from_slice(&a);
    (v, false)
}

fn tcp(sm: [u8; 6], dm: [u8; 6], s: [u8; 4], d: [u8; 4], sp: u16, dp: u16, fl: u8) -> Vec<u8> {
    pktgen::frame(
        &Eth::new(sm, dm),
        Ip::v4(s, d),
        Proto::Tcp {
            sport: sp,
            dport: dp,
            flags: fl,
            seq: 1,
            ack: 1,
        },
        b"",
    )
}

const SYN: u8 = 0x02;
const ACK: u8 = 0x10;
const SYNACK: u8 = 0x12;

struct Run {
    c: Classifier,
    flocks: Flocks,
    planets: Planetarium,
    topo: Topology,
    recs: HashMap<(u8, u32), FlowRecord>,
    culprits: Vec<(Detector, Culprit)>,
    /// (flow of a marked packet, its sender).
    marked: Vec<(u32, Option<Addr>)>,
    note_flows: Vec<u32>,
}

impl Run {
    fn new() -> Run {
        let mut c = Classifier::new(Config {
            watch: WatchConfig {
                learn_ns: 10 * S,
                ..WatchConfig::default()
            },
            ..Config::default()
        });
        c.set_local_addrs([std::net::IpAddr::from(lan(HOST))]);
        Run {
            c,
            flocks: Flocks::model(Palette::default()),
            planets: Planetarium::model(Palette::default()),
            topo: Topology::model(Palette::default()),
            recs: HashMap::new(),
            culprits: Vec::new(),
            marked: Vec::new(),
            note_flows: Vec::new(),
        }
    }

    fn feed(&mut self, f: &[u8], ts: u64) {
        let mut out = Collect::default();
        let dir = if f[6..12] == HOST_MAC {
            LinkDir::Out
        } else {
            LinkDir::Unknown
        };
        let ev = self.c.process_with(
            &RawPacket {
                ts_ns: ts,
                linktype: linktype::ETHERNET,
                data: f,
                wire_len: f.len() as u32,
                dir,
                source_id: 0,
            },
            &mut out,
        );
        let now = ts as f64 / 1e9;
        // The viewer's order: flow records, then notes, then the packet.
        for r in out.flows {
            self.recs.insert((r.source_id, r.flow_id), r);
        }
        for s in out.strings.iter().filter(|s| s.kind == StrKind::Anomaly) {
            self.flocks.on_note(&s.text);
            self.topo.on_note(&s.text, now);
            let v = watch::decode(&s.text).expect("note decodes");
            if v.new {
                self.note_flows.push(s.flow_id);
                if let Some(c) = v.culprit() {
                    self.culprits.push((v.det, c));
                }
            }
        }
        let Some(e) = ev else { return };
        let rec = self.recs.get(&(e.source_id, e.flow_id)).copied();
        self.flocks.ingest(&e, e.flow_id, rec.as_ref(), now);
        self.planets.ingest(&e, e.flow_id, rec.as_ref(), now);
        self.topo.ingest(&e, e.flow_id, rec.as_ref(), now);
        if e.has(flags::ANOMALY) {
            self.marked
                .push((e.flow_id, watch::sender(&e, rec.as_ref())));
        }
    }

    fn of(&self, d: Detector) -> Culprit {
        self.culprits
            .iter()
            .find(|(x, _)| *x == d)
            .unwrap_or_else(|| panic!("no {d:?} incident: {:?}", self.culprits))
            .1
    }
}

/// Learning: the host, the router and the NAS talk.
fn learn(r: &mut Run) {
    for k in 0..3u64 {
        let ts = k * S;
        r.feed(&pktgen::arp_request(HOST_MAC, lan(HOST), lan(GW)), ts);
        r.feed(
            &pktgen::arp_reply(ROUTER, lan(GW), HOST_MAC, lan(HOST)),
            ts + MS,
        );
        r.feed(&pktgen::arp_request(NAS, lan(40), lan(GW)), ts + 2 * MS);
        // A compromised but known device (it poisons ARP later).
        r.feed(
            &pktgen::arp_request(POISONER, lan(30), lan(GW)),
            ts + 2 * MS,
        );
        r.feed(
            &pktgen::frame(
                &Eth::new(ROUTER, HOST_MAC),
                Ip::v4([203, 0, 113, 7], lan(HOST)),
                Proto::Udp {
                    sport: 443,
                    dport: 50_000,
                },
                b"x",
            ),
            ts + 3 * MS,
        );
    }
    // The real DHCP server (the router).
    r.feed(
        &pktgen::frame(
            &Eth::new(ROUTER, [0xff; 6]),
            Ip::v4(lan(GW), [255, 255, 255, 255]),
            Proto::Udp {
                sport: 67,
                dport: 68,
            },
            &pktgen::dhcp_v4_server(5, NAS, lan(40), lan(GW), lan(GW), lan(GW)),
        ),
        4 * S,
    );
}

#[test]
fn highlighted_entity_is_the_culprit_from_the_evidence() {
    let mut r = Run::new();
    learn(&mut r);

    // 1. A new device that was quiet during learning; this host opens a
    // connection to its web interface, the device answers. The flow's
    // initiator is this host – the culprit is the device.
    let t = 30 * S;
    let dev = lan(77);
    r.feed(&tcp(HOST_MAC, NEWDEV, lan(HOST), dev, 50_100, 80, SYN), t);
    r.feed(
        &tcp(NEWDEV, HOST_MAC, dev, lan(HOST), 80, 50_100, SYNACK),
        t + MS,
    );
    r.feed(
        &tcp(HOST_MAC, NEWDEV, lan(HOST), dev, 50_100, 80, ACK),
        t + 2 * MS,
    );
    r.feed(
        &tcp(NEWDEV, HOST_MAC, dev, lan(HOST), 80, 50_100, ACK),
        t + 3 * MS,
    );
    let c = r.of(Detector::NewDevice);
    assert_eq!((c.ip, c.mac), (Some(ip16(dev)), Some(NEWDEV)));

    // 2. A LAN device scans this host.
    let t = 40 * S;
    let scanner = lan(66);
    r.feed(&pktgen::arp_request(SCANNER, scanner, lan(GW)), t - S);
    r.feed(&pktgen::arp_request(SCANNER, scanner, lan(GW)), t - S + MS);
    for p in 0..24u16 {
        r.feed(
            &tcp(SCANNER, HOST_MAC, scanner, lan(HOST), 40_000, 20 + p, SYN),
            t + p as u64 * 10 * MS,
        );
    }
    assert_eq!(r.of(Detector::PortScan).ip, Some(ip16(scanner)));

    // 3. ARP spoofing: a device claims the gateway's address while the
    // router is active. The poisoner is known by its MAC, not by the
    // address it claims.
    let t = 50 * S;
    r.feed(&pktgen::arp_reply(ROUTER, lan(GW), HOST_MAC, lan(HOST)), t);
    for k in 0..3u64 {
        r.feed(
            &pktgen::arp_reply(POISONER, lan(GW), HOST_MAC, lan(HOST)),
            t + S + k * 100 * MS,
        );
    }
    let c = r.of(Detector::ArpSpoof);
    assert_eq!((c.ip, c.mac), (None, Some(POISONER)));

    // 4. A rogue DHCP server answers a client.
    let t = 60 * S;
    let rogue = lan(99);
    r.feed(
        &pktgen::frame(
            &Eth::new(ROGUE, [0xff; 6]),
            Ip::v4(rogue, [255, 255, 255, 255]),
            Proto::Udp {
                sport: 67,
                dport: 68,
            },
            &pktgen::dhcp_v4_server(2, NAS, lan(150), rogue, rogue, rogue),
        ),
        t,
    );
    assert_eq!(r.of(Detector::RogueDhcp).ip, Some(ip16(rogue)));

    // 5. A device logs in to a server without encryption: the client is
    // marked, not the server.
    let t = 70 * S;
    let login = lan(41);
    let mut c = Conn::open(Eth::new(LOGIN, NAS), Ip::v4(login, lan(40)), 50_200, 21, 0);
    c.down("220 ready\r\n")
        .up("USER demo\r\n")
        .up("PASS not-a-real-password\r\n")
        .down("230 ok\r\n");
    for (dt, f) in &c.frames {
        r.feed(f, t + dt);
    }
    let c = r.of(Detector::CleartextLogin);
    assert_eq!(c.ip, Some(ip16(login)));

    // 6. A device tunnels data through the router's resolver: the client is
    // marked, not the resolver.
    let t = 80 * S;
    let tunnel = lan(42);
    let mut rng = Rng::new(3);
    for k in 0..80u16 {
        let p = tunnel_pair(
            Eth::new(TUNNEL, ROUTER),
            tunnel,
            lan(GW),
            k,
            "example.net",
            &mut rng,
        );
        let t = t + k as u64 * 250 * MS;
        r.feed(&p.question, t);
        r.feed(&p.answer, t + 20 * MS);
    }
    let c = r.of(Detector::DnsTunnel);
    assert_eq!((c.ip, c.mac), (Some(ip16(tunnel)), Some(TUNNEL)));
    assert!(!r.culprits.iter().any(|(_, c)| c.ip == Some(ip16(lan(GW)))));

    let culprits: Vec<Culprit> = r.culprits.iter().map(|(_, c)| *c).collect();
    assert!(!r.marked.is_empty());

    // Rain and collider: the marked packets are the culprit's, and each
    // new note names the marked packet's flow.
    for (_, sender) in &r.marked {
        let sender = sender.expect("marked packet has a sender");
        assert!(
            culprits.iter().any(|c| c.sent(&sender)),
            "marked packet from {sender:?} is no culprit's"
        );
        assert_ne!(sender, ip16(lan(HOST)), "this host was blamed");
    }
    for f in &r.note_flows {
        assert!(
            r.marked.iter().any(|(m, _)| m == f),
            "note flow {f:#x} has no marked packet"
        );
    }

    // Flocks: predators are exactly the culprits.
    let preds = r.flocks.predator_sources();
    let is_culprit = |ip: Option<([u8; 16], bool)>, mac: Option<[u8; 6]>| {
        culprits.iter().any(|c| match c.ip {
            Some(cip) => ip == Some(cip),
            None => ip.is_none() && mac == c.mac,
        })
    };
    for (ip, mac) in &preds {
        assert!(
            is_culprit(*ip, *mac),
            "predator {ip:?} {mac:?} is no culprit"
        );
        assert_ne!(*ip, Some(ip16(lan(HOST))), "this host is a predator");
    }
    for c in &culprits {
        assert!(
            preds.iter().any(|(ip, mac)| match c.ip {
                Some(cip) => *ip == Some(cip),
                None => *mac == c.mac,
            }),
            "culprit {c:?} has no predator: {preds:?}"
        );
    }
    // The ARP poisoner is labelled with its MAC, not the gateway's address.
    assert!(preds.contains(&(None, Some(POISONER))), "{preds:?}");

    // Topology map: the red hosts are exactly the culprits (by address,
    // or by MAC for the ARP poisoner), never this host.
    let alerts = r.topo.alerts();
    for (ip, mac) in &alerts {
        assert!(
            culprits.iter().any(|c| match c.ip {
                Some(cip) => *ip == Some(cip),
                None => mac.is_some() && *mac == c.mac,
            }) || culprits.iter().any(|c| c.ip.is_none() && c.mac == *mac),
            "red host {ip:?} {mac:?} is no culprit"
        );
        assert_ne!(*ip, Some(ip16(lan(HOST))), "this host is red");
    }
    for c in &culprits {
        assert!(
            alerts.iter().any(|(ip, mac)| match c.ip {
                Some(cip) => *ip == Some(cip),
                None => *mac == c.mac,
            }),
            "culprit {c:?} is not red: {alerts:?}"
        );
    }

    // Planetarium: rogue bodies are culprits' addresses (ARP has no body).
    let rogues = r.planets.rogues();
    for b in &rogues {
        assert!(
            culprits.iter().any(|c| c.ip == Some(*b)),
            "rogue body {b:?} is no culprit"
        );
    }
    for a in [dev, scanner, rogue, login, tunnel] {
        assert!(
            rogues.contains(&ip16(a)),
            "{a:?} not a rogue body: {rogues:?}"
        );
    }
}

/// The culprit of every detector comes from its evidence fields.
#[test]
fn culprit_fields_per_detector() {
    for d in Detector::ALL {
        let none = matches!(
            d,
            Detector::MacFlood | Detector::SynFlood | Detector::RstStorm
        );
        let text = format!(
            "x{}{}{}{}{}",
            bitfrost_core::markup::meta(&format!("v1|w|n|1|1|1|0|0|{}|r", d.key())),
            bitfrost_core::markup::meta("f|scanner"),
            bitfrost_core::markup::ip("192.168.1.5"),
            bitfrost_core::markup::meta("f|claiming-mac"),
            bitfrost_core::markup::mac("02:00:00:00:00:05"),
        );
        let v = watch::decode(&text).expect("decodes");
        let c = v.culprit();
        match d {
            Detector::PortScan => assert_eq!(c.unwrap().ip, Some(ip16(lan(5)))),
            Detector::ArpSpoof => assert_eq!(c.unwrap().mac, Some([2, 0, 0, 0, 0, 5])),
            _ if none => assert!(c.is_none(), "{d:?}"),
            // Other keys: these fields are not theirs.
            _ => assert!(c.is_none(), "{d:?} {c:?}"),
        }
    }
}
