//! Routed-subnet fixtures (rc8): a host on one private subnet that reaches
//! another private subnet through the router, with a long, busy SSH session
//! to a host there. Every packet of a routed host arrives with the router's
//! MAC; it must still be its own host, keyed by address, and never become
//! the gateway or its label.
//!
//! Addresses: the on-link subnet is 172.16.10.0/24 (this host .5, a NAS
//! .20, a workstation .30, the gateway .254), the routed subnet
//! 172.16.20.0/24 (an SSH server .33, a web server .40). A private subnet
//! cannot come from a documentation range, so both are RFC 1918 ranges no
//! real setup of this project uses; the Internet peers are from the
//! documentation ranges (RFC 5737) and every MAC is from the documentation
//! block 00:00:5e:00:53:xx (RFC 7042).

use bitfrost_core::parse::tcpflag;
use bitfrost_core::pktgen::{self, Eth, Ip, Proto};

use crate::fixtures::Frame;
use crate::mirror::Gen;

const S: u64 = 1_000_000_000;

/// This host (host mode: the capture interface's address).
pub const ME: [u8; 4] = [172, 16, 10, 5];
pub const ME_MAC: [u8; 6] = [0x00, 0x00, 0x5e, 0x00, 0x53, 0x05];
/// The router: the default route's gateway.
pub const GW: [u8; 4] = [172, 16, 10, 254];
pub const GW_MAC: [u8; 6] = [0x00, 0x00, 0x5e, 0x00, 0x53, 0xfe];
/// An on-link NAS and workstation.
pub const NAS: [u8; 4] = [172, 16, 10, 20];
pub const NAS_MAC: [u8; 6] = [0x00, 0x00, 0x5e, 0x00, 0x53, 0x14];
pub const WS: [u8; 4] = [172, 16, 10, 30];
pub const WS_MAC: [u8; 6] = [0x00, 0x00, 0x5e, 0x00, 0x53, 0x1e];
/// Hosts behind the router (another private subnet).
pub const SSH: [u8; 4] = [172, 16, 20, 33];
pub const WEB: [u8; 4] = [172, 16, 20, 40];
pub const LINK_NET: &str = "172.16.10.0/24";
pub const ROUTED_NET: &str = "172.16.20.0/24";
/// SSH data packets per second and direction.
pub const SSH_PPS: u32 = 20;

/// The frames of `seconds` of traffic as this host's interface (or a
/// mirror port of its switch) sees them.
pub fn capture(seconds: u64) -> Vec<Frame> {
    let mut f = Gen {
        out: Vec::new(),
        t: 0,
        seq: 5000,
        mgmt: 0,
    };
    // The SSH session starts with a handshake through the router.
    f.tcp(ME, ME_MAC, SSH, GW_MAC, 22);
    let nets: [[u8; 3]; 3] = [[192, 0, 2], [198, 51, 100], [203, 0, 113]];
    for sec in 0..seconds {
        f.t = sec * S + 10_000_000;
        // ARP for the gateway now and then (this host and the workstation).
        if sec % 10 == 0 {
            f.push(pktgen::arp_request(ME_MAC, ME, GW));
            f.push(pktgen::arp_reply(GW_MAC, GW, ME_MAC, ME));
            f.push(pktgen::arp_request(WS_MAC, WS, GW));
            f.push(pktgen::arp_reply(GW_MAC, GW, WS_MAC, WS));
        }
        // The busy SSH session: both directions through the router MAC.
        for _ in 0..SSH_PPS {
            ssh_pair(&mut f);
        }
        // A new Internet peer every second, through the router.
        let n = nets[sec as usize % 3];
        let peer = [n[0], n[1], n[2], 1 + (sec * 37 % 250) as u8];
        f.tcp(ME, ME_MAC, peer, GW_MAC, 443);
        // On-link traffic: the NAS, the workstation's Internet use.
        if sec % 2 == 0 {
            f.tcp(ME, ME_MAC, NAS, NAS_MAC, 445);
        }
        if sec % 3 == 0 {
            let p = [203, 0, 113, 200 + (sec % 50) as u8];
            f.tcp(WS, WS_MAC, p, GW_MAC, 443);
        }
        // The other routed host, and DNS on the router itself.
        if sec % 5 == 0 {
            f.tcp(ME, ME_MAC, WEB, GW_MAC, 80);
            f.tcp(ME, ME_MAC, GW, GW_MAC, 53);
        }
    }
    f.out
}

/// One SSH data packet each way.
fn ssh_pair(f: &mut Gen) {
    let eth = Eth::new(ME_MAC, GW_MAC);
    let ip = Ip::v4(ME, SSH);
    let seq = f.seq;
    f.seq = f.seq.wrapping_add(64);
    let out = Proto::Tcp {
        sport: 50022,
        dport: 22,
        flags: tcpflag::ACK | tcpflag::PSH,
        seq,
        ack: 1,
    };
    f.push(pktgen::frame(&eth, ip, out, &[0x5a; 64]));
    let back = Proto::Tcp {
        sport: 22,
        dport: 50022,
        flags: tcpflag::ACK | tcpflag::PSH,
        seq: 1,
        ack: seq.wrapping_add(64),
    };
    f.push(pktgen::frame(
        &eth.reversed(),
        ip.reversed(),
        back,
        &[0xa5; 96],
    ));
}

#[cfg(test)]
mod tests {
    use super::*;
    use bitfrost_core::classifier::{Classifier, Config, RawPacket};
    use bitfrost_core::netmodel::{Active, Cidr, NetSnapshot, Vantage};
    use bitfrost_core::parse::LinkDir;
    use bitfrost_core::watch::{self, Detector};
    use bitfrost_core::{StrKind, StringEvent};
    use std::net::IpAddr;

    #[derive(Default)]
    struct Notes(Vec<String>);

    impl bitfrost_core::Output for Notes {
        fn string(&mut self, s: StringEvent) {
            if s.kind == StrKind::Anomaly {
                self.0.push(s.text);
            }
        }
    }

    fn v4(a: [u8; 4]) -> [u8; 16] {
        let mut k = [0u8; 16];
        k[..4].copy_from_slice(&a);
        k
    }

    /// Host mode (`mirror` false: the interface has this host's address,
    /// its prefix and default route) or a mirror port (no address).
    fn run(mirror: bool) -> (NetSnapshot, Vec<String>) {
        run_learning(mirror, 20)
    }

    fn run_learning(mirror: bool, learn_s: u64) -> (NetSnapshot, Vec<String>) {
        let mut cfg = Config::default();
        cfg.watch.learn_ns = learn_s * S;
        run_with(if mirror { Run::Mirror } else { Run::Host }, cfg)
    }

    #[derive(Clone, Copy, PartialEq, Debug)]
    enum Run {
        Host,
        Mirror,
        Replay,
    }

    fn run_with(how: Run, cfg: Config) -> (NetSnapshot, Vec<String>) {
        let mut c = Classifier::new(cfg);
        if how == Run::Replay {
            // A replay: no interface (Classifier::new already is one).
        } else if how == Run::Mirror {
            c.set_vantage(Vantage::Interface, &[]);
        } else {
            c.set_vantage(Vantage::Interface, &[IpAddr::from(ME)]);
            c.set_local_addrs([IpAddr::from(ME)]);
            c.set_iface_nets(vec![Cidr::parse(LINK_NET).unwrap()], vec![IpAddr::from(GW)]);
        }
        let mut out = Notes::default();
        for fr in capture(90) {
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
        (c.net.snapshot(), out.0)
    }

    fn detectors(notes: &[String]) -> Vec<Detector> {
        notes
            .iter()
            .filter_map(|n| watch::decode(n))
            .map(|v| v.det)
            .collect()
    }

    /// The routing table's gateway keeps its own address and MAC; the SSH
    /// server behind it is LAN (private) but not on the link; nothing is
    /// an ARP spoof.
    #[test]
    fn host_mode_keeps_routed_hosts_apart_from_the_gateway() {
        let (s, notes) = run(false);
        assert_eq!(s.active, Active::Host);
        let g = &s.gateways[0];
        assert!(g.route && !g.forced, "{g:?}");
        assert_eq!(g.ips, vec![IpAddr::from(GW)]);
        assert_eq!(g.mac, Some(GW_MAC));
        assert!(g.arp, "the ARP binding names its MAC");
        assert!(s.nets.is_on_link(&v4(NAS), false));
        assert!(s.nets.is_on_link(&v4(GW), false));
        assert!(!s.nets.is_on_link(&v4(SSH), false));
        assert!(!s.nets.is_on_link(&v4(WEB), false));
        assert!(s.nets.is_local(&v4(SSH), false), "a private subnet is LAN");
        let d = detectors(&notes);
        assert!(!d.contains(&Detector::ArpSpoof), "{notes:?}");
        assert!(!d.contains(&Detector::NewDevice), "{notes:?}");
    }

    /// The same traffic on a mirror port: the gateway is inferred with its
    /// own address (ARP binding), the on-link subnet is inferred from the
    /// hosts that send from one address, the routed one is not.
    #[test]
    fn mirror_mode_infers_the_gateway_and_the_link() {
        let (s, notes) = run(true);
        assert_eq!(s.active, Active::Mirror);
        assert_eq!(s.gateways.len(), 1, "{:?}", s.gateways);
        let g = &s.gateways[0];
        assert_eq!(g.mac, Some(GW_MAC));
        assert_eq!(g.ips, vec![IpAddr::from(GW)], "never a routed host");
        assert!(!g.forced && !g.route && g.arp, "{g:?}");
        assert_eq!(s.nets.on_link, vec![Cidr::parse(LINK_NET).unwrap()]);
        assert!(!s.nets.is_on_link(&v4(SSH), false));
        assert!(s.nets.is_on_link(&v4(WS), false));
        let d = detectors(&notes);
        assert!(!d.contains(&Detector::ArpSpoof), "{notes:?}");
        assert!(!d.contains(&Detector::NewDevice), "{notes:?}");
    }

    /// Without a learning period every MAC is a new device. The router's
    /// first frames come from the SSH server behind it: the new device is
    /// the router's MAC, never paired with the routed address.
    #[test]
    fn a_new_router_mac_is_never_paired_with_a_routed_address() {
        let (_, notes) = run_learning(false, 0);
        let new: Vec<watch::NoteView<'_>> = notes
            .iter()
            .filter_map(|n| watch::decode(n))
            .filter(|n| n.det == Detector::NewDevice)
            .collect();
        let gw = new
            .iter()
            .find(|n| n.culprit().and_then(|c| c.mac) == Some(GW_MAC))
            .expect("the router's MAC is a new device");
        let ip = gw.culprit().and_then(|c| c.ip);
        assert!(ip.is_none_or(|(a, _)| a == v4(GW)), "{gw:?}");
        for n in &new {
            let c = n.culprit().unwrap();
            assert!(
                c.ip.is_none_or(|(a, _)| a != v4(SSH) && a != v4(WEB)),
                "{n:?}"
            );
        }
        assert!(!new.iter().any(|n| n.det == Detector::ArpSpoof));
    }

    /// A device note: detector, MAC, address.
    type DeviceNote = (Detector, Option<[u8; 6]>, Option<[u8; 16]>);

    /// The device notes of a run.
    fn device_notes(notes: &[String]) -> Vec<DeviceNote> {
        notes
            .iter()
            .filter_map(|n| watch::decode(n))
            .filter(|n| matches!(n.det, Detector::NewDevice | Detector::Return))
            .map(|n| {
                let ip = n
                    .field("ip")
                    .and_then(|s| watch::parse_ip(&s))
                    .map(|(a, _)| a);
                let mac = n
                    .field("mac")
                    .or_else(|| n.field("device-mac"))
                    .and_then(|s| watch::parse_mac(&s));
                (n.det, mac, ip)
            })
            .collect()
    }

    /// Watcher warm-up (rc9): on a mirror port and in a replay the on-link
    /// networks are not known in the first second. The router's first
    /// frames come from the routed SSH server; they are not judged, so no
    /// new device or return names a routed address – and the devices are
    /// still found once the networks are known.
    #[test]
    fn warm_up_judges_no_address_before_the_link_is_known() {
        for how in [Run::Mirror, Run::Replay] {
            // No learning period: every MAC is new.
            let mut cfg = Config::default();
            cfg.watch.learn_ns = 0;
            let (s, notes) = run_with(how, cfg);
            assert!(
                !s.nets.on_link.is_empty(),
                "{how:?}: the link becomes known"
            );
            let d = device_notes(&notes);
            for (det, mac, ip) in &d {
                assert!(
                    ip.is_none_or(|a| a != v4(SSH) && a != v4(WEB)),
                    "{how:?}: {det:?} {mac:?} paired with a routed address"
                );
            }
            let new_gw = d
                .iter()
                .find(|(det, mac, _)| *det == Detector::NewDevice && *mac == Some(GW_MAC));
            assert!(
                new_gw.is_some(),
                "{how:?}: the router is still a new device: {d:?}"
            );
            assert!(
                d.iter().any(|(det, mac, ip)| *det == Detector::NewDevice
                    && *mac == Some(ME_MAC)
                    && *ip == Some(v4(ME))),
                "{how:?}: an on-link device keeps its address: {d:?}"
            );

            // A device known from an earlier run returns (absent since the
            // capture began): the return waits for a judged packet (here
            // the router's ARP reply) and never names the SSH server.
            let mut cfg = Config::default();
            cfg.watch.learn_ns = 0;
            cfg.watch.remembered = vec![GW_MAC];
            cfg.watch.ret.absent_ns = 1;
            let (_, notes) = run_with(how, cfg);
            let ret: Vec<_> = device_notes(&notes)
                .into_iter()
                .filter(|(det, mac, _)| *det == Detector::Return && *mac == Some(GW_MAC))
                .collect();
            assert!(!ret.is_empty(), "{how:?}: the router returns");
            for r in &ret {
                assert!(
                    r.2.is_none_or(|a| a == v4(GW)),
                    "{how:?}: return names {:?}",
                    r.2
                );
            }
        }
    }

    /// `--local-net` makes the link known from the first packet: nothing
    /// waits.
    #[test]
    fn local_net_ends_the_warm_up_at_once() {
        let mut cfg = Config::default();
        cfg.watch.capture.local_nets = vec![Cidr::parse(LINK_NET).unwrap()];
        let c = Classifier::new(cfg);
        assert!(c.net.link_known());
        assert!(!c.net.is_on_link(&v4(SSH), false));
        assert!(!Classifier::new(Config::default()).net.link_known());
    }
}
