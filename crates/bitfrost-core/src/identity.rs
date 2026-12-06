//! Which host is "this host" (rc6).
//!
//! On a live capture the answer comes from the operating system: every
//! address of the capture interface (IPv4 and IPv6) and the gateway of its
//! default route. Traffic never decides it – a busier machine on the same
//! network is not this host because it talks more.
//!
//! Only where the system cannot tell – a pcap replay or the demo – is this
//! host inferred from the flows (the private address that is the local side
//! of the most flows), and it is then marked as inferred wherever it is
//! shown.
//!
//! In mirror mode (rc7, [`crate::netmodel`]) there is no this host at all:
//! the interface only observes other hosts, and nothing is invented.

use std::collections::HashMap;
use std::net::IpAddr;

use crate::event::FlowRecord;

/// What the system says about one capture interface.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct LocalIdentity {
    pub iface: String,
    /// Every address of the interface (all of them are this host).
    pub addrs: Vec<IpAddr>,
    /// Next hops of the interface's default routes (IPv4 and IPv6).
    pub gateways: Vec<IpAddr>,
    pub mac: Option<[u8; 6]>,
    /// The interface's subnets (address and prefix length, rc8): the
    /// on-link networks.
    pub nets: Vec<crate::netmodel::Cidr>,
}

/// Where the shown identity comes from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Origin {
    /// The interface addresses from the operating system.
    System,
    /// Inferred from the traffic (replay, demo).
    Inferred,
    /// Nothing known yet, or mirror mode (no this host).
    None,
}

fn key(ip: &IpAddr) -> ([u8; 16], bool) {
    match ip {
        IpAddr::V4(a) => {
            let mut k = [0u8; 16];
            k[..4].copy_from_slice(&a.octets());
            (k, false)
        }
        IpAddr::V6(a) => (a.octets(), true),
    }
}

fn to_ip(ip: &[u8; 16], v6: bool) -> IpAddr {
    if v6 {
        IpAddr::from(*ip)
    } else {
        IpAddr::from([ip[0], ip[1], ip[2], ip[3]])
    }
}

fn norm(ip: &[u8; 16], v6: bool) -> ([u8; 16], bool) {
    let mut k = [0u8; 16];
    if v6 {
        k = *ip;
    } else {
        k[..4].copy_from_slice(&ip[..4]);
    }
    (k, v6)
}

/// The identity of this host as the viewer shows it.
#[derive(Clone, Debug, Default)]
pub struct ThisHost {
    system: Vec<LocalIdentity>,
    /// Mirror mode: the capture observes other hosts only.
    mirror: bool,
    /// Flows per private local address (for the inference).
    counts: HashMap<([u8; 16], bool), u64>,
}

impl ThisHost {
    pub fn new(system: Vec<LocalIdentity>) -> ThisHost {
        ThisHost {
            system: system.into_iter().filter(|i| !i.addrs.is_empty()).collect(),
            ..ThisHost::default()
        }
    }

    pub fn system(&self) -> &[LocalIdentity] {
        &self.system
    }

    /// Mirror mode on or off (from the capture's [`crate::netmodel`]).
    pub fn set_mirror(&mut self, on: bool) {
        self.mirror = on;
    }

    pub fn mirror(&self) -> bool {
        self.mirror
    }

    fn is_system(&self, ip: &[u8; 16], v6: bool) -> bool {
        let k = norm(ip, v6);
        self.system
            .iter()
            .flat_map(|i| i.addrs.iter())
            .any(|a| key(a) == k)
    }

    /// Count one flow record (call once per new flow).
    pub fn observe(&mut self, r: &FlowRecord) {
        if crate::classifier::is_private(&r.local_ip, r.v6) && r.local_ip.iter().any(|&b| b != 0) {
            *self.counts.entry(norm(&r.local_ip, r.v6)).or_insert(0) += 1;
        }
    }

    pub fn origin(&self) -> Origin {
        if self.mirror {
            Origin::None
        } else if !self.system.is_empty() {
            Origin::System
        } else if self.inferred().is_some() {
            Origin::Inferred
        } else {
            Origin::None
        }
    }

    /// The private address that is the local side of the most flows (ties:
    /// the lower address, so the result is deterministic).
    fn inferred(&self) -> Option<([u8; 16], bool)> {
        self.counts
            .iter()
            .max_by(|a, b| a.1.cmp(b.1).then(b.0.cmp(a.0)))
            .map(|(k, _)| *k)
    }

    /// This host's addresses as shown (system: all interface addresses;
    /// inferred: the one address).
    pub fn addrs(&self) -> Vec<IpAddr> {
        match self.origin() {
            Origin::System => self
                .system
                .iter()
                .flat_map(|i| i.addrs.iter().copied())
                .collect(),
            Origin::Inferred => self
                .inferred()
                .map(|(k, v6)| vec![to_ip(&k, v6)])
                .unwrap_or_default(),
            Origin::None => Vec::new(),
        }
    }

    /// Gateways from the routing table (empty when inferred).
    pub fn gateways(&self) -> Vec<IpAddr> {
        if self.origin() != Origin::System {
            return Vec::new();
        }
        self.system
            .iter()
            .flat_map(|i| i.gateways.iter().copied())
            .collect()
    }

    /// `ip` is this host.
    pub fn is_this(&self, ip: &[u8; 16], v6: bool) -> bool {
        match self.origin() {
            Origin::System => self.is_system(ip, v6),
            Origin::Inferred => self.inferred() == Some(norm(ip, v6)),
            Origin::None => false,
        }
    }

    /// `ip` is a gateway from the routing table.
    pub fn is_gateway(&self, ip: &[u8; 16], v6: bool) -> bool {
        let k = norm(ip, v6);
        self.gateways().iter().any(|g| key(g) == k)
    }
}

/// IPv4 default-route gateways of `iface` from `/proc/net/route` text.
pub fn parse_route_v4(text: &str, iface: &str) -> Vec<IpAddr> {
    let mut v: Vec<(u32, IpAddr)> = text
        .lines()
        .skip(1)
        .filter_map(|l| {
            let f: Vec<&str> = l.split_whitespace().collect();
            if f.len() < 8 || f[0] != iface || f[1] != "00000000" || f[7] != "00000000" {
                return None;
            }
            // Little-endian hex, as the kernel prints it.
            let g = u32::from_str_radix(f[2], 16).ok()?;
            if g == 0 {
                return None;
            }
            let metric = f[6].parse().unwrap_or(0);
            Some((metric, IpAddr::from(g.to_le_bytes())))
        })
        .collect();
    v.sort_by_key(|&(m, _)| m);
    v.into_iter().map(|(_, g)| g).collect()
}

/// IPv6 default-route next hops of `iface` from `/proc/net/ipv6_route`.
pub fn parse_route_v6(text: &str, iface: &str) -> Vec<IpAddr> {
    let mut v: Vec<IpAddr> = Vec::new();
    for l in text.lines() {
        let f: Vec<&str> = l.split_whitespace().collect();
        if f.len() < 10 || f[9] != iface {
            continue;
        }
        let zero = "0".repeat(32);
        if f[0] != zero || f[1] != "00" || f[4] == zero {
            continue;
        }
        let Some(b) = hex16(f[4]) else { continue };
        let ip = IpAddr::from(b);
        if !v.contains(&ip) {
            v.push(ip);
        }
    }
    v
}

fn hex16(s: &str) -> Option<[u8; 16]> {
    if s.len() != 32 {
        return None;
    }
    let mut b = [0u8; 16];
    for (i, x) in b.iter_mut().enumerate() {
        *x = u8::from_str_radix(&s[2 * i..2 * i + 2], 16).ok()?;
    }
    Some(b)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rec(local: [u8; 4], remote: [u8; 4]) -> FlowRecord {
        let mut r = FlowRecord::default();
        r.local_ip[..4].copy_from_slice(&local);
        r.remote_ip[..4].copy_from_slice(&remote);
        r
    }

    fn me() -> LocalIdentity {
        LocalIdentity {
            iface: "eth0".into(),
            addrs: vec!["10.20.30.1".parse().unwrap(), "fd00:1::1".parse().unwrap()],
            gateways: vec!["10.20.30.254".parse().unwrap()],
            mac: Some([0x02, 0, 0, 0, 0, 1]),
            nets: Vec::new(),
        }
    }

    #[test]
    fn the_system_decides_even_when_another_host_talks_more() {
        let mut t = ThisHost::new(vec![me()]);
        // Another machine on the network is far busier (seen in promisc).
        for i in 0..500u32 {
            t.observe(&rec([10, 20, 32, 33], [198, 51, 100, (i % 200) as u8]));
        }
        for _ in 0..3 {
            t.observe(&rec([10, 20, 30, 1], [203, 0, 113, 9]));
        }
        assert_eq!(t.origin(), Origin::System);
        let mut ip = [0u8; 16];
        ip[..4].copy_from_slice(&[10, 20, 30, 1]);
        assert!(t.is_this(&ip, false));
        ip[..4].copy_from_slice(&[10, 20, 32, 33]);
        assert!(!t.is_this(&ip, false), "the busier host is not this host");
        // Every interface address is this host, IPv6 included.
        let v6: [u8; 16] = "fd00:1::1".parse::<std::net::Ipv6Addr>().unwrap().octets();
        assert!(t.is_this(&v6, true));
        assert_eq!(t.addrs().len(), 2);
        assert_eq!(
            t.gateways(),
            vec!["10.20.30.254".parse::<IpAddr>().unwrap()]
        );
        let mut g = [0u8; 16];
        g[..4].copy_from_slice(&[10, 20, 30, 254]);
        assert!(t.is_gateway(&g, false));
    }

    #[test]
    fn replay_is_inferred_and_mirror_mode_has_no_this_host() {
        // Replay: no system identity, the busiest private local side.
        let mut t = ThisHost::new(Vec::new());
        assert_eq!(t.origin(), Origin::None);
        for _ in 0..5 {
            t.observe(&rec([192, 0, 2, 7], [203, 0, 113, 1]));
        }
        for _ in 0..9 {
            t.observe(&rec([10, 0, 0, 5], [203, 0, 113, 1]));
        }
        assert_eq!(t.origin(), Origin::Inferred);
        assert_eq!(t.addrs(), vec!["10.0.0.5".parse::<IpAddr>().unwrap()]);
        assert!(t.gateways().is_empty());
        // Mirror mode (rc7): nothing is this host, nothing is inferred.
        let mut t = ThisHost::new(vec![me()]);
        for _ in 0..300 {
            t.observe(&rec([10, 9, 9, 9], [203, 0, 113, 1]));
        }
        assert_eq!(t.origin(), Origin::System, "host mode: the system decides");
        t.set_mirror(true);
        assert_eq!(t.origin(), Origin::None);
        assert!(t.addrs().is_empty() && t.gateways().is_empty());
        let mut ip = [0u8; 16];
        ip[..4].copy_from_slice(&[10, 9, 9, 9]);
        assert!(!t.is_this(&ip, false));
        ip[..4].copy_from_slice(&[10, 20, 30, 1]);
        assert!(!t.is_this(&ip, false), "not even the interface's address");
        // Back in host mode the system identity returns.
        t.set_mirror(false);
        assert!(t.is_this(&ip, false));
    }

    #[test]
    fn default_routes_from_the_proc_tables() {
        let v4 = "Iface\tDestination\tGateway \tFlags\tRefCnt\tUse\tMetric\tMask\t\tMTU\tWindow\tIRTT\n\
                  eth0\t00000000\tFE1E140A\t0003\t0\t0\t100\t00000000\t0\t0\t0\n\
                  eth0\t001E140A\t00000000\t0001\t0\t0\t100\t00FFFFFF\t0\t0\t0\n\
                  wlan0\t00000000\t0101A8C0\t0003\t0\t0\t600\t00000000\t0\t0\t0\n";
        assert_eq!(
            parse_route_v4(v4, "eth0"),
            vec!["10.20.30.254".parse::<IpAddr>().unwrap()]
        );
        assert!(parse_route_v4(v4, "lo").is_empty());
        let v6 = "00000000000000000000000000000000 00 00000000000000000000000000000000 00 fe800000000000000000000000000001 00000400 00000001 00000000 00000003     eth0\n\
                  fd000001000000000000000000000000 40 00000000000000000000000000000000 00 00000000000000000000000000000000 00000100 00000001 00000000 00000001     eth0\n";
        assert_eq!(
            parse_route_v6(v6, "eth0"),
            vec!["fe80::1".parse::<IpAddr>().unwrap()]
        );
        assert!(parse_route_v6(v6, "wlan0").is_empty());
    }
}
