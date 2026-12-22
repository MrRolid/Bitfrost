//! Recognises a login sent in plain text (the CleartextLogin detector) and
//! tells the classifier which packets must not show their bytes.
//!
//! # Privacy
//!
//! This parser never keeps, hashes or measures a password or a user name.
//! It reads a client's bytes one at a time and only compares them with a
//! fixed list of protocol keywords ([`Tok`]): what does not match a keyword
//! leaves nothing behind, not even a count of its characters. A credential
//! is one bit – "there was at least one character where the protocol puts
//! the secret".
//!
//! The packets themselves would otherwise show up elsewhere (rain glyphs,
//! payload samples, entropy, server replies that repeat the user name), so
//! [`Seen::redact`] and [`Seen::secret`] tell the classifier to blank them.
//! That happens whether or not the detector is switched on.
//!
//! # Protocols (written from the RFCs)
//!
//! - FTP (RFC 959): `PASS` with an argument, except after `USER anonymous`
//!   or `USER ftp` (RFC 1635: not a credential). `AUTH TLS` (RFC 4217).
//! - POP3 (RFC 1939, 5034): `PASS`, `AUTH PLAIN`, `AUTH LOGIN`; `STLS`.
//! - SMTP (RFC 4954): `AUTH PLAIN`, `AUTH LOGIN` after EHLO; `STARTTLS`.
//!   Nothing is read once a mail transaction starts (message text).
//! - IMAP (RFC 3501, 4959): `LOGIN` (atoms, quoted strings, literals),
//!   `AUTHENTICATE PLAIN` / `LOGIN`; `STARTTLS`.
//! - Telnet (RFC 854): what the client types after a `Password:` prompt.
//! - HTTP/1.x (RFC 9110, 7617): `Authorization: Basic` and
//!   `Proxy-Authorization: Basic`, on any TCP port.
//!
//! The mail, FTP and Telnet protocols are recognised by their well-known
//! ports only. A connection whose client starts to send TLS records (after
//! STARTTLS or from the start) is encrypted: it is not read any more.

use crate::parse::{L4, Packet, tcpflag};

/// A protocol that can carry a login in plain text.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Proto {
    Ftp,
    Pop3,
    Smtp,
    Imap,
    Telnet,
    Http,
}

impl Proto {
    pub fn name(self) -> &'static str {
        match self {
            Proto::Ftp => "FTP",
            Proto::Pop3 => "POP3",
            Proto::Smtp => "SMTP",
            Proto::Imap => "IMAP",
            Proto::Telnet => "Telnet",
            Proto::Http => "HTTP Basic",
        }
    }

    fn by_port(port: u16) -> Option<Proto> {
        Some(match port {
            21 => Proto::Ftp,
            23 => Proto::Telnet,
            25 | 587 => Proto::Smtp,
            110 => Proto::Pop3,
            143 => Proto::Imap,
            _ => return None,
        })
    }
}

/// What one packet contained. Never the credential itself.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Seen {
    /// The packet completes a login in plain text.
    pub login: Option<Proto>,
    /// Do not show this packet's bytes: they may hold a credential or a
    /// server's reply that repeats the user name.
    pub redact: bool,
    /// The client is sending a credential: no parser may read the packet.
    pub secret: bool,
}

const KW: [&[u8]; 28] = [
    b"USER",
    b"PASS",
    b"AUTH",
    b"STLS",
    b"STARTTLS",
    b"LOGIN",
    b"AUTHENTICATE",
    b"EHLO",
    b"HELO",
    b"MAIL",
    b"PLAIN",
    b"TLS",
    b"SSL",
    b"ANONYMOUS",
    b"FTP",
    b"SELECT",
    b"EXAMINE",
    b"APPEND",
    b"LIST",
    b"STATUS",
    b"USERNAME",
    b"NAME",
    b"PASSWORD",
    b"PASSWD",
    b"AUTHORIZATION",
    b"PROXY-AUTHORIZATION",
    b"BASIC",
    b"PASSCODE",
];

/// Compares a word with [`KW`] character by character. Holds which
/// keywords are still possible and how far they matched; a word that is no
/// keyword leaves the empty set.
#[derive(Clone, Copy, Debug)]
struct Tok {
    cand: u32,
    pos: u8,
}

impl Tok {
    const START: Tok = Tok {
        cand: (1 << KW.len()) - 1,
        pos: 0,
    };

    #[inline]
    fn push(&mut self, b: u8) {
        if self.cand == 0 {
            return;
        }
        let c = b.to_ascii_uppercase();
        let mut left = self.cand;
        while left != 0 {
            let i = left.trailing_zeros();
            left &= left - 1;
            if KW[i as usize].get(self.pos as usize) != Some(&c) {
                self.cand &= !(1 << i);
            }
        }
        self.pos = if self.cand == 0 { 0 } else { self.pos + 1 };
    }

    /// The keyword the word was, and start over.
    fn end(&mut self) -> &'static [u8] {
        let mut left = self.cand;
        let mut hit: &'static [u8] = b"";
        while left != 0 && self.pos > 0 {
            let k = KW[left.trailing_zeros() as usize];
            left &= left - 1;
            if k.len() == self.pos as usize {
                hit = k;
            }
        }
        *self = Tok::START;
        hit
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum St {
    /// IMAP: the tag before the command.
    Tag,
    Verb,
    /// The rest of the line does not matter.
    Skip,
    /// The rest of a line that carries a user name or a credential.
    Rest,
    /// FTP `USER` argument: only "is it anonymous".
    User,
    /// `PASS` argument.
    Pass,
    /// SASL mechanism.
    Mech,
    /// SASL initial response; the number of client lines after it.
    Initial(u8),
    /// `=` as the initial response: an empty one.
    InitialEmpty,
    /// This many client lines carry the login (SASL responses, literals).
    Await(u8),
    AwaitStar,
    /// IMAP LOGIN: user name (atom, quoted, literal) and password.
    ImapUser,
    ImapUserAtom,
    ImapUserQuoted,
    ImapUserEsc,
    ImapUserLiteral,
    ImapPass,
    ImapPassQuoted,
    ImapPassLiteral,
    /// HTTP header lines.
    HName,
    HScheme,
    HCred,
    /// Telnet: nothing asked / a user name asked / a password asked / the
    /// password is being typed.
    TIdle,
    TUser,
    TPass,
    TTyping,
    /// Encrypted, or past the point where a login can come.
    Closed,
}

#[derive(Clone, Copy, Debug)]
struct Slot {
    used: bool,
    client: [u8; 16],
    server: [u8; 16],
    cport: u16,
    sport: u16,
    proto: Proto,
    last_ns: u64,
    st: St,
    /// After the current line: this many client lines still carry the login.
    then: u8,
    tok: Tok,
    /// Next expected client sequence number (None: not known yet).
    next_seq: Option<u32>,
    /// SMTP: EHLO / HELO seen. FTP: the user is anonymous.
    flag: bool,
    /// Telnet: the server's text ends in a prompt.
    prompt: St,
    /// Telnet option negotiation, per direction: bytes of a command to skip
    /// (255: inside a subnegotiation, 254: IAC seen in one).
    iac: [u8; 2],
}

const EMPTY: Slot = Slot {
    used: false,
    client: [0; 16],
    server: [0; 16],
    cport: 0,
    sport: 0,
    proto: Proto::Http,
    last_ns: 0,
    st: St::Closed,
    then: 0,
    tok: Tok::START,
    next_seq: None,
    flag: false,
    prompt: St::TIdle,
    iac: [0; 2],
};

const SETS: usize = 64;
const WAYS: usize = 8;
/// An unfinished HTTP head is forgotten after this long.
const HEAD_IDLE_NS: u64 = 10_000_000_000;

/// Per-connection state, fixed size.
pub struct Logins {
    slots: Box<[Slot]>,
    /// HTTP heads that go on in the next segment.
    heads: u32,
    next_sweep_ns: u64,
}

impl Default for Logins {
    fn default() -> Self {
        Logins {
            slots: vec![EMPTY; SETS * WAYS].into_boxed_slice(),
            heads: 0,
            next_sweep_ns: 0,
        }
    }
}

/// Data at most this far behind is a retransmission, else a new start.
const WINDOW: u32 = 1 << 20;

fn tls_record(d: &[u8]) -> bool {
    matches!(d, [0x14..=0x17, 0x03, ..])
}

/// Start of an HTTP/1.x request: the offset after the request line, and
/// whether the line ends in this segment.
fn request_line(d: &[u8]) -> Option<(usize, bool)> {
    let sp = d.iter().take(17).position(|&b| b == b' ')?;
    if sp < 3 || !d[..sp].iter().all(|b| b.is_ascii_uppercase()) {
        return None;
    }
    match d.iter().position(|&b| b == b'\n') {
        Some(nl) => {
            let line = &d[..nl];
            let line = line.strip_suffix(b"\r").unwrap_or(line);
            let v = line.len().checked_sub(9)?;
            (line[v..].starts_with(b" HTTP/1.")).then_some((nl + 1, true))
        }
        None => crate::app::http::METHODS
            .iter()
            .any(|m| m.as_bytes() == &d[..sp])
            .then_some((d.len(), false)),
    }
}

/// `METHOD http://user:secret@host/`: a credential in the request target.
fn userinfo_target(d: &[u8]) -> bool {
    let line = d.split(|&b| b == b'\n').next().unwrap_or(d);
    let Some(target) = line.split(|&b| b == b' ').nth(1) else {
        return false;
    };
    let Some(at) = target.windows(3).position(|w| w == b"://") else {
        return false;
    };
    target[at + 3..]
        .iter()
        .take_while(|&&b| !matches!(b, b'/' | b'?' | b'#'))
        .any(|&b| b == b'@')
}

impl Logins {
    fn set_of(c: &[u8; 16], s: &[u8; 16], cp: u16, sp: u16) -> usize {
        let mut h: u32 = 0x811c_9dc5;
        for &b in c
            .iter()
            .chain(s)
            .chain(&cp.to_be_bytes())
            .chain(&sp.to_be_bytes())
        {
            h = (h ^ b as u32).wrapping_mul(0x0100_0193);
        }
        ((h ^ (h >> 15)) as usize % SETS) * WAYS
    }

    fn find(&self, c: &[u8; 16], s: &[u8; 16], cp: u16, sp: u16) -> Option<usize> {
        let o = Self::set_of(c, s, cp, sp);
        (o..o + WAYS).find(|&i| {
            let x = &self.slots[i];
            x.used && x.cport == cp && x.sport == sp && &x.client == c && &x.server == s
        })
    }

    fn drop_slot(&mut self, i: usize) {
        if self.slots[i].used && self.slots[i].proto == Proto::Http {
            self.heads = self.heads.saturating_sub(1);
        }
        self.slots[i].used = false;
    }

    /// A fresh slot for a connection (its own, a free one, or the one
    /// quiet the longest).
    fn open(&mut self, c: &[u8; 16], s: &[u8; 16], cp: u16, sp: u16, proto: Proto) -> usize {
        let i = self.find(c, s, cp, sp).unwrap_or_else(|| {
            let o = Self::set_of(c, s, cp, sp);
            (o..o + WAYS)
                .min_by_key(|&i| {
                    let x = &self.slots[i];
                    if x.used { x.last_ns.max(1) } else { 0 }
                })
                .unwrap_or(o)
        });
        self.drop_slot(i);
        self.slots[i] = Slot {
            used: true,
            client: *c,
            server: *s,
            cport: cp,
            sport: sp,
            proto,
            st: line_start(proto),
            ..EMPTY
        };
        if proto == Proto::Http {
            self.heads += 1;
        }
        i
    }

    /// Look at one packet. Call it exactly once per packet, in order.
    #[inline]
    pub fn inspect(&mut self, p: &Packet<'_>, ts: u64) -> Seen {
        if p.l4 != L4::Tcp {
            return Seen::default();
        }
        if let Some(proto) = Proto::by_port(p.dport) {
            return self.client(p, ts, proto);
        }
        if let Some(proto) = Proto::by_port(p.sport) {
            return self.server(p, ts, proto);
        }
        if p.payload.is_empty() {
            return Seen::default();
        }
        if self.heads > 0 && ts >= self.next_sweep_ns {
            self.next_sweep_ns = ts.saturating_add(HEAD_IDLE_NS);
            for i in 0..self.slots.len() {
                let x = &self.slots[i];
                if x.proto == Proto::Http && ts.saturating_sub(x.last_ns) > HEAD_IDLE_NS {
                    self.drop_slot(i);
                }
            }
        }
        self.http(p, ts)
    }

    fn client(&mut self, p: &Packet<'_>, ts: u64, proto: Proto) -> Seen {
        let (c, s) = (&p.src_ip, &p.dst_ip);
        if p.tcp_flags & tcpflag::SYN != 0 {
            let i = self.open(c, s, p.sport, p.dport, proto);
            self.slots[i].last_ns = ts;
            self.slots[i].next_seq = Some(p.tcp_seq.wrapping_add(1));
            return Seen::default();
        }
        let d = p.payload;
        if d.is_empty() {
            return Seen::default();
        }
        let i = match self.find(c, s, p.sport, p.dport) {
            Some(i) => i,
            None => {
                let i = self.open(c, s, p.sport, p.dport, proto);
                // Joined in the middle: an IMAP client may be sending a
                // message whose text reads like a command.
                if proto == Proto::Imap {
                    self.slots[i].st = St::Closed;
                }
                i
            }
        };
        let x = &mut self.slots[i];
        x.last_ns = ts;
        if x.st == St::Closed {
            // Encrypted traffic is shown as such; the plain rest is not.
            return Seen {
                redact: !x.encrypted(),
                ..Seen::default()
            };
        }
        if proto != Proto::Telnet && tls_record(d) {
            x.close_encrypted();
            return Seen::default();
        }
        let mut seen = Seen {
            redact: true,
            ..Seen::default()
        };
        // A retransmission was read already.
        let end = p.tcp_seq.wrapping_add(p.payload_len);
        if let Some(n) = x.next_seq {
            if n.wrapping_sub(end) < WINDOW {
                seen.secret = true;
                return seen;
            }
            // A lost segment: go on with a new line.
            if n != p.tcp_seq && !matches!(x.st, St::Await(_)) && proto != Proto::Telnet {
                x.st = line_start(proto);
                x.then = 0;
                x.tok = Tok::START;
            }
        }
        x.next_seq = Some(end);
        let hidden = |st: St| {
            !matches!(
                st,
                St::Tag | St::Verb | St::Skip | St::TIdle | St::Closed | St::Mech
            )
        };
        seen.secret = hidden(x.st) || x.then > 0;
        for &b in d {
            if proto == Proto::Telnet {
                if x.telnet_cmd(0, b) {
                    continue;
                }
                seen.secret |= x.telnet_client(b, &mut seen.login);
            } else {
                x.line_byte(b, &mut seen.login);
                seen.secret |= hidden(x.st) || x.then > 0;
            }
        }
        seen.secret |= seen.login.is_some();
        if d.len() < p.payload_len as usize && proto != Proto::Telnet && x.st != St::Closed {
            // Cut by the snaplen: the end of this line was not seen.
            x.st = St::Skip;
            x.then = 0;
        }
        if on_host(p) {
            seen.login = None;
        }
        seen
    }

    fn server(&mut self, p: &Packet<'_>, ts: u64, proto: Proto) -> Seen {
        let (c, s) = (&p.dst_ip, &p.src_ip);
        let d = p.payload;
        if d.is_empty() {
            return Seen::default();
        }
        let greeting = matches!(proto, Proto::Imap) && d.starts_with(b"* OK");
        let i = match self.find(c, s, p.dport, p.sport) {
            Some(i) => i,
            None if greeting || proto == Proto::Telnet => self.open(c, s, p.dport, p.sport, proto),
            None => {
                return Seen {
                    redact: !tls_record(d),
                    ..Seen::default()
                };
            }
        };
        let x = &mut self.slots[i];
        x.last_ns = ts;
        if proto == Proto::Telnet {
            x.telnet_server(d);
        } else if x.encrypted() {
            return Seen::default();
        } else if matches!(x.st, St::Await(_) | St::ImapUserAtom) {
            // The server refuses to go on: no credential follows.
            let go_on = match proto {
                Proto::Smtp => d[0] == b'3',
                Proto::Pop3 => d[0] == b'+' && d.get(1) != Some(&b'O'),
                _ => d[0] == b'+' || d[0] == b'*',
            };
            if !go_on {
                x.st = line_start(proto);
                x.then = 0;
            }
        }
        Seen {
            redact: !(proto != Proto::Telnet && tls_record(d)),
            ..Seen::default()
        }
    }

    fn http(&mut self, p: &Packet<'_>, ts: u64) -> Seen {
        let d = p.payload;
        let mut seen = Seen::default();
        let (i, from) = if d[0].is_ascii_uppercase()
            && let Some((o, whole)) = request_line(d)
        {
            // A head in one segment needs no slot: try it on the stack.
            let mut x = Slot {
                proto: Proto::Http,
                st: if whole { St::HName } else { St::Skip },
                ..EMPTY
            };
            if self.heads > 0
                && let Some(i) = self.find(&p.src_ip, &p.dst_ip, p.sport, p.dport)
            {
                self.drop_slot(i);
            }
            for &b in &d[o..] {
                x.line_byte(b, &mut seen.login);
                if x.st == St::Closed {
                    break;
                }
            }
            seen.redact = seen.login.is_some() || userinfo_target(d);
            if x.st == St::Closed {
                if on_host(p) {
                    seen.login = None;
                }
                return seen;
            }
            let i = self.open(&p.src_ip, &p.dst_ip, p.sport, p.dport, Proto::Http);
            self.slots[i].st = x.st;
            self.slots[i].tok = x.tok;
            (i, d.len())
        } else if self.heads > 0 {
            if d.starts_with(b"HTTP/1.") {
                // The answer: the request's head is over.
                if let Some(i) = self.find(&p.dst_ip, &p.src_ip, p.dport, p.sport) {
                    self.drop_slot(i);
                }
                return seen;
            }
            let Some(i) = self.find(&p.src_ip, &p.dst_ip, p.sport, p.dport) else {
                return seen;
            };
            if ts.saturating_sub(self.slots[i].last_ns) > HEAD_IDLE_NS {
                self.drop_slot(i);
                return seen;
            }
            // More of a head: it may hold (the rest of) a credential.
            seen.redact = true;
            seen.secret = true;
            (i, 0)
        } else {
            return seen;
        };
        let x = &mut self.slots[i];
        x.last_ns = ts;
        let end = p.tcp_seq.wrapping_add(p.payload_len);
        if from == 0 {
            if let Some(n) = x.next_seq {
                if n.wrapping_sub(end) < WINDOW {
                    return seen;
                }
                if n != p.tcp_seq {
                    x.st = St::Skip;
                }
            }
            for &b in d {
                x.line_byte(b, &mut seen.login);
                if x.st == St::Closed {
                    break;
                }
            }
        }
        x.next_seq = Some(end);
        if x.st == St::Closed {
            self.drop_slot(i);
        } else if d.len() < p.payload_len as usize {
            x.st = St::Skip;
        }
        if on_host(p) {
            seen.login = None;
        }
        seen
    }
}

/// Traffic of a host with itself never crosses the network.
fn on_host(p: &Packet<'_>) -> bool {
    let loopback = if p.is_v6() {
        p.src_ip[..15] == [0; 15] && p.src_ip[15] == 1
    } else {
        p.src_ip[0] == 127
    };
    loopback || p.src_ip == p.dst_ip
}

fn line_start(proto: Proto) -> St {
    match proto {
        Proto::Imap => St::Tag,
        Proto::Http => St::HName,
        Proto::Telnet => St::TIdle,
        _ => St::Verb,
    }
}

impl Slot {
    fn close_encrypted(&mut self) {
        self.st = St::Closed;
        self.then = 1;
    }

    fn encrypted(&self) -> bool {
        self.st == St::Closed && self.then == 1
    }

    fn end_line(&mut self) {
        self.tok = Tok::START;
        self.st = if self.then > 0 {
            St::Await(std::mem::take(&mut self.then))
        } else {
            line_start(self.proto)
        };
    }

    /// One byte the client sent (every protocol but Telnet).
    fn line_byte(&mut self, b: u8, login: &mut Option<Proto>) {
        let eol = b == b'\n';
        let blank = matches!(b, b'\r' | b'\n');
        let sep = blank || b == b' ';
        match self.st {
            St::Closed => return,
            St::Skip | St::Rest => {}
            St::Tag => {
                if b == b' ' {
                    self.st = St::Verb;
                }
            }
            St::Verb if sep => {
                let k = self.tok.end();
                self.verb(k, b == b' ');
            }
            St::Verb => self.tok.push(b),
            St::User if blank => {
                self.flag = matches!(self.tok.end(), b"ANONYMOUS" | b"FTP");
                self.st = St::Rest;
            }
            St::User => self.tok.push(b),
            St::Pass => {
                if !blank && !self.flag {
                    *login = Some(self.proto);
                }
                self.st = St::Rest;
            }
            St::Mech if sep => {
                let lines = match self.tok.end() {
                    b"PLAIN" => 1,
                    b"LOGIN" => 2,
                    _ => 0,
                };
                self.st = St::Rest;
                if lines > 0 {
                    if b == b' ' {
                        self.st = St::Initial(lines - 1);
                    } else {
                        self.then = lines;
                    }
                }
            }
            St::Mech => self.tok.push(b),
            St::Initial(more) => {
                self.st = St::Rest;
                if blank {
                    self.then = more + 1;
                } else if b == b'=' {
                    self.st = St::InitialEmpty;
                } else {
                    self.then = more;
                    if more == 0 {
                        *login = Some(self.proto);
                    }
                }
            }
            St::InitialEmpty => self.st = St::Skip,
            St::Await(n) => {
                if b == b'*' {
                    self.st = St::AwaitStar;
                } else {
                    self.st = St::Rest;
                    self.then = n - 1;
                    if !blank && n == 1 {
                        *login = Some(self.proto);
                    }
                }
            }
            // `*` alone cancels the exchange.
            St::AwaitStar => self.st = St::Skip,
            St::ImapUser => {
                self.st = match b {
                    b'"' => St::ImapUserQuoted,
                    b'{' => St::ImapUserLiteral,
                    b' ' => St::ImapUser,
                    _ => St::ImapUserAtom,
                }
            }
            St::ImapUserAtom => {
                if b == b' ' {
                    self.st = St::ImapPass;
                }
            }
            St::ImapUserQuoted => match b {
                b'\\' => self.st = St::ImapUserEsc,
                b'"' => self.st = St::ImapUserAtom,
                _ => {}
            },
            St::ImapUserEsc => self.st = St::ImapUserQuoted,
            // `{n}` CRLF, then the user name itself.
            St::ImapUserLiteral => {
                if eol {
                    self.st = St::ImapUserAtom;
                }
                return;
            }
            St::ImapPass => {
                self.st = match b {
                    b'"' => St::ImapPassQuoted,
                    b'{' => St::ImapPassLiteral,
                    b' ' => St::ImapPass,
                    _ => {
                        if !blank {
                            *login = Some(self.proto);
                        }
                        St::Rest
                    }
                }
            }
            St::ImapPassQuoted => {
                if b != b'"' && !blank {
                    *login = Some(self.proto);
                }
                self.st = St::Rest;
            }
            St::ImapPassLiteral => {
                if eol {
                    self.st = St::Await(1);
                }
                return;
            }
            St::HName => match b {
                b'\r' => {}
                // An empty line ends the head.
                b'\n' if self.tok.pos == 0 && self.tok.cand == Tok::START.cand => {
                    self.st = St::Closed;
                    return;
                }
                b':' => {
                    let k = self.tok.end();
                    self.st = if matches!(k, b"AUTHORIZATION" | b"PROXY-AUTHORIZATION") {
                        St::HScheme
                    } else {
                        St::Skip
                    };
                }
                _ => self.tok.push(b),
            },
            St::HScheme => {
                if b == b' ' || b == b'\t' {
                    if self.tok.pos > 0 || self.tok.cand == 0 {
                        self.st = if self.tok.end() == b"BASIC" {
                            St::HCred
                        } else {
                            St::Skip
                        };
                    }
                } else {
                    self.tok.push(b);
                }
            }
            St::HCred => {
                if b != b' ' {
                    if !blank {
                        *login = Some(self.proto);
                    }
                    self.st = St::Rest;
                }
            }
            St::TIdle | St::TUser | St::TPass | St::TTyping => {}
        }
        if eol && self.st != St::Closed {
            self.end_line();
        }
    }

    fn verb(&mut self, k: &[u8], arg: bool) {
        use Proto::*;
        self.st = match (self.proto, k) {
            (Ftp, b"USER") if arg => St::User,
            (Pop3, b"USER") => St::Rest,
            (Ftp | Pop3, b"PASS") if arg => St::Pass,
            (Ftp | Pop3, b"AUTH") if arg => St::Mech,
            (Smtp, b"AUTH") if arg && self.flag => St::Mech,
            (Imap, b"AUTHENTICATE") if arg => St::Mech,
            (Imap, b"LOGIN") if arg => St::ImapUser,
            (Smtp, b"EHLO" | b"HELO") => {
                self.flag = true;
                St::Skip
            }
            // No login can follow; the message text is not read.
            (Smtp, b"MAIL") => St::Closed,
            (Imap, b"SELECT" | b"EXAMINE" | b"APPEND" | b"LIST" | b"STATUS") => St::Closed,
            _ => St::Skip,
        };
    }

    /// Skips Telnet commands (RFC 854, 855). True: `b` is not text.
    fn telnet_cmd(&mut self, dir: usize, b: u8) -> bool {
        let s = &mut self.iac[dir];
        match *s {
            0 if b == 0xff => *s = 1,
            0 => return false,
            // After IAC: SB, WILL..DONT (one option byte), IAC IAC, others.
            1 => {
                *s = match b {
                    0xfa => 255,
                    0xfb..=0xfe => 2,
                    _ => 0,
                }
            }
            255 if b == 0xff => *s = 254,
            255 => {}
            254 => *s = if b == 0xf0 { 0 } else { 255 },
            _ => *s = 0,
        }
        true
    }

    /// One typed byte. True: it belongs to a user name or a password.
    fn telnet_client(&mut self, b: u8, login: &mut Option<Proto>) -> bool {
        let eol = matches!(b, b'\r' | b'\n');
        match self.st {
            St::TUser => true,
            St::TPass if eol || b == 0 => true,
            St::TPass => {
                *login = Some(Proto::Telnet);
                self.st = St::TTyping;
                true
            }
            St::TTyping => {
                if eol {
                    self.st = St::TIdle;
                }
                true
            }
            _ => false,
        }
    }

    /// The server's text: does it end in `login:` or `Password:`?
    fn telnet_server(&mut self, d: &[u8]) {
        for &b in d {
            if self.telnet_cmd(1, b) {
                continue;
            }
            if b.is_ascii_alphabetic() {
                self.prompt = St::TIdle;
                self.tok.push(b);
            } else if b == b':' {
                self.prompt = match self.tok.end() {
                    b"LOGIN" | b"USERNAME" | b"USER" | b"NAME" => St::TUser,
                    b"PASSWORD" | b"PASSWD" | b"PASSCODE" => St::TPass,
                    _ => St::TIdle,
                };
            } else {
                self.tok = Tok::START;
                if b != b' ' && b != 0 {
                    self.prompt = St::TIdle;
                }
            }
        }
        if self.prompt != St::TIdle {
            self.st = std::mem::replace(&mut self.prompt, St::TIdle);
        }
    }
}
