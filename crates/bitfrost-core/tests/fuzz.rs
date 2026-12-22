//! Property-based fuzzing (SPEC 10): the parser, the classifier and the
//! payload analysis must never panic, whatever the input.

use bitfrost_core::classifier::{Classifier, Config, RawPacket};
use bitfrost_core::parse::{LinkDir, linktype, parse};
use bitfrost_core::pktgen::{self, Eth, Ip, Proto};
use bitfrost_core::{Rng, entropy};
use proptest::prelude::*;

const LINKTYPES: [u32; 9] = [
    linktype::ETHERNET,
    linktype::RAW,
    linktype::IPV4,
    linktype::IPV6,
    linktype::LINUX_SLL,
    linktype::LINUX_SLL2,
    linktype::NULL,
    linktype::LOOP,
    12345,
];

fn small_classifier() -> Classifier {
    Classifier::new(Config {
        flow_slots: 256,
        ..Default::default()
    })
}

/// A valid frame of some kind, used as a seed for mutation.
fn seed_frame(kind: u8, payload: &[u8]) -> Vec<u8> {
    let eth = Eth {
        vlan: if kind & 8 != 0 { vec![10] } else { vec![] },
        ..Default::default()
    };
    let v4 = Ip::v4([192, 168, 0, 2], [10, 1, 2, 3]);
    let v6 = Ip::v6(
        [0xfe, 0x80, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1],
        [0xff, 2, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0xfb],
    );
    match kind % 7 {
        0 => pktgen::frame(
            &eth,
            v4,
            Proto::Tcp {
                sport: 1,
                dport: 443,
                flags: 0x12,
                seq: 1,
                ack: 2,
            },
            payload,
        ),
        1 => pktgen::frame(
            &eth,
            v6,
            Proto::Udp {
                sport: 5353,
                dport: 5353,
            },
            payload,
        ),
        2 => pktgen::frame(&eth, v4, Proto::Icmp { ty: 8, code: 0 }, payload),
        3 => pktgen::frame(&eth, v6, Proto::Icmpv6 { ty: 135, code: 0 }, payload),
        4 => pktgen::arp_request([2, 0, 0, 0, 0, 1], [10, 0, 0, 1], [10, 0, 0, 2]),
        5 => pktgen::frame(&eth, v4, Proto::Raw(50), payload),
        _ => pktgen::frame(
            &eth,
            v6,
            Proto::Tcp {
                sport: 22,
                dport: 2222,
                flags: 0x18,
                seq: 9,
                ack: 9,
            },
            payload,
        ),
    }
}

proptest! {
    #![proptest_config(ProptestConfig { cases: 4000, ..ProptestConfig::default() })]

    #[test]
    fn parser_never_panics_on_random_bytes(lt in 0usize..LINKTYPES.len(), data in proptest::collection::vec(any::<u8>(), 0..1600), wire in any::<u32>()) {
        let _ = parse(LINKTYPES[lt], &data, wire);
        let mut c = small_classifier();
        let _ = c.process(&RawPacket { ts_ns: 1, linktype: LINKTYPES[lt], data: &data, wire_len: wire, dir: LinkDir::Unknown, source_id: 0 }, &mut |_| {});
    }

    #[test]
    fn parser_never_panics_on_mutated_frames(
        kind in any::<u8>(),
        payload in proptest::collection::vec(any::<u8>(), 0..600),
        flips in proptest::collection::vec((any::<usize>(), any::<u8>()), 0..12),
        cut in any::<usize>(),
    ) {
        let mut f = seed_frame(kind, &payload);
        for (pos, val) in flips {
            let n = f.len();
            f[pos % n] = val;
        }
        let cut = cut % (f.len() + 1);
        let f = &f[..cut];
        if let Ok(p) = parse(linktype::ETHERNET, f, f.len() as u32) {
            // The payload is always a sub-slice of the input.
            prop_assert!(p.payload.len() <= f.len());
        }
        let mut c = small_classifier();
        for i in 0..3 {
            let _ = c.process(&RawPacket { ts_ns: i, linktype: linktype::ETHERNET, data: f, wire_len: f.len() as u32, dir: LinkDir::Out, source_id: 1 }, &mut |_| {});
        }
    }

    #[test]
    fn entropy_never_panics_and_is_bounded(data in proptest::collection::vec(any::<u8>(), 0..3000)) {
        let v = entropy::analyze(&data);
        prop_assert!(v.bits >= 0.0 && v.bits <= 8.0001);
        prop_assert!(entropy::shannon(&data) <= 8.0001);
    }
}

#[test]
fn unmodified_seed_frames_parse_cleanly() {
    let mut rng = Rng::new(1);
    for kind in 0..16u8 {
        let payload = pktgen::random(100, &mut rng);
        let f = seed_frame(kind, &payload);
        let p = parse(linktype::ETHERNET, &f, f.len() as u32).unwrap();
        assert!(!p.truncated, "kind {kind}");
    }
}

// ---- M2: application layer parsers -------------------------------------

use bitfrost_core::app::{self, dhcp, dns, ftp, http, nfs, quic, smb, tls, vpn};
use bitfrost_core::{Collect, l7, snap};

/// Valid application payloads to mutate.
fn l7_seed(kind: u8, rng: &mut Rng) -> Vec<u8> {
    match kind % 14 {
        0 => pktgen::dns_response_cname(1, "a.example", "b.example", [1, 2, 3, 4]),
        1 => pktgen::mdns_announce("Printer", "_ipp._tcp.local", "print.local", [10, 0, 0, 9]),
        2 => pktgen::nbns_register("PC1", 0, [10, 0, 0, 2]),
        3 => pktgen::tls_record(&pktgen::client_hello_msg(
            &pktgen::HelloSpec::chrome_like("x.example", true),
            rng,
        )),
        4 => pktgen::tls_record(&pktgen::server_hello_msg(0x0304, rng)),
        5 => pktgen::quic_client_initials(
            quic::V1,
            &[1; 8],
            &pktgen::HelloSpec::chrome_quic("q.example"),
            1,
            rng,
        )
        .remove(0),
        6 => pktgen::smb::compound_create_read(1, 1, "a\\b.txt"),
        7 => pktgen::smb::tree_connect_req(1, "\\\\s\\x"),
        8 => pktgen::nfs::v3_lookup_call(1, &[1; 32], "file"),
        9 => pktgen::nfs::record(&pktgen::nfs::v4_open_call(1, &["a"], "b", 3)),
        10 => pktgen::dhcp_v4(3, [2; 6], Some("pc"), Some("v"), [0; 4]),
        11 => b"NOTIFY * HTTP/1.1\r\nNT: urn:schemas-upnp-org:device:X:1\r\nSERVER: s\r\n\r\n"
            .to_vec(),
        12 => b"--server\0--sender\0-v\0.\0mod/dir\0\0".to_vec(),
        _ => pktgen::ike_v2(34, true),
    }
}

fn mutate(mut d: Vec<u8>, ops: &[(u16, u8)], cut: u16) -> Vec<u8> {
    for &(pos, val) in ops {
        if !d.is_empty() {
            let i = pos as usize % d.len();
            d[i] = val;
        }
    }
    let n = cut as usize % (d.len() + 1);
    d.truncate(d.len().max(1).min(n.max(d.len() / 4)));
    d
}

/// Every parser on the same bytes; none may panic.
fn all_parsers(d: &[u8]) {
    let _ = dns::parse(d);
    let _ = dns::parse_nbns(d).map(|m| dns::nbns_summary(&m));
    if let Some(m) = dns::parse(d) {
        let _ = dns::summary(&m);
        let _ = dns::mdns_names(&m);
    }
    if let Some(ch) = tls::parse_client_hello(d.get(5..).unwrap_or(&[])) {
        let _ = tls::ja4(&ch, false);
        let _ = tls::summary(&ch);
    }
    let _ = tls::parse_client_hello(d);
    let _ = tls::parse_server_hello(d);
    let mut hb = tls::HelloBuf::default();
    let half = d.len() / 2;
    hb.push(0, &d[..half], half);
    hb.push(half as u32, &d[half..], d.len() - half);
    let mut scratch = [0u8; quic::MAX_PACKET];
    let _ = quic::parse_long(d);
    let _ = quic::decrypt_initial(d, &[1; 8], true, &mut scratch);
    let mut cb = quic::CryptoBuf::default();
    quic::crypto_frames(d, |o, x| cb.push(o, x));
    let _ = tls::parse_client_hello(cb.prefix());
    if let Some(h) = http::parse(d) {
        let _ = http::url(&h);
        let _ = http::ssdp_summary(&h);
        let _ = http::response_summary(&h);
    }
    let _ = dhcp::parse_v4(d).map(|m| dhcp::summary(&m));
    let _ = dhcp::parse_v6(d).map(|m| dhcp::summary(&m));
    let _ = vpn::wireguard(d, d.len() as u32);
    let _ = vpn::ike(d, false);
    let _ = vpn::ike(d, true);
    let _ = vpn::openvpn(d);
    let mut s = smb::SmbState::default();
    let mut ev = Vec::new();
    s.segment(d, &mut ev);
    s.segment(d, &mut ev);
    let mut n = nfs::NfsState::default();
    let mut files = Vec::new();
    n.tcp_segment(d, &mut files);
    n.message(d, &mut files);
    let mut f = ftp::FtpState::default();
    let mut tr = Vec::new();
    f.client(d, &mut tr);
    let _ = ftp::banner(d);
    let _ = ftp::rsync_args(d, &mut None);
    let _ = dns::netbios_name(&String::from_utf8_lossy(d));
    let _ = app::rd::utf16le(d, 300);
}

const L7S: [u8; 20] = [
    l7::UNKNOWN,
    l7::DNS,
    l7::TLS,
    l7::QUIC,
    l7::SSH,
    l7::WIREGUARD,
    l7::IPSEC,
    l7::OPENVPN,
    l7::HTTP,
    l7::MDNS,
    l7::SSDP,
    l7::DHCP,
    l7::DOT,
    l7::SMB,
    l7::NETBIOS,
    l7::LLMNR,
    l7::FTP,
    l7::NFS,
    l7::RSYNC,
    l7::NTP,
];

const PORTS: [u16; 16] = [
    53, 443, 22, 80, 5353, 1900, 67, 547, 137, 5355, 445, 2049, 21, 873, 500, 4500,
];

proptest! {
    #![proptest_config(ProptestConfig::with_cases(3000))]

    #[test]
    fn app_parsers_never_panic_on_random_bytes(d in proptest::collection::vec(any::<u8>(), 0..1600)) {
        all_parsers(&d);
    }

    #[test]
    fn app_parsers_never_panic_on_mutated_seeds(
        kind in any::<u8>(),
        seed in any::<u64>(),
        ops in proptest::collection::vec((any::<u16>(), any::<u8>()), 0..12),
        cut in any::<u16>(),
    ) {
        let mut rng = Rng::new(seed);
        let d = mutate(l7_seed(kind, &mut rng), &ops, cut);
        all_parsers(&d);
    }

    /// The engine with arbitrary protocol verdicts, directions and lengths.
    #[test]
    fn engine_never_panics(
        packets in proptest::collection::vec(
            (any::<u8>(), any::<u8>(), any::<bool>(), any::<bool>(), any::<u32>(), any::<u8>(), any::<u64>(),
             proptest::collection::vec((any::<u16>(), any::<u8>()), 0..6), any::<u16>()),
            1..24),
    ) {
        let mut e = app::Engine::new();
        let mut notes = Vec::new();
        let mut rng = Rng::new(1);
        for (i, (l7i, port, tcp, client, seq, kind, seed, ops, cut)) in packets.into_iter().enumerate() {
            let mut r2 = Rng::new(seed);
            let d = mutate(l7_seed(kind, &mut r2), &ops, cut);
            let wire = d.len() as u32 + (rng.below(3) * 700);
            let ctx = app::Ctx {
                ts_ns: i as u64 * 1000,
                flow_id: (i % 3) as u32,
                l7: L7S[l7i as usize % L7S.len()],
                tcp,
                sport: PORTS[port as usize % PORTS.len()],
                dport: 40000,
                seq,
                payload: &d,
                payload_len: wire,
                from_client: client,
                out: !client,
                dir_pkts: i as u32 + 1,
                opened: true,
                remote_ip: [10; 16],
                v6: i % 2 == 0,
            };
            notes.clear();
            e.inspect(&ctx, &mut notes);
        }
    }

    /// The snaplen BPF program and its Rust mirror agree, and the program
    /// never drops a packet (returns 0).
    #[test]
    fn snap_bpf_matches_policy(kind in any::<u8>(), seed in any::<u64>(),
                               ops in proptest::collection::vec((any::<u16>(), any::<u8>()), 0..8), cut in any::<u16>()) {
        let mut rng = Rng::new(seed);
        let payload = l7_seed(kind, &mut rng);
        let f = mutate(seed_frame(kind / 14, &payload), &ops, cut);
        for lt in [linktype::ETHERNET, linktype::RAW] {
            let data: &[u8] = if lt == linktype::RAW { f.get(14..).unwrap_or(&[]) } else { &f };
            let prog = snap::bpf_program(lt, 512);
            let got = snap::run_bpf(&prog, data);
            prop_assert_eq!(got, snap::snap_policy(lt, data, 512));
            prop_assert!(got >= 512);
        }
    }

    /// Whole classifier with L7 payloads, truncated as a snaplen would.
    #[test]
    fn classifier_with_l7_payloads(items in proptest::collection::vec((any::<u8>(), any::<u64>(), any::<u16>()), 1..40)) {
        let mut c = small_classifier();
        let mut out = Collect::default();
        for (i, (kind, seed, cut)) in items.into_iter().enumerate() {
            let mut rng = Rng::new(seed);
            let f = seed_frame(kind / 14, &l7_seed(kind, &mut rng));
            let keep = (cut as usize % (f.len() + 1)).max(14.min(f.len()));
            let _ = c.process_with(&RawPacket { ts_ns: i as u64 * 1000, linktype: linktype::ETHERNET, data: &f[..keep], wire_len: f.len() as u32, dir: LinkDir::Unknown, source_id: 0 }, &mut out);
        }
        for r in &out.flows {
            prop_assert!(r.name().len() <= bitfrost_core::event::FLOW_NAME_MAX);
        }
    }
}
