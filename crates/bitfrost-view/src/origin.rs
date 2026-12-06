//! Where a packet came from, by the far side of its flow: a LAN device
//! (private address, unicast), multicast / broadcast, or the Internet.
//! Without a flow record (or with an unspecified address) the origin is
//! unknown – never guessed.

use bitfrost_core::{FlowRecord, VisualClass};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Origin {
    Lan = 0,
    Multicast = 1,
    Internet = 2,
    Unknown = 3,
}

impl Origin {
    pub const ALL: [Origin; 4] = [
        Origin::Lan,
        Origin::Multicast,
        Origin::Internet,
        Origin::Unknown,
    ];

    pub fn id(self) -> &'static str {
        match self {
            Origin::Lan => "lan",
            Origin::Multicast => "multicast",
            Origin::Internet => "internet",
            Origin::Unknown => "origin-unknown",
        }
    }

    /// Multicast (224/4, ff00::/8) and the limited broadcast; addresses on
    /// the local networks (private and link-local ranges, what ARP and DHCP
    /// showed, or exactly `--local-net`) are the LAN; any other address the
    /// Internet.
    pub fn of_ip(ip: &[u8; 16], v6: bool) -> Origin {
        if ip.iter().all(|&b| b == 0) {
            return Origin::Unknown;
        }
        let multicast = if v6 {
            ip[0] == 0xff
        } else {
            (224..=239).contains(&ip[0]) || ip[..4] == [255, 255, 255, 255]
        };
        if multicast {
            Origin::Multicast
        } else if bitfrost_core::netmodel::is_lan(ip, v6) {
            Origin::Lan
        } else {
            Origin::Internet
        }
    }

    pub fn of_record(r: Option<&FlowRecord>) -> Origin {
        r.map_or(Origin::Unknown, |r| Origin::of_ip(&r.remote_ip, r.v6))
    }

    /// Palette slot of the origin's colour (points, legend samples).
    pub fn color(self) -> VisualClass {
        match self {
            Origin::Lan => VisualClass::Plain,
            Origin::Multicast => VisualClass::Ssh,
            Origin::Internet => VisualClass::Tls,
            Origin::Unknown => VisualClass::Icmp,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn v4(a: [u8; 4]) -> [u8; 16] {
        let mut b = [0u8; 16];
        b[..4].copy_from_slice(&a);
        b
    }

    #[test]
    fn origins_by_address() {
        assert_eq!(Origin::of_ip(&v4([192, 168, 1, 9]), false), Origin::Lan);
        assert_eq!(
            Origin::of_ip(&v4([224, 0, 0, 251]), false),
            Origin::Multicast
        );
        assert_eq!(
            Origin::of_ip(&v4([255, 255, 255, 255]), false),
            Origin::Multicast
        );
        assert_eq!(
            Origin::of_ip(&v4([198, 51, 100, 7]), false),
            Origin::Internet
        );
        assert_eq!(Origin::of_ip(&[0; 16], false), Origin::Unknown);
        let mut ff = [0u8; 16];
        ff[0] = 0xff;
        ff[15] = 0xfb;
        assert_eq!(Origin::of_ip(&ff, true), Origin::Multicast);
        assert_eq!(Origin::of_record(None), Origin::Unknown);
        let colours: std::collections::HashSet<_> = Origin::ALL.iter().map(|o| o.color()).collect();
        assert_eq!(colours.len(), 4, "four distinct colours");
    }
}
