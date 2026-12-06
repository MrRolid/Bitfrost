//! Visual classes and the default palette (SPEC 3.1).

use crate::event::{Event, class, flags, kind, l7};

/// What a single event looks like on screen. Order is the order of the HUD
/// ratio bar and the index into the GPU palette.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
#[repr(u8)]
pub enum VisualClass {
    Plain = 0,
    Tls = 1,
    Quic = 2,
    Vpn = 3,
    Ssh = 4,
    Compressed = 5,
    UnknownHigh = 6,
    Broadcast = 7,
    Icmp = 8,
    DiskRead = 9,
    DiskWrite = 10,
    Anomaly = 11,
}

impl VisualClass {
    pub const COUNT: usize = 12;

    pub const ALL: [VisualClass; Self::COUNT] = [
        VisualClass::Plain,
        VisualClass::Tls,
        VisualClass::Quic,
        VisualClass::Vpn,
        VisualClass::Ssh,
        VisualClass::Compressed,
        VisualClass::UnknownHigh,
        VisualClass::Broadcast,
        VisualClass::Icmp,
        VisualClass::DiskRead,
        VisualClass::DiskWrite,
        VisualClass::Anomaly,
    ];

    #[inline]
    pub fn index(self) -> usize {
        self as usize
    }

    pub fn from_index(i: usize) -> VisualClass {
        Self::ALL[i.min(Self::COUNT - 1)]
    }

    /// Short label for HUD legend.
    /// Stable id (message keys `class-<id>`, `class-desc-<id>`).
    pub fn id(self) -> &'static str {
        match self {
            VisualClass::Plain => "plain",
            VisualClass::Tls => "tls",
            VisualClass::Quic => "quic",
            VisualClass::Vpn => "vpn",
            VisualClass::Ssh => "ssh",
            VisualClass::Compressed => "media",
            VisualClass::UnknownHigh => "hi-ent",
            VisualClass::Broadcast => "bcast",
            VisualClass::Icmp => "icmp",
            VisualClass::DiskRead => "disk-r",
            VisualClass::DiskWrite => "disk-w",
            VisualClass::Anomaly => "anom",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            VisualClass::Plain => "plain",
            VisualClass::Tls => "tls",
            VisualClass::Quic => "quic",
            VisualClass::Vpn => "vpn",
            VisualClass::Ssh => "ssh",
            VisualClass::Compressed => "media",
            VisualClass::UnknownHigh => "hi-ent",
            VisualClass::Broadcast => "bcast",
            VisualClass::Icmp => "icmp",
            VisualClass::DiskRead => "disk r",
            VisualClass::DiskWrite => "disk w",
            VisualClass::Anomaly => "anom",
        }
    }

    /// Whether glyphs of this class show readable bytes (ASCII / hex) rather
    /// than katakana.
    pub fn is_readable(self) -> bool {
        matches!(
            self,
            VisualClass::Plain | VisualClass::Broadcast | VisualClass::Icmp
        )
    }
}

/// Decide the visual class of an event. Known protocol wins over payload
/// class (SPEC 2.3 point 1).
pub fn classify(ev: &Event) -> VisualClass {
    if ev.has(flags::ANOMALY) {
        return VisualClass::Anomaly;
    }
    match ev.kind {
        kind::DISK_R => return VisualClass::DiskRead,
        kind::DISK_W | kind::DISK_FLUSH => return VisualClass::DiskWrite,
        kind::ARP => return VisualClass::Broadcast,
        kind::ICMP => return VisualClass::Icmp,
        _ => {}
    }
    match ev.l7 {
        l7::WIREGUARD | l7::IPSEC | l7::OPENVPN => return VisualClass::Vpn,
        l7::SSH => return VisualClass::Ssh,
        l7::QUIC => return VisualClass::Quic,
        l7::TLS | l7::DOT => return VisualClass::Tls,
        l7::MDNS | l7::SSDP | l7::DHCP | l7::NETBIOS | l7::LLMNR => return VisualClass::Broadcast,
        _ => {}
    }
    if ev.has(flags::BCAST) {
        return VisualClass::Broadcast;
    }
    match ev.class {
        class::COMPRESSED | class::MEDIA => VisualClass::Compressed,
        class::ENCRYPTED | class::UNKNOWN_HIGH_ENTROPY => VisualClass::UnknownHigh,
        _ => VisualClass::Plain,
    }
}

/// sRGB colour, 8 bits per channel.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Rgb(pub u8, pub u8, pub u8);

impl Rgb {
    pub const fn hex(v: u32) -> Rgb {
        Rgb((v >> 16) as u8, (v >> 8) as u8, v as u8)
    }

    /// Parse `#rrggbb` or `rrggbb`.
    pub fn parse(s: &str) -> Option<Rgb> {
        let s = s.strip_prefix('#').unwrap_or(s);
        if s.len() != 6 {
            return None;
        }
        u32::from_str_radix(s, 16).ok().map(Rgb::hex)
    }

    /// Linear-light RGB in 0..1.
    pub fn linear(self) -> [f32; 3] {
        [
            srgb_to_linear(self.0),
            srgb_to_linear(self.1),
            srgb_to_linear(self.2),
        ]
    }
}

fn srgb_to_linear(c: u8) -> f32 {
    let c = c as f32 / 255.0;
    if c <= 0.04045 {
        c / 12.92
    } else {
        ((c + 0.055) / 1.055).powf(2.4)
    }
}

/// Class colours, indexable by [`VisualClass::index`].
#[derive(Clone, Debug, PartialEq)]
pub struct Palette {
    pub colors: [Rgb; VisualClass::COUNT],
    /// Colour of a rain head glyph for plaintext ("white glyph head").
    pub head: Rgb,
}

impl Default for Palette {
    fn default() -> Self {
        let mut colors = [Rgb(0, 0, 0); VisualClass::COUNT];
        colors[VisualClass::Plain.index()] = Rgb::hex(0x39ff6a);
        colors[VisualClass::Tls.index()] = Rgb::hex(0x2fd6ff);
        colors[VisualClass::Quic.index()] = Rgb::hex(0x7fb2ff);
        colors[VisualClass::Vpn.index()] = Rgb::hex(0xb56bff);
        colors[VisualClass::Ssh.index()] = Rgb::hex(0xffb23f);
        colors[VisualClass::Compressed.index()] = Rgb::hex(0x3fffd2);
        colors[VisualClass::UnknownHigh.index()] = Rgb::hex(0xcfd8dc);
        // "pale green wave"
        colors[VisualClass::Broadcast.index()] = Rgb::hex(0xb4ffc8);
        // "white rings"
        colors[VisualClass::Icmp.index()] = Rgb::hex(0xffffff);
        colors[VisualClass::DiskRead.index()] = Rgb::hex(0x4f8cff);
        colors[VisualClass::DiskWrite.index()] = Rgb::hex(0xff7a2f);
        colors[VisualClass::Anomaly.index()] = Rgb::hex(0xff2a4d);
        Palette {
            colors,
            head: Rgb::hex(0xffffff),
        }
    }
}

impl Palette {
    pub fn color(&self, c: VisualClass) -> Rgb {
        self.colors[c.index()]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ev(kind: u8, l7: u8, class: u8, flags: u8) -> Event {
        Event {
            kind,
            l7,
            class,
            flags,
            ..Default::default()
        }
    }

    #[test]
    fn protocol_wins_over_payload_class() {
        assert_eq!(
            classify(&ev(kind::TCP, l7::TLS, class::PLAIN_TEXT, 0)),
            VisualClass::Tls
        );
        assert_eq!(
            classify(&ev(kind::UDP, l7::WIREGUARD, class::UNKNOWN, 0)),
            VisualClass::Vpn
        );
    }

    #[test]
    fn anomaly_and_disk() {
        assert_eq!(
            classify(&ev(kind::TCP, l7::TLS, 0, flags::ANOMALY)),
            VisualClass::Anomaly
        );
        assert_eq!(classify(&ev(kind::DISK_R, 0, 0, 0)), VisualClass::DiskRead);
        assert_eq!(classify(&ev(kind::DISK_W, 0, 0, 0)), VisualClass::DiskWrite);
    }

    #[test]
    fn payload_fallbacks() {
        assert_eq!(
            classify(&ev(kind::TCP, 0, class::MEDIA, 0)),
            VisualClass::Compressed
        );
        assert_eq!(
            classify(&ev(kind::UDP, 0, class::ENCRYPTED, 0)),
            VisualClass::UnknownHigh
        );
        assert_eq!(
            classify(&ev(kind::UDP, 0, 0, flags::BCAST)),
            VisualClass::Broadcast
        );
        assert_eq!(classify(&ev(kind::TCP, 0, 0, 0)), VisualClass::Plain);
    }

    #[test]
    fn palette_matches_spec() {
        let p = Palette::default();
        assert_eq!(p.color(VisualClass::Plain), Rgb::parse("#39ff6a").unwrap());
        assert_eq!(p.color(VisualClass::Tls), Rgb::parse("#2fd6ff").unwrap());
        assert_eq!(p.color(VisualClass::Quic), Rgb::parse("#7fb2ff").unwrap());
        assert_eq!(p.color(VisualClass::Vpn), Rgb::parse("#b56bff").unwrap());
        assert_eq!(p.color(VisualClass::Ssh), Rgb::parse("#ffb23f").unwrap());
        assert_eq!(
            p.color(VisualClass::Compressed),
            Rgb::parse("#3fffd2").unwrap()
        );
        assert_eq!(
            p.color(VisualClass::UnknownHigh),
            Rgb::parse("#cfd8dc").unwrap()
        );
        assert_eq!(
            p.color(VisualClass::DiskRead),
            Rgb::parse("#4f8cff").unwrap()
        );
        assert_eq!(
            p.color(VisualClass::DiskWrite),
            Rgb::parse("#ff7a2f").unwrap()
        );
        assert_eq!(
            p.color(VisualClass::Anomaly),
            Rgb::parse("#ff2a4d").unwrap()
        );
    }

    #[test]
    fn linear_conversion() {
        let l = Rgb::hex(0xffffff).linear();
        assert!((l[0] - 1.0).abs() < 1e-6);
        let l = Rgb::hex(0x000000).linear();
        assert_eq!(l[0], 0.0);
        let mid = Rgb::hex(0x808080).linear()[0];
        assert!(mid > 0.2 && mid < 0.23);
    }
}
