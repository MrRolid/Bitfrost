//! Application layer (SPEC 2.2, M2): protocol detection (`detect`) and the
//! parsers that turn the first packets of a flow into human-readable
//! strings and flow names. `Engine` keeps the little per-flow state the
//! parsers need (TLS/QUIC ClientHello reassembly, SMB/NFS handle maps,
//! FTP working directory) in a bounded map next to the flow table.

pub mod detect;
pub mod dhcp;
pub mod dns;
pub mod ftp;
pub mod http;
pub mod nfs;
pub mod quic;
pub mod rd;
pub mod smb;
pub mod tls;
pub mod vpn;

use std::collections::HashMap;

use crate::event::{NameKind, StrKind, l7};
use crate::visual::VisualClass;

use rd::{ip_str, text};

/// Most flows with live parser state.
pub const MAX_STATES: usize = 8192;
/// State untouched for this long is dropped.
const STATE_IDLE_NS: u64 = 120_000_000_000;
/// Payload packets per direction after which TLS/QUIC/SSH stop looking.
const HANDSHAKE_PACKETS: u32 = 10;

/// Everything a parser needs to know about one packet.
#[derive(Clone, Copy, Debug)]
pub struct Ctx<'a> {
    pub ts_ns: u64,
    pub flow_id: u32,
    pub l7: u8,
    pub tcp: bool,
    pub sport: u16,
    pub dport: u16,
    pub seq: u32,
    /// Captured payload (may be cut by the snaplen).
    pub payload: &'a [u8],
    /// Payload length on the wire.
    pub payload_len: u32,
    /// The sender opened the flow.
    pub from_client: bool,
    /// The sender is this host.
    pub out: bool,
    /// Payload packets so far in this direction (including this one).
    pub dir_pkts: u32,
    /// The connection was seen from its start (TCP SYN).
    pub opened: bool,
    pub remote_ip: [u8; 16],
    pub v6: bool,
}

impl Ctx<'_> {
    fn either(&self, port: u16) -> bool {
        self.sport == port || self.dport == port
    }

    /// Remote address as an IP span.
    fn peer(&self) -> String {
        crate::markup::ip(&ip_str(&self.remote_ip, self.v6))
    }

    /// The client of the flow is this host.
    fn client_is_local(&self) -> bool {
        self.from_client == self.out
    }
}

/// Parser output for one packet.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Note {
    Str(StrKind, VisualClass, String),
    Name(NameKind, String),
    /// Structured DNS message (ts, flow and source are filled in by the
    /// classifier).
    Dns(Box<crate::DnsSample>),
}

/// Structured form of a parsed DNS message for the DnsSample channel.
pub fn dns_note(m: &dns::Message, l7v: u8) -> Note {
    let lower = |s: &str| s.trim_end_matches('.').to_ascii_lowercase();
    let answers = m
        .answers
        .iter()
        .filter(|a| !a.name.is_empty())
        .map(|a| crate::DnsAnswer {
            name: lower(&a.name),
            rtype: a.rtype,
            ttl: a.ttl,
            target: match &a.data {
                dns::RData::Name(n) => Some(lower(n)),
                _ => None,
            },
            addr: match &a.data {
                dns::RData::Addr(ip) => Some(*ip),
                _ => None,
            },
        })
        .collect();
    Note::Dns(Box::new(crate::DnsSample {
        l7: l7v,
        id: m.id,
        response: m.response,
        rcode: m.rcode,
        qname: m.qname.as_deref().map(lower).unwrap_or_default(),
        qtype: m.qtype,
        an_count: m.an_count,
        answers,
        ..Default::default()
    }))
}

#[derive(Debug)]
enum State {
    Tls {
        hello: [tls::HelloBuf; 2],
        offered: u16,
        sni: Option<String>,
    },
    Quic {
        keys: quic::Keys,
        crypto: quic::CryptoBuf,
        tries: u8,
    },
    Smb(smb::SmbState),
    Nfs(nfs::NfsState),
    Ftp(ftp::FtpState),
    Rsync(Option<String>),
}

#[derive(Debug)]
struct Slot {
    last_ns: u64,
    state: State,
}

pub struct Engine {
    states: HashMap<u32, Slot>,
    scratch: Box<[u8; quic::MAX_PACKET]>,
    calls: u64,
    /// Flows whose state could not be created (map full).
    pub refused: u64,
}

impl Default for Engine {
    fn default() -> Self {
        Engine {
            states: HashMap::new(),
            scratch: Box::new([0; quic::MAX_PACKET]),
            calls: 0,
            refused: 0,
        }
    }
}

/// Word key of the data direction: `to-us` when the data travels to this
/// host, `from-us` otherwise.
pub fn direction(to_local: bool) -> &'static str {
    if to_local { "to-us" } else { "from-us" }
}

/// Shorten a path from the left (the file name matters most).
pub fn short_path(path: &str) -> String {
    const MAX_PATH: usize = 44;
    let n = path.chars().count();
    if n > MAX_PATH {
        let tail: String = path.chars().skip(n - (MAX_PATH - 2)).collect();
        format!("..{tail}")
    } else {
        path.to_string()
    }
}

/// Ticker line for a file transfer: direction, peer (marked IP span or
/// empty) and the already marked object (`path` span, `METHOD url` span).
pub fn file_line(to_local: bool, peer: &str, what: &str) -> String {
    format!(
        "{} · {peer} · {what}",
        crate::markup::word(direction(to_local))
    )
}

/// File line for a path (SMB, NFS, FTP, rsync).
pub fn file_line_path(to_local: bool, peer: &str, path: &str) -> String {
    file_line(to_local, peer, &crate::markup::path(&short_path(path)))
}

/// File line for an HTTP request: method and URL.
pub fn file_line_url(to_local: bool, peer: &str, method: &str, url: &str) -> String {
    file_line(
        to_local,
        peer,
        &format!("{method} {}", crate::markup::url(&short_path(url))),
    )
}

impl Engine {
    pub fn new() -> Engine {
        Engine::default()
    }

    pub fn live_states(&self) -> usize {
        self.states.len()
    }

    /// The flow ended or was replaced: drop its state.
    pub fn forget(&mut self, flow_id: u32) {
        self.states.remove(&flow_id);
    }

    fn state(&mut self, c: &Ctx<'_>, make: impl FnOnce() -> State) -> Option<&mut State> {
        if !self.states.contains_key(&c.flow_id) {
            if self.states.len() >= MAX_STATES {
                let now = c.ts_ns;
                self.states
                    .retain(|_, s| now.saturating_sub(s.last_ns) < STATE_IDLE_NS / 4);
                if self.states.len() >= MAX_STATES {
                    self.refused += 1;
                    return None;
                }
            }
            self.states.insert(
                c.flow_id,
                Slot {
                    last_ns: c.ts_ns,
                    state: make(),
                },
            );
        }
        let s = self.states.get_mut(&c.flow_id)?;
        s.last_ns = c.ts_ns;
        Some(&mut s.state)
    }

    /// Inspect one packet with payload. Returns whether later packets of
    /// the flow are still interesting.
    pub fn inspect(&mut self, c: &Ctx<'_>, out: &mut Vec<Note>) -> bool {
        self.calls += 1;
        if self.calls.is_multiple_of(65_536) {
            let now = c.ts_ns;
            self.states
                .retain(|_, s| now.saturating_sub(s.last_ns) < STATE_IDLE_NS);
        }
        let d = c.payload;
        if d.is_empty() {
            return true;
        }
        let keep = match c.l7 {
            l7::DNS | l7::MDNS | l7::LLMNR | l7::NETBIOS if !c.tcp => {
                self.name_service(c, out);
                true
            }
            l7::DNS if c.tcp => {
                // DNS over TCP: 2-byte length prefix on the first segment.
                if d.len() > 14 && c.dir_pkts <= 16 {
                    self.dns(c, &d[2..], out);
                }
                c.dir_pkts <= 16
            }
            l7::SSDP => {
                if let Some(s) = http::parse(d).and_then(|h| http::ssdp_summary(&h)) {
                    out.push(Note::Str(StrKind::Device, VisualClass::Broadcast, s));
                }
                true
            }
            l7::DHCP => {
                let m = if c.either(546) || c.either(547) {
                    dhcp::parse_v6(d)
                } else {
                    dhcp::parse_v4(d)
                };
                if let Some(m) = m {
                    if let Some(h) = &m.hostname {
                        out.push(Note::Name(NameKind::Host, h.clone()));
                    }
                    out.push(Note::Str(
                        StrKind::Dhcp,
                        VisualClass::Broadcast,
                        dhcp::summary(&m),
                    ));
                }
                true
            }
            l7::WIREGUARD if !c.tcp => {
                if let Some(t) = vpn::wireguard(d, c.payload_len) {
                    out.push(Note::Str(
                        StrKind::Vpn,
                        VisualClass::Vpn,
                        format!("WireGuard {t} · {}", c.peer()),
                    ));
                }
                true
            }
            l7::IPSEC if !c.tcp => {
                if c.either(500) || c.either(4500) {
                    let natt = c.either(4500);
                    if let Some(t) = vpn::ike(d, natt) {
                        out.push(Note::Str(
                            StrKind::Vpn,
                            VisualClass::Vpn,
                            format!("{t} · {}", c.peer()),
                        ));
                    }
                }
                c.either(500) || c.either(4500)
            }
            l7::OPENVPN => {
                let body = if c.tcp { d.get(2..).unwrap_or(&[]) } else { d };
                if let Some(t) = vpn::openvpn(body) {
                    out.push(Note::Str(
                        StrKind::Vpn,
                        VisualClass::Vpn,
                        format!("OpenVPN {t} · {}", c.peer()),
                    ));
                }
                c.dir_pkts <= 64
            }
            l7::TLS | l7::DOT if c.tcp => self.tls(c, out),
            l7::QUIC if !c.tcp => self.quic(c, out),
            l7::SSH => {
                if d.starts_with(b"SSH-") {
                    let line = d.split(|&b| b == b'\n').next().unwrap_or(d);
                    out.push(Note::Str(StrKind::Banner, VisualClass::Ssh, text(line, 60)));
                }
                c.dir_pkts <= 3
            }
            l7::HTTP if c.tcp => {
                self.http(c, out);
                true
            }
            l7::FTP if c.tcp => self.ftp(c, out),
            l7::SMB if c.tcp => self.smb(c, out),
            l7::NFS => self.nfs(c, out),
            l7::RSYNC if c.tcp => self.rsync(c, out),
            _ => {
                // Unknown so far: server banners (SMTP/POP3/IMAP), and keep
                // looking while the detector may still find a signature.
                // (from the start only: a later `+OK` may name the user).
                if !c.from_client
                    && c.opened
                    && c.dir_pkts == 1
                    && let Some(b) = ftp::banner(d)
                {
                    out.push(Note::Str(StrKind::Banner, VisualClass::Plain, b));
                }
                c.dir_pkts <= 4
            }
        };
        if !keep {
            self.forget(c.flow_id);
        }
        keep
    }

    fn dns(&mut self, c: &Ctx<'_>, msg: &[u8], out: &mut Vec<Note>) {
        let Some(m) = dns::parse(msg) else { return };
        out.push(dns_note(&m, l7::DNS));
        if let Some(q) = m.qname.as_ref().filter(|q| !q.is_empty()) {
            out.push(Note::Name(NameKind::Dns, q.clone()));
        }
        if let Some(s) = dns::summary(&m) {
            let _ = c;
            out.push(Note::Str(StrKind::Dns, VisualClass::Plain, s));
        }
    }

    fn name_service(&mut self, c: &Ctx<'_>, out: &mut Vec<Note>) {
        let d = c.payload;
        match c.l7 {
            l7::NETBIOS => {
                if c.either(137)
                    && let Some(m) = dns::parse_nbns(d)
                    && let Some(s) = dns::nbns_summary(&m)
                {
                    if let Some((n, _)) = m.qname.as_deref().and_then(dns::netbios_name) {
                        out.push(Note::Name(NameKind::Host, n));
                    }
                    out.push(Note::Str(StrKind::Device, VisualClass::Broadcast, s));
                }
            }
            l7::MDNS if c.either(5353) => {
                if let Some(m) = dns::parse(d) {
                    out.push(dns_note(&m, l7::MDNS));
                    for s in dns::mdns_names(&m) {
                        out.push(Note::Str(StrKind::Device, VisualClass::Broadcast, s));
                    }
                    if let Some(h) = dns::mdns_host(&m) {
                        out.push(Note::Name(NameKind::Host, h));
                    } else if let Some(q) = &m.qname {
                        out.push(Note::Name(NameKind::Host, q.clone()));
                    }
                }
            }
            l7::LLMNR | l7::MDNS => {
                if let Some(m) = dns::parse(d)
                    && let Some(s) = dns::summary(&m)
                {
                    out.push(dns_note(&m, c.l7));
                    if let Some(q) = &m.qname {
                        out.push(Note::Name(NameKind::Host, q.clone()));
                    }
                    out.push(Note::Str(
                        StrKind::Device,
                        VisualClass::Broadcast,
                        format!("llmnr {s}"),
                    ));
                }
            }
            _ => self.dns(c, d, out),
        }
    }

    fn tls(&mut self, c: &Ctx<'_>, out: &mut Vec<Note>) -> bool {
        let quick_reject = c.dir_pkts == 1 && c.payload.first() != Some(&0x16);
        let Some(State::Tls {
            hello,
            offered,
            sni,
        }) = self.state(c, || State::Tls {
            hello: Default::default(),
            offered: 0,
            sni: None,
        })
        else {
            return false;
        };
        let i = if c.from_client { 0 } else { 1 };
        let h = &mut hello[i];
        let was_done = h.done || h.broken;
        if !was_done && !quick_reject {
            h.push(c.seq, c.payload, c.payload_len as usize);
        } else if quick_reject {
            h.broken = true;
        }
        let finished = (h.done || h.broken) && !was_done;
        if finished && c.from_client {
            // A broken (gap / cut) hello may still contain the SNI.
            if let Some(ch) = tls::parse_client_hello(&h.hs) {
                *offered = ch.max_version();
                *sni = ch.sni.clone();
                if let Some(s) = &ch.sni {
                    out.push(Note::Name(NameKind::Sni, s.clone()));
                }
                out.push(Note::Str(StrKind::Sni, VisualClass::Tls, tls::summary(&ch)));
                if h.done {
                    out.push(Note::Str(
                        StrKind::Fingerprint,
                        VisualClass::Tls,
                        tls::ja4(&ch, false),
                    ));
                }
            }
        }
        if finished
            && !c.from_client
            && h.done
            && let Some(v) = tls::parse_server_hello(&h.hs)
            && *offered != 0
            && v < *offered
        {
            let name = sni.as_deref().map_or_else(|| c.peer(), crate::markup::name);
            out.push(Note::Str(
                StrKind::Sni,
                VisualClass::Tls,
                format!(
                    "{name} · {} {}",
                    crate::markup::word("negotiated"),
                    tls::version_name(v)
                ),
            ));
        }
        let both = hello.iter().all(|h| h.done || h.broken);
        !both && c.dir_pkts <= HANDSHAKE_PACKETS
    }

    fn quic(&mut self, c: &Ctx<'_>, out: &mut Vec<Note>) -> bool {
        let d = c.payload;
        if !c.from_client {
            return c.dir_pkts <= HANDSHAKE_PACKETS;
        }
        if d.first().is_none_or(|b| b & 0x80 == 0) {
            // Short header from the client: the handshake is over.
            return false;
        }
        let truncated = d.len() < c.payload_len as usize;
        let scratch = &mut self.scratch;
        let Some(slot) = self.states.get_mut(&c.flow_id).map(|s| {
            s.last_ns = c.ts_ns;
            &mut s.state
        }) else {
            // Create on the first long-header packet.
            let Some(h) = quic::parse_long(d).filter(|h| h.initial && quic::supported(h.version))
            else {
                return c.dir_pkts <= 2;
            };
            // Keys depend only on the first client DCID: derive them once.
            let Some(keys) = quic::initial_keys(h.version, h.dcid, true) else {
                return false;
            };
            let st = State::Quic {
                keys,
                crypto: quic::CryptoBuf::default(),
                tries: 0,
            };
            if self.state(c, || st).is_none() {
                return false;
            }
            return self.quic(c, out);
        };
        let State::Quic {
            keys,
            crypto,
            tries,
        } = slot
        else {
            return false;
        };
        *tries += 1;
        if !truncated {
            let mut off = 0;
            while off < d.len() {
                let rest = &d[off..];
                let Some(h) = quic::parse_long(rest) else {
                    break;
                };
                if h.end == 0 || h.end > rest.len() {
                    break;
                }
                if h.initial
                    && let Some((plain, _)) = quic::decrypt_initial_with(rest, keys, scratch)
                {
                    quic::crypto_frames(plain, |o, data| crypto.push(o, data));
                }
                off += h.end;
            }
        }
        if crypto.complete() {
            if let Some(ch) = tls::parse_client_hello(crypto.prefix()) {
                if let Some(s) = &ch.sni {
                    out.push(Note::Name(NameKind::Sni, s.clone()));
                }
                out.push(Note::Str(
                    StrKind::Sni,
                    VisualClass::Quic,
                    format!("{} · QUIC", tls::summary(&ch)),
                ));
                out.push(Note::Str(
                    StrKind::Fingerprint,
                    VisualClass::Quic,
                    tls::ja4(&ch, true),
                ));
            }
            return false;
        }
        *tries < 8
    }

    fn http(&mut self, c: &Ctx<'_>, out: &mut Vec<Note>) {
        let d = c.payload;
        let first = d.first().copied().unwrap_or(0);
        if !first.is_ascii_uppercase() {
            return;
        }
        let Some(h) = http::parse(d) else { return };
        if h.is_request() {
            let url = http::url(&h);
            if let Some(host) = &h.host {
                out.push(Note::Name(NameKind::Url, host.clone()));
            }
            // GET downloads to the client, POST/PUT uploads to the server.
            let to_client = !http::uploads(&h);
            let to_local = to_client == c.client_is_local();
            out.push(Note::Str(
                StrKind::File,
                VisualClass::Plain,
                file_line_url(to_local, &c.peer(), &h.method, &url),
            ));
            if http::uploads(&h)
                && let Some(ct) = &h.content_type
            {
                let mut s = format!("{} {}", h.method, ct.split(';').next().unwrap_or(ct).trim());
                if let Some(n) = h.content_length {
                    s.push(' ');
                    s.push_str(&http::human_size(n));
                }
                out.push(Note::Str(StrKind::Http, VisualClass::Plain, s));
            }
        } else if h.status != 0 {
            out.push(Note::Str(
                StrKind::Http,
                VisualClass::Plain,
                http::response_summary(&h),
            ));
        }
    }

    fn ftp(&mut self, c: &Ctx<'_>, out: &mut Vec<Note>) -> bool {
        if !c.from_client {
            if c.dir_pkts == 1
                && c.opened
                && let Some(b) = ftp::banner(c.payload)
            {
                out.push(Note::Str(StrKind::Banner, VisualClass::Plain, b));
            }
            return true;
        }
        let local = c.client_is_local();
        let Some(State::Ftp(st)) = self.state(c, || State::Ftp(Default::default())) else {
            return false;
        };
        let mut tr = Vec::new();
        st.client(c.payload, &mut tr);
        let peer = if tr.is_empty() {
            String::new()
        } else {
            c.peer()
        };
        for t in tr {
            let to_local = !t.upload == local;
            out.push(Note::Name(NameKind::File, t.path.clone()));
            out.push(Note::Str(
                StrKind::File,
                VisualClass::Plain,
                file_line_path(to_local, &peer, &t.path),
            ));
        }
        true
    }

    fn smb(&mut self, c: &Ctx<'_>, out: &mut Vec<Note>) -> bool {
        // Bulk data segments do not start with a NetBIOS + SMB header:
        // skip them before touching the state map.
        let d = c.payload;
        let header =
            d.len() >= 8 && d[0] == 0 && (d[4] == 0xfe || d[4] == 0xfd) && &d[5..8] == b"SMB";
        if !header {
            return true;
        }
        let local = c.client_is_local();
        let Some(State::Smb(st)) = self.state(c, || State::Smb(Default::default())) else {
            return false;
        };
        let mut ev = Vec::new();
        st.segment(c.payload, &mut ev);
        let peer = if ev.is_empty() {
            String::new()
        } else {
            c.peer()
        };
        for e in ev {
            match e {
                smb::SmbEvent::Tree(p) => {
                    out.push(Note::Name(NameKind::File, p.clone()));
                    out.push(Note::Str(
                        StrKind::File,
                        VisualClass::Plain,
                        format!(
                            "{} · {peer} · {}",
                            crate::markup::word("share"),
                            crate::markup::path(&p)
                        ),
                    ));
                }
                smb::SmbEvent::File { path, write } => {
                    let to_local = !write == local;
                    out.push(Note::Name(NameKind::File, path.clone()));
                    out.push(Note::Str(
                        StrKind::File,
                        VisualClass::Plain,
                        file_line_path(to_local, &peer, &path),
                    ));
                }
                smb::SmbEvent::Encrypted => {
                    out.push(Note::Str(
                        StrKind::File,
                        VisualClass::Tls,
                        format!("SMB {} · {peer}", crate::markup::word("encrypted")),
                    ));
                }
            }
        }
        true
    }

    fn nfs(&mut self, c: &Ctx<'_>, out: &mut Vec<Note>) -> bool {
        let local = c.client_is_local();
        let tcp = c.tcp;
        let Some(State::Nfs(st)) = self.state(c, || State::Nfs(Default::default())) else {
            return false;
        };
        let mut files = Vec::new();
        if tcp {
            st.tcp_segment(c.payload, &mut files);
        } else {
            st.message(c.payload, &mut files);
        }
        let peer = if files.is_empty() {
            String::new()
        } else {
            c.peer()
        };
        for f in files {
            out.push(Note::Name(NameKind::File, f.path.clone()));
            let line = match f.access {
                nfs::Access::Read => file_line_path(local, &peer, &f.path),
                nfs::Access::Write => file_line_path(!local, &peer, &f.path),
                nfs::Access::Both => format!(
                    "{} · {peer} · {}",
                    crate::markup::word("opens"),
                    crate::markup::path(&short_path(&f.path))
                ),
            };
            out.push(Note::Str(
                StrKind::File,
                VisualClass::Plain,
                format!("{line} (NFSv{})", f.version),
            ));
        }
        true
    }

    fn rsync(&mut self, c: &Ctx<'_>, out: &mut Vec<Note>) -> bool {
        if !c.from_client {
            if c.dir_pkts == 1 && c.payload.starts_with(b"@RSYNCD:") {
                let line = c.payload.split(|&b| b == b'\n').next().unwrap_or(&[]);
                out.push(Note::Str(
                    StrKind::Banner,
                    VisualClass::Plain,
                    text(line, 40),
                ));
            }
            return c.dir_pkts <= 8;
        }
        let local = c.client_is_local();
        let dir_pkts = c.dir_pkts;
        let Some(State::Rsync(module)) = self.state(c, || State::Rsync(None)) else {
            return false;
        };
        if let Some(t) = ftp::rsync_args(c.payload, module) {
            let peer = c.peer();
            let to_local = !t.upload == local;
            out.push(Note::Name(NameKind::File, t.path.clone()));
            out.push(Note::Str(
                StrKind::File,
                VisualClass::Plain,
                format!("{} (rsync)", file_line_path(to_local, &peer, &t.path)),
            ));
            return false;
        }
        dir_pkts <= 8
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn file_line_format() {
        use crate::markup::plain;
        assert_eq!(
            plain(&file_line_path(true, "10.0.0.5", "a.txt")),
            "to-us · 10.0.0.5 · a.txt"
        );
        let long = format!("\\\\srv\\{}\\posledni.xlsx", "x".repeat(60));
        let l = plain(&file_line_path(false, "10.0.0.5", &long));
        assert!(l.starts_with("from-us · 10.0.0.5 · .."), "{l}");
        assert!(l.ends_with("posledni.xlsx"));
        assert!(crate::markup::has_word(
            &file_line_path(false, "10.0.0.5", "a"),
            "from-us"
        ));
    }
}
