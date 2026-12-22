//! The Watcher allocates nothing per packet (only a note on a new or
//! changed incident allocates its text).

use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::Cell;

use bitfrost_core::parse::{self, linktype, tcpflag};
use bitfrost_core::pktgen::{self, Eth, Ip, Proto};
use bitfrost_core::watch::{Watch, WatchConfig};
use bitfrost_core::watchgen;

struct Counting;

thread_local! {
    static COUNT: Cell<bool> = const { Cell::new(false) };
    static ALLOCS: Cell<u64> = const { Cell::new(0) };
}

unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, l: Layout) -> *mut u8 {
        if COUNT.with(|c| c.get()) {
            ALLOCS.with(|a| a.set(a.get() + 1));
        }
        // SAFETY: forwarding to the system allocator.
        unsafe { System.alloc(l) }
    }
    unsafe fn dealloc(&self, p: *mut u8, l: Layout) {
        // SAFETY: forwarding to the system allocator.
        unsafe { System.dealloc(p, l) }
    }
}

#[global_allocator]
static A: Counting = Counting;

const S: u64 = 1_000_000_000;

#[test]
fn no_allocation_per_packet() {
    let r = [0x50, 0xc7, 0xbf, 0x5e, 0x10, 0x01];
    let nas = [0x00, 0x11, 0x32, 0x8c, 0x4e, 0x20];
    let gw = [192, 168, 1, 1];
    let nas_ip = [192, 168, 1, 40];
    let mut frames = vec![
        pktgen::arp_request(r, gw, nas_ip),
        pktgen::arp_reply(nas, nas_ip, r, gw),
        pktgen::frame(
            &Eth::new(r, nas),
            Ip::v4([203, 0, 113, 7], nas_ip),
            Proto::Udp {
                sport: 443,
                dport: 50_000,
            },
            b"payload",
        ),
        pktgen::frame(
            &Eth::new(nas, r),
            Ip::v4(nas_ip, gw),
            Proto::Udp {
                sport: 40_000,
                dport: 53,
            },
            &pktgen::dns_query(7, "example.com", 1),
        ),
        pktgen::frame(
            &Eth::new(nas, [0x01, 0, 0x5e, 0, 0, 0xfb]),
            Ip::v4(nas_ip, [224, 0, 0, 251]),
            Proto::Udp {
                sport: 5353,
                dport: 5353,
            },
            &pktgen::mdns_announce("nas", "_smb._tcp.local", "nas.local", nas_ip),
        ),
        pktgen::frame(
            &Eth::new(r, nas),
            Ip::v4(gw, nas_ip),
            Proto::Udp {
                sport: 67,
                dport: 68,
            },
            &pktgen::dhcp_v4_server(5, nas, nas_ip, gw, gw, gw),
        ),
        pktgen::router_adv(
            r,
            [0xfe, 0x80, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1],
            1800,
            None,
            None,
        ),
    ];
    for flags in [
        tcpflag::SYN,
        tcpflag::ACK,
        tcpflag::RST,
        tcpflag::SYN | tcpflag::ACK,
    ] {
        frames.push(pktgen::frame(
            &Eth::new(nas, r),
            Ip::v4(nas_ip, [198, 51, 100, 9]),
            Proto::Tcp {
                sport: 40_000,
                dport: 443,
                flags,
                seq: 1,
                ack: 0,
            },
            b"",
        ));
    }
    let mut w = Watch::new(WatchConfig {
        learn_ns: 5 * S,
        ..WatchConfig::default()
    });
    let mut ts = 0;
    // Learning and warm-up.
    while ts < 30 * S {
        for f in &frames {
            let p = parse::parse(linktype::ETHERNET, f, f.len() as u32).unwrap();
            w.check(&p, ts);
            ts += 1_000_000;
        }
    }
    let _ = w.drain_notes().count();
    COUNT.with(|c| c.set(true));
    for _ in 0..20_000 {
        for f in &frames {
            let p = parse::parse(linktype::ETHERNET, f, f.len() as u32).unwrap();
            w.check(&p, ts);
            ts += 1_000_000;
        }
    }
    COUNT.with(|c| c.set(false));
    let n = ALLOCS.with(|a| a.get());
    assert_eq!(n, 0, "{n} allocations in the steady state");
    assert_eq!(
        w.drain_notes().count(),
        0,
        "benign traffic raised anomalies"
    );
}

/// Unencrypted logins and DNS tunnels: only a packet that gives a note (a
/// new alert, or its update every few seconds) allocates.
#[test]
fn logins_and_tunnels_allocate_only_their_notes() {
    let mut frames: Vec<Vec<u8>> = Vec::new();
    for c in watchgen::logins("demo-user", "not-a-real-password") {
        frames.extend(c.frames.into_iter().map(|f| f.1));
    }
    for c in watchgen::dns() {
        frames.extend(c.frames.into_iter().map(|f| f.1));
    }
    let mut w = Watch::new(WatchConfig {
        learn_ns: 5 * S,
        ..WatchConfig::default()
    });
    let (mut ts, mut notes, mut quiet) = (0, 0u64, 0u64);
    for _ in 0..6 {
        for f in &frames {
            let p = parse::parse(linktype::ETHERNET, f, f.len() as u32).unwrap();
            ALLOCS.with(|a| a.set(0));
            COUNT.with(|c| c.set(true));
            w.check(&p, ts);
            COUNT.with(|c| c.set(false));
            let n = ALLOCS.with(|a| a.get());
            let got = w.drain_notes().count() as u64;
            assert!(n == 0 || got > 0, "{n} allocations without a note");
            notes += got;
            quiet += u64::from(got == 0);
            ts += 1_000_000;
        }
    }
    assert!(notes > 20 && quiet > 10_000, "{notes} notes, {quiet} quiet");
}
