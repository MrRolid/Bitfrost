//! The fixed-size event that flows from a source (capture, disk probe, demo
//! generator) to the viewer. Layout follows SPEC 5.4: 32 bytes, `repr(C)`.

use bytemuck::{Pod, Zeroable};

/// One packet / one I/O operation, already classified.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Pod, Zeroable)]
pub struct Event {
    /// Timestamp in nanoseconds (source clock).
    pub ts_ns: u64,
    /// Flow identifier (5-tuple hash for network, pid+device for disk).
    pub flow_id: u32,
    /// Length in bytes for packets; for disk events the I/O size in 512 B
    /// sectors (saturating).
    pub len: u16,
    /// Source port; for ICMP/ICMPv6 `type << 8 | code` (dst_port is 0).
    pub src_port: u16,
    pub dst_port: u16,
    /// Interface / disk / wifi adapter index.
    pub source_id: u8,
    /// See [`kind`].
    pub kind: u8,
    /// See [`l7`].
    pub l7: u8,
    /// See [`class`].
    pub class: u8,
    /// See [`flags`].
    pub flags: u8,
    /// Shannon entropy of the payload sample, 0-255 = 0-8 bits per byte.
    pub entropy: u8,
    /// A few payload bytes for rain glyphs / bytemap.
    pub sample: [u8; 8],
}

const _: () = assert!(core::mem::size_of::<Event>() == 32);

impl Event {
    #[inline]
    pub fn has(&self, flag: u8) -> bool {
        self.flags & flag != 0
    }

    #[inline]
    pub fn is_outbound(&self) -> bool {
        self.has(flags::OUT)
    }

    #[inline]
    pub fn is_disk(&self) -> bool {
        matches!(self.kind, kind::DISK_R | kind::DISK_W)
    }

    /// Payload size in bytes (disk events store sectors).
    #[inline]
    pub fn bytes(&self) -> u64 {
        if self.is_disk() {
            self.len as u64 * 512
        } else {
            self.len as u64
        }
    }
}

/// Transport / event kind.
pub mod kind {
    pub const OTHER: u8 = 0;
    pub const TCP: u8 = 1;
    pub const UDP: u8 = 2;
    pub const ICMP: u8 = 3;
    pub const ARP: u8 = 4;
    pub const DISK_R: u8 = 5;
    pub const DISK_W: u8 = 6;
    pub const WIFI_BEACON: u8 = 7;
    pub const WIFI_DATA: u8 = 8;
    pub const WIFI_MGMT: u8 = 9;
    pub const DISK_FLUSH: u8 = 10;
}

/// Application protocol verdict.
pub mod l7 {
    pub const UNKNOWN: u8 = 0;
    pub const DNS: u8 = 1;
    pub const TLS: u8 = 2;
    pub const QUIC: u8 = 3;
    pub const SSH: u8 = 4;
    pub const WIREGUARD: u8 = 5;
    pub const IPSEC: u8 = 6;
    pub const OPENVPN: u8 = 7;
    pub const HTTP: u8 = 8;
    pub const MDNS: u8 = 9;
    pub const SSDP: u8 = 10;
    pub const DHCP: u8 = 11;
    pub const NTP: u8 = 12;
    pub const DOT: u8 = 13;
    pub const SMB: u8 = 14;
    pub const NETBIOS: u8 = 15;
    pub const LLMNR: u8 = 16;
    pub const FTP: u8 = 17;
    pub const NFS: u8 = 18;
    pub const RSYNC: u8 = 19;

    pub fn name(v: u8) -> &'static str {
        match v {
            DNS => "dns",
            TLS => "tls",
            QUIC => "quic",
            SSH => "ssh",
            WIREGUARD => "wg",
            IPSEC => "ipsec",
            OPENVPN => "ovpn",
            HTTP => "http",
            MDNS => "mdns",
            SSDP => "ssdp",
            DHCP => "dhcp",
            NTP => "ntp",
            DOT => "dot",
            SMB => "smb",
            NETBIOS => "nbns",
            LLMNR => "llmnr",
            FTP => "ftp",
            NFS => "nfs",
            RSYNC => "rsync",
            _ => "?",
        }
    }
}

/// Payload class (SPEC 2.3).
pub mod class {
    pub const UNKNOWN: u8 = 0;
    pub const PLAIN_TEXT: u8 = 1;
    pub const PLAIN_BINARY: u8 = 2;
    pub const COMPRESSED: u8 = 3;
    pub const MEDIA: u8 = 4;
    pub const ENCRYPTED: u8 = 5;
    pub const UNKNOWN_HIGH_ENTROPY: u8 = 6;
}

/// Bit flags.
pub mod flags {
    pub const SYN: u8 = 1 << 0;
    pub const ACK: u8 = 1 << 1;
    pub const FIN: u8 = 1 << 2;
    pub const RST: u8 = 1 << 3;
    pub const PSH: u8 = 1 << 4;
    /// Direction: set = outbound (from this host), clear = inbound.
    pub const OUT: u8 = 1 << 5;
    pub const BCAST: u8 = 1 << 6;
    pub const ANOMALY: u8 = 1 << 7;
}

/// Kind of a decoded human-readable string (ticker, text rain).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum StrKind {
    Dns,
    Sni,
    Alpn,
    Device,
    Dhcp,
    Banner,
    Http,
    Arp,
    Process,
    Anomaly,
    /// File name or URL being transferred (SMB, NFS, FTP, rsync, HTTP).
    File,
    /// TLS/QUIC client fingerprint (JA4).
    Fingerprint,
    /// VPN / tunnel control message (WireGuard handshake, IKE, OpenVPN).
    Vpn,
}

impl StrKind {
    pub fn tag(self) -> &'static str {
        match self {
            StrKind::Dns => "dns",
            StrKind::Sni => "sni",
            StrKind::Alpn => "alpn",
            StrKind::Device => "mdns",
            StrKind::Dhcp => "dhcp",
            StrKind::Banner => "bnr",
            StrKind::Http => "http",
            StrKind::Arp => "arp",
            StrKind::Process => "proc",
            StrKind::Anomaly => "ANOM",
            StrKind::File => "file",
            StrKind::Fingerprint => "ja4",
            StrKind::Vpn => "vpn",
        }
    }
}

/// A decoded string travelling on the side channel (SPEC 5.4 point 6).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StringEvent {
    pub ts_ns: u64,
    pub flow_id: u32,
    pub source_id: u8,
    pub kind: StrKind,
    pub vclass: crate::VisualClass,
    pub text: String,
}

/// What the name in a [`FlowRecord`] is.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum NameKind {
    #[default]
    None = 0,
    /// TLS / QUIC server name.
    Sni = 1,
    /// DNS question name.
    Dns = 2,
    /// File or share path (SMB, NFS, FTP, rsync).
    File = 3,
    /// HTTP Host / URL.
    Url = 4,
    /// Host name announced by the peer (DHCP, mDNS, NetBIOS).
    Host = 5,
}

pub const FLOW_NAME_MAX: usize = 63;

/// Flow description on its own side channel (M2): sent when a flow is
/// created, when its L7 verdict changes, when a name is found and when its
/// RTT gets a new sample (the first at once, then at most once a second). Fixed
/// size, no allocation. Addresses are oriented: `remote` is the far side.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FlowRecord {
    pub ts_ns: u64,
    pub flow_id: u32,
    pub source_id: u8,
    pub v6: bool,
    pub ip_proto: u8,
    pub l7: u8,
    pub local_ip: [u8; 16],
    pub remote_ip: [u8; 16],
    pub local_port: u16,
    pub remote_port: u16,
    /// This host opened the flow.
    pub local_initiated: bool,
    pub name_kind: NameKind,
    /// Use [`FlowRecord::set_name`] / [`FlowRecord::name`].
    pub name_len: u8,
    pub name_buf: [u8; FLOW_NAME_MAX],
    /// Passive RTT of the flow so far (M3b; zero samples = not measured).
    pub rtt: crate::rtt::RttStats,
    /// MAC addresses from the flow's first packet (zero = unknown). On a
    /// LAN they name the devices; across a router the far side is the
    /// router's address.
    pub local_mac: [u8; 6],
    pub remote_mac: [u8; 6],
}

impl Default for FlowRecord {
    fn default() -> Self {
        FlowRecord {
            ts_ns: 0,
            flow_id: 0,
            source_id: 0,
            v6: false,
            ip_proto: 0,
            l7: 0,
            local_ip: [0; 16],
            remote_ip: [0; 16],
            local_port: 0,
            remote_port: 0,
            local_initiated: false,
            name_kind: NameKind::None,
            name_len: 0,
            name_buf: [0; FLOW_NAME_MAX],
            rtt: crate::rtt::RttStats::default(),
            local_mac: [0; 6],
            remote_mac: [0; 6],
        }
    }
}

impl FlowRecord {
    /// Store `name`, truncated on a char boundary. Long paths keep their
    /// end (the file name), other names their start.
    pub fn set_name(&mut self, kind: NameKind, name: &str) {
        let s = if name.len() <= FLOW_NAME_MAX {
            name
        } else if kind == NameKind::File || kind == NameKind::Url {
            let mut i = name.len() - FLOW_NAME_MAX;
            while !name.is_char_boundary(i) {
                i += 1;
            }
            &name[i..]
        } else {
            let mut i = FLOW_NAME_MAX;
            while !name.is_char_boundary(i) {
                i -= 1;
            }
            &name[..i]
        };
        self.name_buf = [0; FLOW_NAME_MAX];
        self.name_buf[..s.len()].copy_from_slice(s.as_bytes());
        self.name_len = s.len() as u8;
        self.name_kind = if s.is_empty() { NameKind::None } else { kind };
    }

    pub fn name(&self) -> &str {
        std::str::from_utf8(&self.name_buf[..(self.name_len as usize).min(FLOW_NAME_MAX)])
            .unwrap_or("")
    }

    pub fn remote_addr(&self) -> std::net::IpAddr {
        if self.v6 {
            std::net::Ipv6Addr::from(self.remote_ip).into()
        } else {
            let r = self.remote_ip;
            std::net::Ipv4Addr::new(r[0], r[1], r[2], r[3]).into()
        }
    }
}

/// Longest payload sample on the PayloadSample channel (SCENES 0, 2.2).
pub const PAYLOAD_SAMPLE_MAX: usize = 64;
/// Every n-th payload packet of a flow is sampled, starting with the first
/// one (deterministic, SCENES 0.1/5).
pub const PAYLOAD_EVERY: u32 = 8;

/// Up to 64 payload bytes of one packet (PayloadSample channel, M3): every
/// [`PAYLOAD_EVERY`]-th payload packet of a flow, rate limited in the feed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PayloadSample {
    pub ts_ns: u64,
    pub flow_id: u32,
    pub source_id: u8,
    /// Payload class of this packet (`class::*`).
    pub class: u8,
    /// Entropy of this packet's sample, 0-255 = 0-8 bits per byte.
    pub entropy: u8,
    pub len: u8,
    pub data: [u8; PAYLOAD_SAMPLE_MAX],
}

impl PayloadSample {
    pub fn new(
        ts_ns: u64,
        flow_id: u32,
        source_id: u8,
        class: u8,
        entropy: u8,
        payload: &[u8],
    ) -> Self {
        let n = payload.len().min(PAYLOAD_SAMPLE_MAX);
        let mut data = [0u8; PAYLOAD_SAMPLE_MAX];
        data[..n].copy_from_slice(&payload[..n]);
        PayloadSample {
            ts_ns,
            flow_id,
            source_id,
            class,
            entropy,
            len: n as u8,
            data,
        }
    }

    pub fn bytes(&self) -> &[u8] {
        &self.data[..(self.len as usize).min(PAYLOAD_SAMPLE_MAX)]
    }

    /// Whether the `seq`-th (1-based) payload packet of a flow is sampled.
    pub fn due(seq: u32) -> bool {
        seq > 0 && (seq - 1).is_multiple_of(PAYLOAD_EVERY)
    }
}

/// One record of a DNS answer (DnsSample channel).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DnsAnswer {
    /// Owner name of the record.
    pub name: String,
    pub rtype: u16,
    /// Time to live in seconds.
    pub ttl: u32,
    /// Name the record points to (CNAME, PTR, SRV, NS).
    pub target: Option<String>,
    /// Address of an A / AAAA record.
    pub addr: Option<std::net::IpAddr>,
}

/// One DNS message in structured form (DnsSample channel, M3b-2): the
/// question, the response code and the answer records with their TTLs.
/// Plain DNS, mDNS and LLMNR; every message the decoder parses, not rate
/// limited by the string gate (the Yggdrasil tree needs every query).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct DnsSample {
    pub ts_ns: u64,
    pub flow_id: u32,
    pub source_id: u8,
    /// `l7::DNS`, `l7::MDNS` or `l7::LLMNR`.
    pub l7: u8,
    /// Transaction id.
    pub id: u16,
    pub response: bool,
    /// Response code (0 = NOERROR, 3 = NXDOMAIN).
    pub rcode: u8,
    /// Question name (lower case, no trailing dot; may be empty for an
    /// mDNS announcement without a question).
    pub qname: String,
    pub qtype: u16,
    /// Records in the answer section of the message.
    pub an_count: u16,
    /// Answer (and for mDNS additional) records, at most a few.
    pub answers: Vec<DnsAnswer>,
}

impl DnsSample {
    /// A response that says the name does not exist.
    pub fn nxdomain(&self) -> bool {
        self.response && self.rcode == 3
    }

    /// A successful response without any answer record (NODATA).
    pub fn empty(&self) -> bool {
        self.response && self.rcode == 0 && self.an_count == 0
    }
}

/// Where the classifier delivers its side-channel output.
pub trait Output {
    fn string(&mut self, s: StringEvent);
    fn flow(&mut self, _r: FlowRecord) {}
    /// A packet with payload was seen (denominator of the sample ratio).
    fn payload_seen(&mut self) {}
    /// A payload sample (every [`PAYLOAD_EVERY`]-th payload packet).
    fn payload(&mut self, _s: PayloadSample) {}
    /// A decoded DNS / mDNS / LLMNR message.
    fn dns(&mut self, _s: DnsSample) {}
}

/// A plain closure receives strings only (tests, benches).
impl<F: FnMut(StringEvent)> Output for F {
    fn string(&mut self, s: StringEvent) {
        self(s)
    }
}

/// Collects everything (tests, fixtures).
#[derive(Debug, Default)]
pub struct Collect {
    pub strings: Vec<StringEvent>,
    pub flows: Vec<FlowRecord>,
    pub payloads: Vec<PayloadSample>,
    pub dns: Vec<DnsSample>,
    pub payload_seen: u64,
}

impl Output for Collect {
    fn string(&mut self, s: StringEvent) {
        self.strings.push(s);
    }
    fn flow(&mut self, r: FlowRecord) {
        self.flows.push(r);
    }
    fn payload_seen(&mut self) {
        self.payload_seen += 1;
    }
    fn payload(&mut self, s: PayloadSample) {
        self.payloads.push(s);
    }
    fn dns(&mut self, s: DnsSample) {
        self.dns.push(s);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn flow_record_names() {
        let mut r = FlowRecord::default();
        r.set_name(NameKind::Sni, "github.com");
        assert_eq!(r.name(), "github.com");
        let long = format!("\\\\server\\{}\\file-ü.txt", "a".repeat(80));
        r.set_name(NameKind::File, &long);
        assert!(r.name().ends_with("file-ü.txt"));
        assert!(r.name().len() <= FLOW_NAME_MAX);
        r.set_name(NameKind::Dns, &"ü".repeat(40));
        assert!(r.name().len() <= FLOW_NAME_MAX && r.name().starts_with('ü'));
    }
}
