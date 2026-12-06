//! Mirror-port fixtures (rc7): captures as a switch SPAN port delivers them
//! – the traffic of other hosts on a backbone, with or without the capture
//! host itself. All addresses are private (RFC 1918) or from the
//! documentation ranges (RFC 5737); MACs are locally administered.
//!
//! The backbone is 10.20.0.0/24: hosts 10.20.0.11–18, gateway 10.20.0.1
//! (and a second uplink 10.20.0.2), Internet peers in 198.51.100.0/24 and
//! 203.0.113.0/24.

use bitfrost_core::parse::{linktype, tcpflag};
use bitfrost_core::pktgen::{self, Eth, Ip, Proto};

use crate::fixtures::{Frame, T0_NS};

const S: u64 = 1_000_000_000;

pub const GW1: [u8; 4] = [10, 20, 0, 1];
pub const GW2: [u8; 4] = [10, 20, 0, 2];
pub const GW1_MAC: [u8; 6] = [0x02, 0x00, 0x5e, 0x20, 0x00, 0x01];
pub const GW2_MAC: [u8; 6] = [0x02, 0x00, 0x5e, 0x20, 0x00, 0x02];
/// The management address of the capture host (quiet variant).
pub const MGMT: [u8; 4] = [10, 20, 0, 250];
pub const MGMT_MAC: [u8; 6] = [0x02, 0x00, 0x5e, 0x20, 0x00, 0xfa];
/// The capture host's address that never appears on the mirror port.
pub const CAPTURE_HOST: [u8; 4] = [10, 20, 9, 9];
/// An admin workstation that logs in to the management address.
const ADMIN: [u8; 4] = [10, 20, 0, 40];
const ADMIN_MAC: [u8; 6] = [0x02, 0x00, 0x5e, 0x20, 0x00, 0x28];
pub const HOSTS: usize = 8;

pub fn host(i: usize) -> [u8; 4] {
    [10, 20, 0, 11 + i as u8]
}

pub fn host_mac(i: usize) -> [u8; 6] {
    [0x02, 0x00, 0x5e, 0x20, 0x00, 0x0b + i as u8]
}

/// What the fixture contains.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// Backbone traffic through one gateway; the capture host never appears.
    Backbone,
    /// As `Backbone`, and an admin's SSH session to the management address
    /// in about `permille` per mille of the packets.
    Management { permille: u32 },
    /// Two uplinks: 198.51.100.0/24 through 10.20.0.1, 203.0.113.0/24
    /// through 10.20.0.2.
    TwoGateways,
    /// Only LAN-internal traffic (file shares, printing): no gateway.
    LanOnly,
}

/// The frames of `seconds` of mirrored traffic. `late_host` adds a ninth
/// host that only appears after `late_host` seconds (a new device).
pub fn capture(kind: Kind, seconds: u64, late_host: Option<u64>) -> Vec<Frame> {
    let mut f = Gen {
        out: Vec::new(),
        t: 0,
        seq: 1000,
        mgmt: 0,
    };
    let lan_only = kind == Kind::LanOnly;
    let gws: &[([u8; 4], [u8; 6])] = match kind {
        Kind::TwoGateways => &[(GW1, GW1_MAC), (GW2, GW2_MAC)],
        Kind::LanOnly => &[],
        _ => &[(GW1, GW1_MAC)],
    };
    // DHCP: the server (on the gateway) offers a lease with mask and router.
    if !lan_only {
        f.dhcp_offer(host(0), host_mac(0));
    }
    for sec in 0..seconds {
        f.t = sec * S;
        // The gateways answer an ARP request now and then.
        if sec % 10 == 0 {
            for (i, (ip, mac)) in gws.iter().enumerate() {
                f.push(pktgen::arp_request(host_mac(i), host(i), *ip));
                f.push(pktgen::arp_reply(*mac, *ip, host_mac(i), host(i)));
            }
        }
        let hosts = if late_host.is_some_and(|l| sec >= l) {
            HOSTS + 1
        } else {
            HOSTS
        };
        for h in 0..hosts {
            if lan_only {
                // A file share and a printer on the LAN.
                let peer = (h + 1 + sec as usize) % hosts;
                if peer != h {
                    f.tcp(host(h), host_mac(h), host(peer), host_mac(peer), 445);
                }
                continue;
            }
            // A new Internet peer every second (distinct destinations).
            let (gw_mac, net) = match kind {
                Kind::TwoGateways if h % 2 == 1 => (gws[1].1, [203, 0, 113]),
                _ => (gws[0].1, [198, 51, 100]),
            };
            let peer = [
                net[0],
                net[1],
                net[2],
                1 + ((sec as usize * 7 + h * 13) % 250) as u8,
            ];
            f.tcp(host(h), host_mac(h), peer, gw_mac, 443);
            // Some LAN-internal traffic too.
            if h % 3 == 0 {
                let p = (h + 1) % hosts;
                f.tcp(host(h), host_mac(h), host(p), host_mac(p), 445);
            }
        }
        if let Kind::Management { permille } = kind {
            // The admin's packets up to the wanted share.
            while f.mgmt * 1000 < f.out.len() as u64 * permille as u64 {
                f.tcp_short(ADMIN, ADMIN_MAC, MGMT, MGMT_MAC, 22);
                f.mgmt += 1;
            }
        }
    }
    f.out
}

pub(crate) struct Gen {
    pub(crate) out: Vec<Frame>,
    pub(crate) t: u64,
    pub(crate) seq: u32,
    /// Packets with the management address.
    pub(crate) mgmt: u64,
}

impl Gen {
    pub(crate) fn push(&mut self, data: Vec<u8>) {
        self.t += 1_000_000;
        self.out.push(Frame {
            ts_ns: T0_NS + self.t,
            linktype: linktype::ETHERNET,
            iface: 0,
            data,
        });
    }

    /// A short TCP exchange `a` → `b` (handshake, request, response). The
    /// frame MACs are the next hops: for an Internet peer `b_mac` is the
    /// gateway's.
    pub(crate) fn tcp(
        &mut self,
        a: [u8; 4],
        a_mac: [u8; 6],
        b: [u8; 4],
        b_mac: [u8; 6],
        port: u16,
    ) {
        let eth = Eth::new(a_mac, b_mac);
        let ip = Ip::v4(a, b);
        let sport = 40000 + (self.seq % 20000) as u16;
        let s = self.seq;
        self.seq = self.seq.wrapping_add(7919);
        let syn = Proto::Tcp {
            sport,
            dport: port,
            flags: tcpflag::SYN,
            seq: s,
            ack: 0,
        };
        self.push(pktgen::frame(&eth, ip, syn, &[]));
        let synack = Proto::Tcp {
            sport: port,
            dport: sport,
            flags: tcpflag::SYN | tcpflag::ACK,
            seq: 77,
            ack: s + 1,
        };
        self.push(pktgen::frame(&eth.reversed(), ip.reversed(), synack, &[]));
        let ack = Proto::Tcp {
            sport,
            dport: port,
            flags: tcpflag::ACK | tcpflag::PSH,
            seq: s + 1,
            ack: 78,
        };
        self.push(pktgen::frame(&eth, ip, ack, &[0x17; 64]));
        let resp = Proto::Tcp {
            sport: port,
            dport: sport,
            flags: tcpflag::ACK | tcpflag::PSH,
            seq: 78,
            ack: s + 65,
        };
        self.push(pktgen::frame(
            &eth.reversed(),
            ip.reversed(),
            resp,
            &[0x17; 200],
        ));
    }

    /// One data packet each way of a running session.
    pub(crate) fn tcp_short(
        &mut self,
        a: [u8; 4],
        a_mac: [u8; 6],
        b: [u8; 4],
        b_mac: [u8; 6],
        port: u16,
    ) {
        let eth = Eth::new(a_mac, b_mac);
        let ip = Ip::v4(a, b);
        let p = Proto::Tcp {
            sport: 51022,
            dport: port,
            flags: tcpflag::ACK | tcpflag::PSH,
            seq: self.seq,
            ack: 1,
        };
        self.seq = self.seq.wrapping_add(48);
        self.push(pktgen::frame(&eth, ip, p, &[0x5a; 48]));
    }

    fn dhcp_offer(&mut self, client: [u8; 4], client_mac: [u8; 6]) {
        let payload = pktgen::dhcp_v4_server(2, client_mac, client, GW1, GW1, GW1);
        let eth = Eth::new(GW1_MAC, client_mac);
        let ip = Ip::v4(GW1, client);
        self.push(pktgen::frame(
            &eth,
            ip,
            Proto::Udp {
                sport: 67,
                dport: 68,
            },
            &payload,
        ));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bitfrost_core::classifier::{Classifier, Config, RawPacket};
    use bitfrost_core::netmodel::{
        Active, Cidr, GatewaySpec, Mode, NetConfig, NetSnapshot, Vantage, Why,
    };
    use bitfrost_core::parse::LinkDir;
    use bitfrost_core::watch::{self, Detector};
    use bitfrost_core::{FlowRecord, StrKind, StringEvent};
    use std::net::IpAddr;

    #[derive(Default)]
    struct Out {
        flows: Vec<FlowRecord>,
        notes: Vec<String>,
    }

    impl bitfrost_core::Output for Out {
        fn string(&mut self, s: StringEvent) {
            if s.kind == StrKind::Anomaly {
                self.notes.push(s.text);
            }
        }
        fn flow(&mut self, r: FlowRecord) {
            self.flows.push(r);
        }
    }

    /// Run `frames` through a classifier on an interface with `own`
    /// addresses (None = a replay).
    fn run(
        frames: &[Frame],
        own: Option<&[IpAddr]>,
        net: NetConfig,
        learn_s: u64,
    ) -> (Classifier, Out) {
        let mut cfg = Config::default();
        cfg.watch.capture = net;
        cfg.watch.learn_ns = learn_s * S;
        let mut c = Classifier::new(cfg);
        if let Some(own) = own {
            c.set_vantage(Vantage::Interface, own);
            c.set_local_addrs(own.iter().copied());
        }
        let mut out = Out::default();
        for fr in frames {
            c.process_with(
                &RawPacket {
                    ts_ns: fr.ts_ns,
                    linktype: fr.linktype,
                    data: &fr.data,
                    wire_len: fr.data.len() as u32,
                    dir: LinkDir::Unknown,
                    source_id: 0,
                },
                &mut out,
            );
        }
        (c, out)
    }

    fn ip(a: [u8; 4]) -> IpAddr {
        IpAddr::from(a)
    }

    fn v4(a: [u8; 4]) -> [u8; 16] {
        let mut k = [0u8; 16];
        k[..4].copy_from_slice(&a);
        k
    }

    fn snap(c: &Classifier) -> NetSnapshot {
        c.net.snapshot()
    }

    /// The capture host's own address never appears: mirror mode, no this
    /// host, the gateway inferred with all its evidence, RTT between the
    /// observed pairs, the Watcher on every observed MAC.
    #[test]
    fn mirror_capture_without_the_capture_host() {
        let frames = capture(Kind::Backbone, 60, Some(40));
        let own = [ip(CAPTURE_HOST)];
        let (c, out) = run(&frames, Some(&own), NetConfig::default(), 20);
        let s = snap(&c);
        assert_eq!(s.active, Active::Mirror);
        assert_eq!(s.why, Why::QuietAddress);
        assert_eq!(s.share, Some(0.0));
        assert_eq!(s.gateways.len(), 1, "{:?}", s.gateways);
        let g = &s.gateways[0];
        assert_eq!(g.mac, Some(GW1_MAC));
        assert_eq!(g.ips, vec![ip(GW1)]);
        assert!(g.dhcp && g.arp && !g.forced, "{g:?}");
        assert!(g.off_subnet > 100, "{g:?}");
        // The local network from the DHCP lease and ARP; the Internet stays out.
        assert!(
            s.nets
                .learned
                .contains(&Cidr::parse("10.20.0.0/24").unwrap())
        );
        assert!(s.nets.is_local(&v4(host(3)), false));
        assert!(!s.nets.is_local(&v4([198, 51, 100, 9]), false));
        // RTT is measured between the observed pairs and marked so.
        let measured: Vec<&FlowRecord> = out.flows.iter().filter(|r| r.rtt.samples > 0).collect();
        assert!(!measured.is_empty());
        assert!(measured.iter().all(|r| r.rtt.mirror), "observed pairs only");
        // Flows are oriented LAN host → Internet.
        assert!(
            out.flows
                .iter()
                .any(|r| r.local_ip == v4(host(2)) && r.remote_ip[..3] == [198, 51, 100])
        );
        // The Watcher: the late host is a new device by its MAC; every
        // observed MAC is remembered for the next run.
        let new: Vec<_> = out
            .notes
            .iter()
            .filter_map(|n| watch::decode(n))
            .filter(|v| v.det == Detector::NewDevice)
            .filter_map(|v| v.field("mac").and_then(|m| watch::parse_mac(&m)))
            .collect();
        assert!(!new.is_empty(), "{:?}", out.notes);
        assert!(new.iter().all(|m| *m == host_mac(HOSTS)), "{new:?}");
        let seen: Vec<[u8; 6]> = c.watch.seen_devices().iter().map(|d| d.mac).collect();
        for h in 0..=HOSTS {
            assert!(seen.contains(&host_mac(h)), "host {h} remembered");
        }
        assert!(seen.contains(&GW1_MAC));
    }

    /// A management address that barely appears (about 1 %) is still a
    /// mirror port; at 5 % – or with a lower threshold – it is host mode.
    #[test]
    fn mirror_capture_with_a_quiet_management_address() {
        let own = [ip(MGMT)];
        let frames = capture(Kind::Management { permille: 10 }, 40, None);
        let (c, _) = run(&frames, Some(&own), NetConfig::default(), 120);
        let s = snap(&c);
        assert_eq!(s.active, Active::Mirror, "{s:?}");
        let share = s.share.unwrap();
        assert!(share > 0.002 && share < 0.02, "share {share}");
        assert!(s.gateways.iter().any(|g| g.mac == Some(GW1_MAC)));
        // 5 %: the interface's own traffic – host mode, this host stays.
        let frames = capture(Kind::Management { permille: 50 }, 40, None);
        let (c, _) = run(&frames, Some(&own), NetConfig::default(), 120);
        let s = snap(&c);
        assert_eq!((s.active, s.why), (Active::Host, Why::OwnTraffic), "{s:?}");
        // A configured threshold below the share: host mode as well.
        let frames = capture(Kind::Management { permille: 10 }, 40, None);
        let low = NetConfig {
            mirror_share: 0.002,
            ..NetConfig::default()
        };
        let (c, _) = run(&frames, Some(&own), low, 120);
        assert_eq!(snap(&c).active, Active::Host);
    }

    #[test]
    fn mirror_capture_with_two_gateways() {
        let frames = capture(Kind::TwoGateways, 40, None);
        let (c, _) = run(&frames, Some(&[]), NetConfig::default(), 120);
        let s = snap(&c);
        assert_eq!((s.active, s.why), (Active::Mirror, Why::NoAddress));
        let macs: Vec<_> = s.gateways.iter().filter_map(|g| g.mac).collect();
        assert_eq!(macs.len(), 2, "{:?}", s.gateways);
        assert!(macs.contains(&GW1_MAC) && macs.contains(&GW2_MAC));
        let g2 = s.gateways.iter().find(|g| g.mac == Some(GW2_MAC)).unwrap();
        assert_eq!(g2.ips, vec![ip(GW2)], "the ARP binding names it");
        assert!(g2.arp && !g2.dhcp, "only the first is the DHCP router");
    }

    #[test]
    fn mirror_capture_without_a_gateway() {
        let frames = capture(Kind::LanOnly, 40, None);
        let (c, out) = run(
            &frames,
            Some(&[ip(CAPTURE_HOST)]),
            NetConfig::default(),
            120,
        );
        let s = snap(&c);
        assert_eq!(s.active, Active::Mirror);
        assert!(s.gateways.is_empty(), "{:?}", s.gateways);
        assert!(out.flows.iter().all(|r| r.remote_ip[..3] == [10, 20, 0]));
    }

    #[test]
    fn gateway_and_local_net_overrides() {
        let frames = capture(Kind::TwoGateways, 40, None);
        // --gateway with an address: its MAC from the ARP binding.
        let cfg = NetConfig {
            gateways: vec![GatewaySpec::parse("10.20.0.2").unwrap()],
            ..NetConfig::default()
        };
        let (c, _) = run(&frames, Some(&[]), cfg, 120);
        let s = snap(&c);
        assert_eq!(s.gateways.len(), 1);
        assert_eq!(s.gateways[0].mac, Some(GW2_MAC));
        assert!(s.gateways[0].forced);
        assert_eq!(
            c.watch.config().gateway,
            Some(GW2),
            "the Watcher's gateway too"
        );
        // --gateway with a MAC.
        let cfg = NetConfig {
            gateways: vec![GatewaySpec::Mac(GW1_MAC)],
            ..NetConfig::default()
        };
        let (c, _) = run(&frames, Some(&[]), cfg, 120);
        let g = &snap(&c).gateways;
        assert_eq!((g.len(), g[0].mac, g[0].forced), (1, Some(GW1_MAC), true));
        assert_eq!(g[0].ips, vec![ip(GW1)]);
        // --local-net: exactly these are LAN. Half of the backbone is now
        // "Internet" (10.20.0.16/28 holds hosts .16–.18 only).
        let cfg = NetConfig {
            local_nets: vec![Cidr::parse("10.20.0.0/28").unwrap()],
            ..NetConfig::default()
        };
        let (c, out) = run(&capture(Kind::LanOnly, 40, None), Some(&[]), cfg, 120);
        let s = snap(&c);
        assert!(s.nets.is_local(&v4(host(0)), false));
        assert!(
            !s.nets.is_local(&v4(host(6)), false),
            "10.20.0.17 is outside"
        );
        assert_eq!(s.nets.describe(), vec!["10.20.0.0/28".to_string()]);
        // Flows between the two halves are oriented from the LAN side.
        assert!(
            out.flows
                .iter()
                .any(|r| r.local_ip == v4(host(4)) && r.remote_ip == v4(host(5)))
        );
        assert!(
            !out.flows
                .iter()
                .any(|r| r.local_ip == v4(host(5)) && r.remote_ip == v4(host(4)))
        );
        // --mode host overrides the address test.
        let cfg = NetConfig {
            mode: Mode::Host,
            ..NetConfig::default()
        };
        let (c, _) = run(&frames, Some(&[]), cfg, 120);
        assert_eq!((snap(&c).active, snap(&c).why), (Active::Host, Why::Forced));
    }

    /// Host mode (rc6) is unchanged where the interface's address is in the
    /// traffic; a replay decides by the dominant address.
    #[test]
    fn host_captures_stay_host_mode_and_replays_decide_by_dominance() {
        // The office fixture is recorded on 192.168.1.10.
        let office = crate::fixtures::office(3, 40.0, 1.0);
        let me = [ip([192, 168, 1, 10])];
        let (c, _) = run(&office, Some(&me), NetConfig::default(), 120);
        assert_eq!(
            (snap(&c).active, snap(&c).why),
            (Active::Host, Why::OwnTraffic)
        );
        let (c, _) = run(&office, None, NetConfig::default(), 120);
        assert_eq!(
            (snap(&c).active, snap(&c).why),
            (Active::Host, Why::Dominant)
        );
        let (c, _) = run(
            &capture(Kind::Backbone, 40, None),
            None,
            NetConfig::default(),
            120,
        );
        assert_eq!(
            (snap(&c).active, snap(&c).why),
            (Active::Mirror, Why::NoDominant)
        );
    }

    /// The decision follows the traffic: host traffic first, then the
    /// interface is moved to a mirror port.
    #[test]
    fn the_mode_is_reevaluated_when_traffic_changes() {
        let me = [ip([192, 168, 1, 10])];
        let mut frames = crate::fixtures::office(3, 40.0, 1.0);
        let end = frames.last().unwrap().ts_ns;
        let mut later = capture(Kind::Backbone, 70, None);
        for f in &mut later {
            f.ts_ns += end - T0_NS + S;
        }
        let (c, _) = run(&frames, Some(&me), NetConfig::default(), 120);
        assert_eq!(snap(&c).active, Active::Host);
        frames.extend(later);
        let (c, _) = run(&frames, Some(&me), NetConfig::default(), 120);
        assert_eq!(
            (snap(&c).active, snap(&c).why),
            (Active::Mirror, Why::QuietAddress)
        );
    }

    /// The snapshot reaches the viewer through the shared handle.
    #[test]
    fn the_snapshot_is_published() {
        let frames = capture(Kind::Backbone, 5, None);
        let mut cfg = Config::default();
        cfg.watch.capture = NetConfig::default();
        let mut c = Classifier::new(cfg);
        c.set_vantage(Vantage::Interface, &[]);
        let h = bitfrost_core::netmodel::shared();
        c.set_net_shared(h.clone());
        for fr in &frames {
            c.process(
                &RawPacket {
                    ts_ns: fr.ts_ns,
                    linktype: fr.linktype,
                    data: &fr.data,
                    wire_len: fr.data.len() as u32,
                    dir: LinkDir::Unknown,
                    source_id: 0,
                },
                &mut |_s: StringEvent| {},
            );
        }
        let s = h.lock().unwrap().clone();
        assert!(s.generation > 0);
        assert!(s.mirror());
        assert_eq!(s.gateways.first().and_then(|g| g.mac), Some(GW1_MAC));
    }
}
