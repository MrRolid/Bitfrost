//! Tests on the generated captures in `tests/pcap/` (SPEC 10). The files are
//! produced by `bitfrost_probe::fixtures` and committed; this test fails if
//! the generator and the files drift apart. Regenerate with
//! `BITFROST_REGEN_FIXTURES=1 cargo test -p bitfrost-probe --test fixtures`.

use std::collections::BTreeMap;
use std::path::PathBuf;

use bitfrost_core::classifier::{Classifier, Config, RawPacket};
use bitfrost_core::parse::{LinkDir, linktype};
use bitfrost_core::{
    Collect, Event, FlowRecord, NameKind, VisualClass, classify, flags, kind, l7, snap,
};
use bitfrost_probe::fixtures;
use bitfrost_probe::pcap::{Format, PcapReader};
use proptest::prelude::*;

fn dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../tests/pcap")
}

fn expected() -> Vec<(&'static str, Vec<u8>)> {
    vec![
        (
            "office.pcap",
            fixtures::pcap_bytes(&fixtures::office(1, 6.0, 1.0)),
        ),
        ("two-ifaces.pcapng", fixtures::pcapng_two_ifaces(2)),
        ("cooked-sll2.pcap", fixtures::sll2_pcap(3)),
        (
            "cleartext-logins.pcap",
            fixtures::pcap_bytes(&fixtures::cleartext_logins(
                fixtures::LOGIN_USER,
                fixtures::LOGIN_PASS,
            )),
        ),
        (
            "dns-tunnel.pcap",
            fixtures::pcap_bytes(&fixtures::dns_cases(true)),
        ),
        (
            "dns-lookalikes.pcap",
            fixtures::pcap_bytes(&fixtures::dns_cases(false)),
        ),
    ]
}

#[test]
fn committed_fixtures_match_generator() {
    let regen = std::env::var_os("BITFROST_REGEN_FIXTURES").is_some();
    for (name, bytes) in expected() {
        let p = dir().join(name);
        if regen {
            std::fs::create_dir_all(dir()).unwrap();
            std::fs::write(&p, &bytes).unwrap();
            continue;
        }
        let on_disk = std::fs::read(&p).unwrap_or_else(|e| {
            panic!(
                "{}: {e} (regenerate with BITFROST_REGEN_FIXTURES=1)",
                p.display()
            )
        });
        assert!(
            on_disk == bytes,
            "{name} differs from the generator output (regenerate with BITFROST_REGEN_FIXTURES=1)"
        );
    }
}

struct Summary {
    events: Vec<Event>,
    strings: Vec<String>,
    records: Vec<FlowRecord>,
    by_class: BTreeMap<VisualClass, u64>,
    by_l7: BTreeMap<u8, u64>,
    linktypes: Vec<u32>,
    parse_errors: u64,
    flows: u64,
}

fn run_file(name: &str) -> Summary {
    let mut r = PcapReader::open(&dir().join(name)).unwrap();
    let mut c = Classifier::new(Config::default());
    let mut s = Summary {
        events: Vec::new(),
        strings: Vec::new(),
        records: Vec::new(),
        by_class: BTreeMap::new(),
        by_l7: BTreeMap::new(),
        linktypes: Vec::new(),
        parse_errors: 0,
        flows: 0,
    };
    let mut out = Collect::default();
    while let Some(rec) = r.next_record().unwrap() {
        assert!(
            rec.ts_ns >= fixtures::T0_NS,
            "timestamp {} before T0",
            rec.ts_ns
        );
        assert!(rec.data.len() <= fixtures::MAX_CAPTURED as usize);
        if !s.linktypes.contains(&rec.linktype) {
            s.linktypes.push(rec.linktype);
        }
        let ev = c.process_with(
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
        if let Some(ev) = ev {
            *s.by_class.entry(classify(&ev)).or_default() += 1;
            *s.by_l7.entry(ev.l7).or_default() += 1;
            s.events.push(ev);
        }
    }
    s.strings = out
        .strings
        .iter()
        .map(|x| format!("{} {}", x.kind.tag(), bitfrost_core::markup::plain(&x.text)))
        .collect();
    s.records = out.flows;
    s.parse_errors = c.stats.parse_errors;
    s.flows = c.flows().stats.created;
    s
}

#[test]
fn office_pcap_covers_every_network_class() {
    let s = run_file("office.pcap");
    assert_eq!(s.parse_errors, 0);
    assert!(s.events.len() > 1500, "{} events", s.events.len());
    for vc in [
        VisualClass::Plain,
        VisualClass::Tls,
        VisualClass::Quic,
        VisualClass::Vpn,
        VisualClass::Ssh,
        VisualClass::Compressed,
        VisualClass::UnknownHigh,
        VisualClass::Broadcast,
        VisualClass::Icmp,
    ] {
        assert!(
            s.by_class.get(&vc).copied().unwrap_or(0) > 0,
            "no {vc:?} in office.pcap: {:?}",
            s.by_class
        );
    }
    // No disk classes from a network capture.
    assert!(!s.by_class.contains_key(&VisualClass::DiskRead));
    // The capture holds port scans (120 ports from one LAN host): the
    // detector marks their probes – bare SYNs. Its FTP session logs in with
    // a password: that packet is marked too, and nothing else.
    assert!(s.by_class.contains_key(&VisualClass::Anomaly));
    let mut logins = 0;
    for e in s
        .events
        .iter()
        .filter(|e| e.has(bitfrost_core::flags::ANOMALY))
    {
        if e.l7 == l7::FTP && !e.has(bitfrost_core::flags::SYN) {
            logins += 1;
            continue;
        }
        assert!(
            e.kind == bitfrost_core::kind::TCP
                && e.has(bitfrost_core::flags::SYN)
                && !e.has(bitfrost_core::flags::ACK),
            "{e:?}"
        );
    }
    assert_eq!(logins, 1, "the login of its FTP session");
    assert!(
        s.strings.iter().any(|x| x.starts_with("ANOM port-scan")),
        "no scan alert"
    );
    for p in [
        l7::TLS,
        l7::QUIC,
        l7::DNS,
        l7::MDNS,
        l7::SSDP,
        l7::DHCP,
        l7::SSH,
        l7::WIREGUARD,
        l7::HTTP,
    ] {
        assert!(
            s.by_l7.contains_key(&p),
            "l7 {} missing: {:?}",
            l7::name(p),
            s.by_l7
        );
    }
    // ARP strings and the TCP flags of handshakes and the port scan.
    assert!(
        s.strings.iter().any(|t| t.starts_with("arp who-has ")),
        "{:?}",
        &s.strings[..s.strings.len().min(5)]
    );
    let syn = s
        .events
        .iter()
        .filter(|e| e.kind == kind::TCP && e.has(flags::SYN) && !e.has(flags::ACK))
        .count();
    let rst = s.events.iter().filter(|e| e.has(flags::RST)).count();
    assert!(syn >= 120 && rst >= 120, "syn {syn} rst {rst}");
    // Direction: our TLS downloads are mostly inbound.
    let tls: Vec<_> = s
        .events
        .iter()
        .filter(|e| e.l7 == l7::TLS && e.len > 1000)
        .collect();
    let inbound = tls.iter().filter(|e| !e.is_outbound()).count();
    assert!(inbound * 10 > tls.len() * 8, "{inbound}/{}", tls.len());
    assert!(s.flows > 50);
}

/// M2: every parser produces its strings from the generated capture, as
/// cut by the snaplen policy (split PQ ClientHellos and multi-packet QUIC
/// Initials included).
#[test]
fn office_pcap_l7_strings_and_flow_records() {
    let s = run_file("office.pcap");
    let has = |prefix: &str| s.strings.iter().any(|t| t.starts_with(prefix));
    let want = [
        "dns ",
        "sni ",
        "ja4 t13d",
        "ja4 q13d",
        "mdns looking-for ",
        "mdns Printer 2F (ipp)",
        "mdns llmnr nas-office",
        "dhcp ",
        "bnr SSH-2.0-OpenSSH",
        "bnr 220 FTP server",
        "vpn WireGuard handshake init",
        "vpn IKEv2 IKE_SA_INIT",
        "vpn OpenVPN hard reset",
        "file share · 192.168.1.5 · \\\\nas\\data",
        "file to-us · 192.168.1.5 · \\\\nas\\data\\",
        "file from-us · 192.168.1.5 · \\\\nas\\data\\",
        "file SMB encrypted · 192.168.1.5",
        "file to-us · 192.168.1.6 · video/lecture-2026.mkv (NFSv3)",
        "file from-us · 192.168.1.6 · home/anna/memo.odt (NFSv4)",
        "file to-us · 192.168.1.7 · /backups/2026/database-jan.sql.gz",
        "file from-us · 192.168.1.7 · /backups/2026/report-feb.pdf",
        "file to-us · 192.168.1.5 · backups/photos/ (rsync)",
        "file to-us · 192.168.1.8 · GET http://intranet.corp.test/",
        "http 200 ",
    ];
    let missing: Vec<&str> = want.iter().copied().filter(|w| !has(w)).collect();
    assert!(
        missing.is_empty(),
        "missing {missing:?}\nhave: {:#?}",
        s.strings
    );
    assert!(
        s.strings
            .iter()
            .any(|t| t.starts_with("sni ") && t.contains(" · PQ")),
        "no PQ hello"
    );
    assert!(
        s.strings
            .iter()
            .any(|t| t.starts_with("sni ") && t.ends_with(" · QUIC")),
        "no QUIC hello"
    );
    assert!(has("mdns looking-for PRINTER-2F<20>") || has("mdns registers NOTEBOOK"));
    // Every TLS/QUIC flow that starts in the capture gets its SNI.
    let sni = s
        .records
        .iter()
        .filter(|r| r.name_kind == NameKind::Sni)
        .count();
    assert!(sni >= 5, "{sni} SNI records");
    for k in [NameKind::Dns, NameKind::File, NameKind::Url, NameKind::Host] {
        assert!(
            s.records.iter().any(|r| r.name_kind == k),
            "no {k:?} record"
        );
    }
    assert!(s.records.iter().any(|r| r.v6));
    for p in [
        l7::SMB,
        l7::NFS,
        l7::FTP,
        l7::RSYNC,
        l7::LLMNR,
        l7::NETBIOS,
        l7::IPSEC,
        l7::OPENVPN,
    ] {
        assert!(s.by_l7.contains_key(&p), "l7 {} missing", l7::name(p));
    }
}

/// The generated records are cut exactly as the live BPF program would.
#[test]
fn records_follow_the_snap_policy() {
    let mut r = PcapReader::open(&dir().join("office.pcap")).unwrap();
    let prog = snap::bpf_program(linktype::ETHERNET, fixtures::SNAPLEN);
    let (mut long, mut total) = (0, 0);
    while let Some(rec) = r.next_record().unwrap() {
        total += 1;
        if rec.data.len() as u32 == rec.wire_len {
            continue;
        }
        // Cut records: the kept length is what the policy says.
        assert_eq!(
            rec.data.len() as u32,
            fixtures::SNAPLEN,
            "only base-snaplen records are cut"
        );
        if rec.data.len() > 512 {
            long += 1;
        }
        let _ = &prog;
    }
    assert!(total > 1000 && long == 0);
    let frames = fixtures::office(5, 1.0, 1.0);
    for f in &frames {
        assert_eq!(
            snap::run_bpf(&prog, &f.data),
            snap::snap_policy(linktype::ETHERNET, &f.data, fixtures::SNAPLEN)
        );
    }
}

#[test]
fn pcapng_two_interfaces() {
    let r = PcapReader::open(&dir().join("two-ifaces.pcapng")).unwrap();
    assert_eq!(r.format(), Format::PcapNg);
    let s = run_file("two-ifaces.pcapng");
    assert_eq!(s.parse_errors, 0);
    assert_eq!(s.linktypes, vec![linktype::ETHERNET, linktype::RAW]);
    assert!(s.events.iter().any(|e| e.source_id == 1));
    assert!(s.by_class.contains_key(&VisualClass::Tls));
}

#[test]
fn cooked_capture_uses_link_direction() {
    let s = run_file("cooked-sll2.pcap");
    assert_eq!(s.parse_errors, 0);
    assert_eq!(s.linktypes, vec![linktype::LINUX_SLL2]);
    assert!(s.events.iter().any(|e| e.is_outbound()));
    assert!(s.events.iter().any(|e| !e.is_outbound()));
    assert!(s.events.iter().any(|e| e.has(flags::BCAST)));
}

fn fuzz_seeds() -> &'static [Vec<u8>; 3] {
    static SEEDS: std::sync::OnceLock<[Vec<u8>; 3]> = std::sync::OnceLock::new();
    SEEDS.get_or_init(|| {
        [
            fixtures::pcap_bytes(&fixtures::office(9, 0.3, 0.5)),
            fixtures::pcapng_two_ifaces(9)[..4096].to_vec(),
            fixtures::sll2_pcap(9)[..4096].to_vec(),
        ]
    })
}

proptest! {
    #![proptest_config(ProptestConfig { cases: 2000, ..ProptestConfig::default() })]

    /// The pcap/pcapng reader never panics on corrupted files.
    #[test]
    fn reader_never_panics(
        which in 0usize..3,
        flips in proptest::collection::vec((any::<usize>(), any::<u8>()), 1..16),
        cut in any::<usize>(),
    ) {
        let mut bytes = fuzz_seeds()[which].clone();
        let n = bytes.len();
        for (pos, val) in flips {
            bytes[pos % n] = val;
        }
        let bytes = &bytes[..cut % (n + 1)];
        if let Ok(mut r) = PcapReader::new(bytes) {
            let mut c = Classifier::new(Config { flow_slots: 256, ..Default::default() });
            for _ in 0..10_000 {
                match r.next_record() {
                    Ok(Some(rec)) => {
                        let _ = c.process(&RawPacket { ts_ns: rec.ts_ns, linktype: rec.linktype, data: rec.data, wire_len: rec.wire_len, dir: LinkDir::Unknown, source_id: 0 }, &mut |_| {});
                    }
                    _ => break,
                }
            }
        }
    }
}

/// RTT in the probe (M3b): the fixtures answer after a fixed round trip per
/// region of the peer's address, so every measured flow must show exactly
/// that RTT (handshake, DNS, ICMP echo, QUIC Initial; the fixtures' random
/// TCP sequence numbers must never produce data/ACK samples).
#[test]
fn office_pcap_rtt_matches_the_known_timing() {
    use bitfrost_core::DemoRegion;
    let s = run_file("office.pcap");
    let mut last: BTreeMap<(u8, u32), FlowRecord> = BTreeMap::new();
    for r in &s.records {
        last.insert((r.source_id, r.flow_id), *r);
    }
    let mut by_proto: BTreeMap<&str, usize> = BTreeMap::new();
    let mut regions = std::collections::BTreeSet::new();
    for r in last.values().filter(|r| r.rtt.measured()) {
        let region = DemoRegion::of(&r.remote_ip, r.v6);
        let want = region.rtt_us();
        assert!(!r.rtt.mirror, "{r:?}");
        assert_eq!(
            r.rtt.min_us,
            want,
            "flow {} to {} port {} ({:?})",
            r.flow_id,
            r.remote_addr(),
            r.remote_port,
            region
        );
        assert!(r.rtt.srtt_us >= want && r.rtt.srtt_us <= want + want / 5);
        regions.insert(format!("{region:?}"));
        let proto = match (r.ip_proto, r.remote_port) {
            (6, _) => "tcp",
            (17, 53) => "dns",
            (17, 443) => "quic",
            (1, _) => "icmp",
            _ => "other",
        };
        *by_proto.entry(proto).or_default() += 1;
    }
    for p in ["tcp", "dns", "quic", "icmp"] {
        assert!(
            by_proto.get(p).copied().unwrap_or(0) > 0,
            "no {p} RTT: {by_proto:?}"
        );
    }
    for want in ["Lan", "Cz", "Eu", "Us", "Asia"] {
        assert!(regions.contains(want), "no {want} RTT: {regions:?}");
    }
}
