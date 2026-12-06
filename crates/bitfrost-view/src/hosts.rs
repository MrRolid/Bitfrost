//! Names of hosts for labels: what the probe learned about an address.
//!
//! - Host names announced by the device itself (mDNS A record, DHCP
//!   host name option, NetBIOS) – bound to the announcing side of the flow
//!   record (its MAC and, when it has one, its address).
//! - DNS answers seen on the wire ("name › address" in the ticker string).
//! - MAC addresses of LAN hosts (flow records carry them), so a LAN device
//!   without a name can be labelled with its vendor (OUI).
//!
//! Everything comes from received records and strings; nothing is guessed.
//! Privacy is applied by the caller (`Ui`), not here.

use std::collections::HashMap;

use bitfrost_core::markup::{Piece, SpanKind, pieces};
use bitfrost_core::{FlowRecord, NameKind, StrKind, StringEvent, oui};

/// Upper bound of every map; beyond it the map starts over (rare).
pub const MAX_ENTRIES: usize = 16_384;

type Key = ([u8; 16], bool);

#[derive(Default)]
pub struct HostDir {
    mac_by_ip: HashMap<Key, [u8; 6]>,
    host_by_mac: HashMap<[u8; 6], String>,
    host_by_ip: HashMap<Key, String>,
    dns_by_ip: HashMap<Key, String>,
    /// This host: from the system on a live capture, else inferred; none
    /// in mirror mode.
    pub this_host: bitfrost_core::identity::ThisHost,
    /// Capture mode, local networks and gateways (rc7).
    pub net: bitfrost_core::netmodel::NetSnapshot,
}

/// What a label may say about a host.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum HostName {
    /// Announced by the device (mDNS, DHCP, NetBIOS).
    Host(String),
    /// From a DNS answer.
    Dns(String),
    /// Vendor of the LAN device's MAC.
    Vendor(&'static str),
    /// A randomized MAC: rendered with `watch::randomized_note` (the word
    /// and a "possibly <name>" hint).
    Randomized([u8; 6]),
}

fn usable_mac(m: &[u8; 6]) -> bool {
    *m != [0; 6] && !oui::group(m)
}

fn key(ip: &[u8; 16], v6: bool) -> Key {
    (*ip, v6)
}

fn unspecified(ip: &[u8; 16]) -> bool {
    ip.iter().all(|&b| b == 0)
}

fn insert<K: std::hash::Hash + Eq, V>(m: &mut HashMap<K, V>, k: K, v: V) {
    if m.len() >= MAX_ENTRIES {
        m.clear();
    }
    m.insert(k, v);
}

impl HostDir {
    pub fn new() -> HostDir {
        HostDir::default()
    }

    /// This host's addresses for a label or card: at most three, through
    /// the privacy level, with "inferred" when the system did not tell.
    pub fn this_host_text(&self, ui: &crate::ui::Ui) -> Option<String> {
        let a = self.this_host.addrs();
        if a.is_empty() {
            return None;
        }
        let mut t: Vec<String> = a
            .iter()
            .take(3)
            .map(|ip| ui.render(&bitfrost_core::markup::ip(&ip.to_string())))
            .collect();
        if a.len() > 3 {
            t.push(format!("+{}", a.len() - 3));
        }
        let mut s = t.join(", ");
        if self.this_host.origin() == bitfrost_core::identity::Origin::Inferred {
            s = format!("{s} · {}", ui.t("this-host-inferred"));
        }
        Some(s)
    }

    /// The routing table's gateways, through the privacy level.
    pub fn gateway_text(&self, ui: &crate::ui::Ui) -> Option<String> {
        let g = self.this_host.gateways();
        (!g.is_empty()).then(|| {
            g.iter()
                .map(|ip| ui.render(&bitfrost_core::markup::ip(&ip.to_string())))
                .collect::<Vec<_>>()
                .join(", ")
        })
    }

    /// Take a new snapshot of the capture mode: mirror mode drops this
    /// host, the local networks go to this thread's LAN test.
    pub fn set_net(&mut self, n: bitfrost_core::netmodel::NetSnapshot) {
        self.this_host.set_mirror(n.mirror());
        bitfrost_core::netmodel::set_thread_nets(Some(n.nets.clone()));
        self.net = n;
    }

    /// "mirror port · the interface has no address" (HUD, diag).
    pub fn mode_text(&self, ui: &crate::ui::Ui) -> String {
        use bitfrost_core::netmodel::{Active, Why};
        let mode = match self.net.active {
            Active::Host => ui.t("mode-host"),
            Active::Mirror => ui.t("mode-mirror"),
        };
        let share = match (self.net.why, self.net.share) {
            (Why::QuietAddress | Why::OwnTraffic | Why::Dominant | Why::NoDominant, Some(s)) => {
                format!("{:.1}", s * 100.0)
            }
            _ => "–".to_string(),
        };
        let why = ui.ta(self.net.why.key(), &[("share", share.as_str().into())]);
        format!("{mode} · {why}")
    }

    /// The gateways' addresses (or MACs) through the privacy level, with
    /// "inferred" unless they were given.
    pub fn gateways_text(&self, ui: &crate::ui::Ui) -> Option<String> {
        let g = &self.net.gateways;
        if g.is_empty() {
            return None;
        }
        let names: Vec<String> = g
            .iter()
            .map(|g| match (g.ips.first(), g.mac) {
                (Some(ip), _) => ui.render(&bitfrost_core::markup::ip(&ip.to_string())),
                (None, Some(m)) => crate::infocard::device_value(&m, ui),
                (None, None) => "?".into(),
            })
            .collect();
        let mut s = names.join(", ");
        if g.iter().any(|g| !g.forced) {
            s = format!("{s} · {}", ui.t("gw-inferred"));
        }
        Some(s)
    }

    /// The evidence for one gateway (its info card).
    pub fn gateway_evidence(g: &bitfrost_core::netmodel::Gateway, ui: &crate::ui::Ui) -> String {
        if g.forced {
            return ui.t("gw-forced");
        }
        let mut parts = vec![ui.ta("gw-evidence-dests", &[("n", g.off_subnet.into())])];
        if g.dhcp {
            parts.push(ui.t("gw-evidence-dhcp"));
        }
        if g.arp {
            parts.push(ui.t("gw-evidence-arp"));
        }
        format!("{} · {}", ui.t("gw-inferred"), parts.join(", "))
    }

    pub fn on_record(&mut self, r: &FlowRecord) {
        self.this_host.observe(r);
        let private = |ip: &[u8; 16]| bitfrost_core::netmodel::is_lan(ip, r.v6);
        // Across a router a host's packets carry the router's MAC: only an
        // on-link address is paired with its MAC (rc8); a private subnet
        // behind the gateway is identified by address alone.
        // The pairing is checked again on every lookup: the on-link
        // networks become known after the first records.
        let on_link = |ip: &[u8; 16]| bitfrost_core::netmodel::on_link(ip, r.v6);
        if usable_mac(&r.local_mac) && on_link(&r.local_ip) && !unspecified(&r.local_ip) {
            insert(&mut self.mac_by_ip, key(&r.local_ip, r.v6), r.local_mac);
        }
        if usable_mac(&r.remote_mac) && on_link(&r.remote_ip) && !unspecified(&r.remote_ip) {
            insert(&mut self.mac_by_ip, key(&r.remote_ip, r.v6), r.remote_mac);
        }
        if r.name_kind == NameKind::Host {
            let name = r.name().trim_end_matches(".local").to_string();
            if name.is_empty() || name.starts_with('_') {
                return;
            }
            if usable_mac(&r.local_mac) && (unspecified(&r.local_ip) || on_link(&r.local_ip)) {
                insert(&mut self.host_by_mac, r.local_mac, name.clone());
            }
            if !unspecified(&r.local_ip) && private(&r.local_ip) {
                insert(&mut self.host_by_ip, key(&r.local_ip, r.v6), name);
            }
        }
    }

    /// DNS answers: "name › address" (spans: domain, then addresses).
    pub fn on_string(&mut self, s: &StringEvent) {
        if s.kind != StrKind::Dns {
            return;
        }
        let mut name: Option<&str> = None;
        for p in pieces(&s.text) {
            match p {
                Piece::Span(SpanKind::Domain, d) if name.is_none() => name = Some(d),
                Piece::Span(SpanKind::Ip, ip) => {
                    let (Some(n), Ok(a)) = (name, ip.parse::<std::net::IpAddr>()) else {
                        continue;
                    };
                    let (k, v6) = match a {
                        std::net::IpAddr::V4(v) => {
                            let mut b = [0u8; 16];
                            b[..4].copy_from_slice(&v.octets());
                            (b, false)
                        }
                        std::net::IpAddr::V6(v) => (v.octets(), true),
                    };
                    insert(&mut self.dns_by_ip, (k, v6), n.to_string());
                }
                _ => {}
            }
        }
    }

    /// The MAC of an on-link address (a host behind the gateway has none
    /// of its own here: its packets carry the router's).
    pub fn mac(&self, ip: &[u8; 16], v6: bool) -> Option<[u8; 6]> {
        if !bitfrost_core::netmodel::on_link(ip, v6) {
            return None;
        }
        self.mac_by_ip.get(&key(ip, v6)).copied()
    }

    /// The best name for an address: announced host name, DNS name, LAN
    /// vendor – in this order.
    pub fn name(&self, ip: &[u8; 16], v6: bool) -> Option<HostName> {
        let k = key(ip, v6);
        let mac = self.mac(ip, v6);
        let mac = mac.as_ref();
        if let Some(h) = self
            .host_by_ip
            .get(&k)
            .or_else(|| mac.and_then(|m| self.host_by_mac.get(m)))
        {
            return Some(HostName::Host(h.clone()));
        }
        if let Some(d) = self.dns_by_ip.get(&k) {
            return Some(HostName::Dns(d.clone()));
        }
        let mac = mac?;
        if oui::randomized(mac) {
            return Some(HostName::Randomized(*mac));
        }
        oui::vendor(mac).map(HostName::Vendor)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bitfrost_core::VisualClass;
    use bitfrost_core::markup as mk;

    fn ip4(a: [u8; 4]) -> [u8; 16] {
        let mut b = [0u8; 16];
        b[..4].copy_from_slice(&a);
        b
    }

    /// This host comes from the interface data, even when a busier host on
    /// the same network is seen in the traffic; replay says "inferred".
    #[test]
    fn this_host_is_the_interface_not_the_busiest_host() {
        use crate::i18n::Lang;
        use crate::ui::{Privacy, Ui};
        use bitfrost_core::identity::{LocalIdentity, ThisHost};
        let ui = Ui::new(Lang::En, Privacy::Lab, Default::default());
        let flow = |l: [u8; 4], r: [u8; 4]| FlowRecord {
            local_ip: ip4(l),
            remote_ip: ip4(r),
            ..FlowRecord::default()
        };
        let mut d = HostDir::new();
        d.this_host = ThisHost::new(vec![LocalIdentity {
            iface: "eth0".into(),
            addrs: vec!["10.20.30.1".parse().unwrap(), "10.20.30.2".parse().unwrap()],
            gateways: vec!["10.20.30.254".parse().unwrap()],
            mac: None,
            nets: Vec::new(),
        }]);
        for i in 0..400u32 {
            d.on_record(&flow([10, 20, 32, 33], [198, 51, 100, (i % 250) as u8]));
        }
        d.on_record(&flow([10, 20, 30, 1], [203, 0, 113, 5]));
        assert_eq!(d.this_host_text(&ui).unwrap(), "10.20.30.1, 10.20.30.2");
        assert_eq!(d.gateway_text(&ui).unwrap(), "10.20.30.254");
        assert!(!d.this_host.is_this(&ip4([10, 20, 32, 33]), false));
        // Replay: no interface data, the identity is inferred and says so.
        let mut d = HostDir::new();
        for _ in 0..4 {
            d.on_record(&flow([10, 0, 0, 5], [203, 0, 113, 5]));
        }
        let t = d.this_host_text(&ui).unwrap();
        assert!(t.starts_with("10.0.0.5 · "), "{t}");
        assert!(t.contains(&ui.t("this-host-inferred")));
        assert!(d.gateway_text(&ui).is_none());
        // Stealth hides the addresses.
        let st = Ui::new(Lang::En, Privacy::Stealth, Default::default());
        assert!(!d.this_host_text(&st).unwrap().contains("10.0.0.5"));
    }

    /// Mirror mode (rc7): no this host, the centre is the inferred gateway
    /// with its evidence, or a neutral "observed network"; the local
    /// networks decide LAN / Internet.
    #[test]
    fn mirror_mode_has_no_this_host_and_centres_on_the_gateway() {
        use crate::i18n::Lang;
        use crate::origin::Origin;
        use crate::ui::{Privacy, Ui};
        use bitfrost_core::identity::{LocalIdentity, ThisHost};
        use bitfrost_core::netmodel::{Active, Cidr, Gateway, LocalNets, NetSnapshot, Why};
        let ui = Ui::new(Lang::En, Privacy::Lab, Default::default());
        let mut d = HostDir::new();
        d.this_host = ThisHost::new(vec![LocalIdentity {
            iface: "eth1".into(),
            addrs: vec!["10.20.9.9".parse().unwrap()],
            gateways: vec![],
            mac: None,
            nets: Vec::new(),
        }]);
        assert!(d.this_host.is_this(&ip4([10, 20, 9, 9]), false));
        let gw = Gateway {
            mac: Some([2, 0, 0x5e, 0x20, 0, 1]),
            ips: vec!["10.20.0.1".parse().unwrap()],
            off_subnet: 37,
            dhcp: true,
            arp: true,
            forced: false,
            route: false,
        };
        d.set_net(NetSnapshot {
            active: Active::Mirror,
            why: Why::QuietAddress,
            share: Some(0.004),
            gateways: vec![gw.clone()],
            ..NetSnapshot::default()
        });
        assert!(!d.this_host.is_this(&ip4([10, 20, 9, 9]), false));
        assert!(d.this_host_text(&ui).is_none());
        assert_eq!(
            crate::planetarium::centre_label(&d, &ui),
            "gateway · 10.20.0.1 · inferred"
        );
        assert_eq!(
            HostDir::gateway_evidence(&gw, &ui),
            "inferred · 37 off-subnet addresses behind its MAC, DHCP router option, ARP"
        );
        let m = d.mode_text(&ui);
        assert!(
            m.starts_with("mirror port · ") && m.contains("0.4 %"),
            "{m}"
        );
        // Stealth hides the gateway's address.
        let st = Ui::new(Lang::En, Privacy::Stealth, Default::default());
        assert!(!crate::planetarium::centre_label(&d, &st).contains("10.20.0.1"));
        // No gateway: the neutral centre says so.
        d.set_net(NetSnapshot {
            active: Active::Mirror,
            why: Why::NoAddress,
            ..NetSnapshot::default()
        });
        assert_eq!(
            crate::planetarium::centre_label(&d, &ui),
            "observed network · no gateway inferred"
        );
        // --local-net: a private address outside is the Internet in every
        // scene; a public one inside is the LAN.
        d.set_net(NetSnapshot {
            active: Active::Mirror,
            nets: LocalNets::explicit(vec![Cidr::parse("198.51.100.0/24").unwrap()]),
            ..NetSnapshot::default()
        });
        assert_eq!(Origin::of_ip(&ip4([198, 51, 100, 7]), false), Origin::Lan);
        assert_eq!(Origin::of_ip(&ip4([10, 99, 0, 5]), false), Origin::Internet);
        assert_eq!(
            bitfrost_audio::Side::of_ip(&ip4([10, 99, 0, 5]), false),
            bitfrost_audio::Side::Internet
        );
        // Back to host mode: the system identity returns.
        d.set_net(NetSnapshot::default());
        assert!(d.this_host.is_this(&ip4([10, 20, 9, 9]), false));
        assert_eq!(Origin::of_ip(&ip4([10, 99, 0, 5]), false), Origin::Lan);
        bitfrost_core::netmodel::set_thread_nets(None);
    }

    #[test]
    fn names_from_announcements_dns_and_vendor() {
        let mut d = HostDir::new();
        let shelly = [0xc4, 0x5b, 0xbe, 1, 2, 3];
        let hue = [0x00, 0x17, 0x88, 1, 2, 3];
        // mDNS announcement: the announcing side is local, multicast remote.
        let mut r = FlowRecord {
            local_ip: ip4([192, 168, 1, 21]),
            remote_ip: ip4([224, 0, 0, 251]),
            local_mac: shelly,
            remote_mac: [0x01, 0x00, 0x5e, 0, 0, 0xfb],
            ..Default::default()
        };
        r.set_name(NameKind::Host, "shellyplus1-kitchen.local");
        d.on_record(&r);
        // Home Assistant polls the Hue bridge (no name of its own).
        let poll = FlowRecord {
            local_ip: ip4([192, 168, 1, 10]),
            remote_ip: ip4([192, 168, 1, 53]),
            local_mac: [0xdc, 0xa6, 0x32, 0, 0, 1],
            remote_mac: hue,
            ..Default::default()
        };
        d.on_record(&poll);
        // A DHCP request from 0.0.0.0 binds the name by MAC only.
        let mut dhcp = FlowRecord {
            local_ip: ip4([0, 0, 0, 0]),
            remote_ip: ip4([255, 255, 255, 255]),
            local_mac: [0x5a, 9, 9, 9, 9, 9],
            ..Default::default()
        };
        dhcp.set_name(NameKind::Host, "Galaxy-A54");
        d.on_record(&dhcp);
        d.on_string(&StringEvent {
            ts_ns: 0,
            flow_id: 1,
            source_id: 0,
            kind: StrKind::Dns,
            vclass: VisualClass::Plain,
            text: format!(
                "{} › {}",
                mk::domain("time.ntp-pool.example"),
                mk::ip("192.0.2.123")
            ),
        });
        assert_eq!(
            d.name(&ip4([192, 168, 1, 21]), false),
            Some(HostName::Host("shellyplus1-kitchen".into()))
        );
        assert_eq!(
            d.name(&ip4([192, 168, 1, 53]), false),
            Some(HostName::Vendor("Philips Hue"))
        );
        assert_eq!(
            d.name(&ip4([192, 0, 2, 123]), false),
            Some(HostName::Dns("time.ntp-pool.example".into()))
        );
        // A public peer behind the router never gets the router's vendor.
        let out = FlowRecord {
            local_ip: ip4([192, 168, 1, 10]),
            remote_ip: ip4([203, 0, 113, 5]),
            local_mac: [0xdc, 0xa6, 0x32, 0, 0, 1],
            remote_mac: [0x50, 0xc7, 0xbf, 0, 0, 1],
            ..Default::default()
        };
        d.on_record(&out);
        assert_eq!(d.name(&ip4([203, 0, 113, 5]), false), None);
        // The guest's later address picks up the DHCP name by MAC.
        let guest = FlowRecord {
            local_ip: ip4([192, 168, 1, 120]),
            remote_ip: ip4([203, 0, 113, 9]),
            local_mac: [0x5a, 9, 9, 9, 9, 9],
            ..Default::default()
        };
        d.on_record(&guest);
        assert_eq!(
            d.name(&ip4([192, 168, 1, 120]), false),
            Some(HostName::Host("Galaxy-A54".into()))
        );
    }
}
