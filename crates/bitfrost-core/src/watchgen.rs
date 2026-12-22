//! Synthetic conversations for the CleartextLogin and DnsTunnel detectors:
//! logins in plain text, DNS tunnels, and the normal traffic that looks
//! like them. Used by the tests, the captures in `tests/pcap/` and the
//! office demo.
//!
//! Written from the RFCs. Addresses come from the documentation ranges
//! (RFC 5737, RFC 3849), names from the reserved domains (RFC 2606).

use crate::Rng;
use crate::parse::tcpflag::{ACK, PSH, SYN};
use crate::pktgen::{self, DnsRr, Eth, Ip, Proto};

const MS: u64 = 1_000_000;
const S: u64 = 1_000 * MS;

/// A frame with its time from the start of the conversation.
pub type Timed = (u64, Vec<u8>);

pub fn base64(d: &[u8]) -> String {
    const A: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut s = String::new();
    for c in d.chunks(3) {
        let n = u32::from_be_bytes([0, c[0], *c.get(1).unwrap_or(&0), *c.get(2).unwrap_or(&0)]);
        for k in 0..4 {
            if k <= c.len() {
                s.push(A[(n >> (18 - 6 * k)) as usize & 63] as char);
            } else {
                s.push('=');
            }
        }
    }
    s
}

/// One TCP connection, seen from its first packet.
pub struct Conn {
    client: (Eth, Ip, u16),
    port: u16,
    seq: [u32; 2],
    pub t: u64,
    pub frames: Vec<Timed>,
}

impl Conn {
    /// `eth` and `ip` as the client sends them.
    pub fn open(eth: Eth, ip: Ip, cport: u16, port: u16, t: u64) -> Conn {
        let mut c = Conn {
            client: (eth, ip, cport),
            port,
            seq: [1000, 9000],
            t,
            frames: Vec::new(),
        };
        c.send(true, SYN, b"");
        c.seq[0] += 1;
        c.send(false, SYN | ACK, b"");
        c.seq[1] += 1;
        c.send(true, ACK, b"");
        c
    }

    fn send(&mut self, up: bool, flags: u8, d: &[u8]) {
        let (eth, ip, cport) = &self.client;
        let (eth, ip, sport, dport, a, b) = if up {
            (eth.clone(), *ip, *cport, self.port, 0, 1)
        } else {
            (eth.reversed(), ip.reversed(), self.port, *cport, 1, 0)
        };
        let f = pktgen::frame(
            &eth,
            ip,
            Proto::Tcp {
                sport,
                dport,
                flags,
                seq: self.seq[a],
                ack: self.seq[b],
            },
            d,
        );
        self.frames.push((self.t, f));
        self.seq[a] = self.seq[a].wrapping_add(d.len() as u32);
        self.t += 12 * MS;
    }

    pub fn up(&mut self, d: impl AsRef<[u8]>) -> &mut Conn {
        self.send(true, ACK | PSH, d.as_ref());
        self
    }

    pub fn down(&mut self, d: impl AsRef<[u8]>) -> &mut Conn {
        self.send(false, ACK | PSH, d.as_ref());
        self
    }

    /// The last frame again (a retransmission).
    pub fn again(&mut self) -> &mut Conn {
        let f = self.frames.last().expect("open sends frames").1.clone();
        self.frames.push((self.t, f));
        self.t += 12 * MS;
        self
    }
}

/// A login conversation and what the detector must say about it.
pub struct LoginCase {
    pub name: &'static str,
    /// Protocol of the alert; None: a look-alike that must stay quiet.
    pub want: Option<&'static str>,
    /// Logins in it.
    pub logins: u32,
    pub frames: Vec<Timed>,
}

pub const CLIENT_MAC: [u8; 6] = [0x02, 0x00, 0x5e, 0x10, 0x00, 0x21];
pub const SERVER_MAC: [u8; 6] = [0x02, 0x00, 0x5e, 0x10, 0x00, 0x01];

/// Every way to log in in plain text, then the look-alikes. Each case has
/// its own client address.
pub fn logins(user: &str, pass: &str) -> Vec<LoginCase> {
    let mut out: Vec<LoginCase> = Vec::new();
    let plain = base64(format!("\0{user}\0{pass}").as_bytes());
    let basic = base64(format!("{user}:{pass}").as_bytes());
    let (u64_, p64) = (base64(user.as_bytes()), base64(pass.as_bytes()));
    let mut add = |name: &'static str,
                   want: Option<&'static str>,
                   logins: u32,
                   port: u16,
                   talk: &dyn Fn(&mut Conn)| {
        let n = out.len() as u8;
        let ip = Ip::v4([192, 0, 2, 20 + n], [198, 51, 100, 7]);
        let ip = if name.ends_with("ipv6") {
            let mut a = [0u8; 16];
            a[..4].copy_from_slice(&[0x20, 0x01, 0x0d, 0xb8]);
            let mut b = a;
            a[15] = 20 + n;
            b[15] = 7;
            Ip::v6(a, b)
        } else {
            ip
        };
        let mut c = Conn::open(
            Eth::new(CLIENT_MAC, SERVER_MAC),
            ip,
            40_000 + n as u16,
            port,
            n as u64 * 3 * S,
        );
        talk(&mut c);
        out.push(LoginCase {
            name,
            want,
            logins,
            frames: c.frames,
        });
    };

    // ---- HTTP Basic
    let http = Some("HTTP Basic");
    let get = |auth: &str| {
        format!("GET /status HTTP/1.1\r\nHost: router.example\r\n{auth}Accept: */*\r\n\r\n")
    };
    let ok = "HTTP/1.1 200 OK\r\nContent-Length: 2\r\n\r\nok";
    let req = get(&format!("Authorization: Basic {basic}\r\n"));
    add("http-basic", http, 3, 80, &|c| {
        for _ in 0..3 {
            c.up(&req).down(ok);
        }
    });
    let low = get(&format!("authorization:  basic {basic}\r\n"));
    add("http-basic-ipv6", http, 1, 8080, &|c| {
        c.up(&low).down(ok);
    });
    let proxy = format!(
        "GET http://www.example.com/ HTTP/1.1\r\nHost: www.example.com\r\n\
         Proxy-Authorization: Basic {basic}\r\n\r\n"
    );
    add("http-proxy", http, 1, 3128, &|c| {
        c.up(&proxy).down(ok);
    });
    let long = format!(
        "GET /app HTTP/1.1\r\nHost: app.example\r\nCookie: s={}\r\nAuthorization: Basic {basic}\r\n\r\n",
        "c".repeat(1300)
    );
    // The head in three segments, cut inside the header name and inside
    // the credential.
    let name_cut = long.find("rization").unwrap_or(0);
    let cred_cut = long.find("Basic ").unwrap_or(0) + 10;
    add("http-split-head", http, 1, 80, &|c| {
        c.up(&long[..name_cut])
            .up(&long[name_cut..cred_cut])
            .up(&long[cred_cut..])
            .down(ok);
    });
    let dav = format!(
        "PROPFIND /files/ HTTP/1.1\r\nHost: dav.example\r\nUser-Agent: {}\r\n\
         Authorization: Basic {basic}\r\nDepth: 1\r\n\r\n",
        "dav-client/1.0 ".repeat(30)
    );
    add("http-webdav", http, 1, 80, &|c| {
        c.up(&dav).down(ok);
    });

    // ---- FTP
    let ftp = Some("FTP");
    let echo = format!("331 Password required for {user}\r\n");
    let welcome = format!("230 User {user} logged in, home is /home/{user}\r\n");
    let bye = "221 Bye\r\n";
    add("ftp", ftp, 1, 21, &|c| {
        c.down("220 ftp.example ready\r\n")
            .up(format!("USER {user}\r\n"))
            .down(&echo)
            .up(format!("PASS {pass}\r\n"))
            .again()
            .down(&welcome)
            .up("QUIT\r\n")
            .down(bye);
    });
    add("ftp-tls-refused", ftp, 1, 21, &|c| {
        c.down("220 ftp.example ready\r\n")
            .up("AUTH TLS\r\n")
            .down("502 Command not implemented\r\n")
            .up(format!("USER {user}\r\n"))
            .down(&echo)
            .up("PASS ")
            .up(pass)
            .up("\r\n")
            .down(&welcome);
    });

    // ---- POP3
    let pop = Some("POP3");
    let drop = format!("+OK {user}'s maildrop has 2 messages\r\n");
    add("pop3-user-pass", pop, 1, 110, &|c| {
        c.down("+OK POP3 server ready\r\n")
            .up(format!("USER {user}\r\n"))
            .down(format!("+OK {user} is a valid mailbox\r\n"))
            .up(format!("PASS {pass}\r\n"))
            .down(&drop);
    });
    add("pop3-auth-plain", pop, 1, 110, &|c| {
        c.down("+OK POP3 server ready\r\n")
            .up("AUTH PLAIN\r\n")
            .down("+ \r\n")
            .up(format!("{plain}\r\n"))
            .down(&drop);
    });
    add("pop3-auth-login", pop, 1, 110, &|c| {
        c.down("+OK POP3 server ready\r\n")
            .up("AUTH LOGIN\r\n")
            .down("+ VXNlcm5hbWU6\r\n")
            .up(format!("{u64_}\r\n"))
            .down("+ UGFzc3dvcmQ6\r\n")
            .up(format!("{p64}\r\n"))
            .down(&drop);
    });

    // ---- IMAP
    let imap = Some("IMAP");
    let hi = "* OK IMAP4rev1 server ready\r\n";
    let in_ = format!("a1 OK {user} logged in\r\n");
    add("imap-login", imap, 1, 143, &|c| {
        c.down(hi)
            .up(format!("a1 LOGIN {user} {pass}\r\n"))
            .down(&in_);
    });
    add("imap-login-quoted", imap, 1, 143, &|c| {
        c.down(hi)
            .up(format!("a1 login \"{user}\" \"{pass}\"\r\n"))
            .down(&in_);
    });
    add("imap-login-literal", imap, 1, 143, &|c| {
        c.down(hi)
            .up(format!("a1 LOGIN {{{}}}\r\n", user.len()))
            .down("+ go on\r\n")
            .up(format!("{user} {{{}}}\r\n", pass.len()))
            .down("+ go on\r\n")
            .up(format!("{pass}\r\n"))
            .down(&in_);
    });
    add("imap-auth-plain", imap, 1, 143, &|c| {
        c.down(hi)
            .up(format!("a1 AUTHENTICATE PLAIN {plain}\r\n"))
            .down(&in_);
    });
    add("imap-auth-login", imap, 1, 143, &|c| {
        c.down(hi)
            .up("a1 AUTHENTICATE LOGIN\r\n")
            .down("+ VXNlcm5hbWU6\r\n")
            .up(format!("{u64_}\r\n"))
            .down("+ UGFzc3dvcmQ6\r\n")
            .up(format!("{p64}\r\n"))
            .down(&in_);
    });

    // ---- SMTP
    let smtp = Some("SMTP");
    let ehlo = |c: &mut Conn, starttls: bool| {
        c.down("220 mail.example ESMTP\r\n")
            .up("EHLO pc.example\r\n")
            .down(if starttls {
                "250-mail.example\r\n250-STARTTLS\r\n250 AUTH PLAIN LOGIN CRAM-MD5\r\n"
            } else {
                "250-mail.example\r\n250 AUTH PLAIN LOGIN CRAM-MD5\r\n"
            });
    };
    add("smtp-auth-plain", smtp, 1, 587, &|c| {
        ehlo(c, false);
        c.up(format!("AUTH PLAIN {plain}\r\n"))
            .down("235 2.7.0 Authentication successful\r\n");
    });
    add("smtp-auth-plain-two-step", smtp, 1, 25, &|c| {
        ehlo(c, false);
        c.up("AUTH PLAIN\r\n")
            .down("334 \r\n")
            .up(format!("{plain}\r\n"))
            .down("235 2.7.0 Authentication successful\r\n");
    });
    add("smtp-auth-login", smtp, 1, 587, &|c| {
        ehlo(c, false);
        c.up("AUTH LOGIN\r\n")
            .down("334 VXNlcm5hbWU6\r\n")
            .up(format!("{u64_}\r\n"))
            .down("334 UGFzc3dvcmQ6\r\n")
            .up(format!("{p64}\r\n"))
            .down("535 5.7.8 Authentication failed\r\n");
    });
    add("smtp-starttls-refused", smtp, 1, 587, &|c| {
        ehlo(c, true);
        c.up("STARTTLS\r\n")
            .down("454 TLS not available due to temporary reason\r\n")
            .up(format!("AUTH LOGIN {u64_}\r\n"))
            .down("334 UGFzc3dvcmQ6\r\n")
            .up(format!("{p64}\r\n"))
            .down("235 2.7.0 Authentication successful\r\n");
    });

    // ---- Telnet
    let telnet = Some("Telnet");
    let nego: &[u8] = &[0xff, 0xfd, 0x18, 0xff, 0xfb, 0x01, 0xff, 0xfb, 0x03];
    let shell = format!("\r\nLast login: Tue Jan  6 10:00:00 on ttyS0\r\n{user}@switch:~$ ");
    add("telnet-typed", telnet, 1, 23, &|c| {
        c.down(nego)
            .up([0xff, 0xfb, 0x18, 0xff, 0xfd, 0x01, 0xff, 0xfd, 0x03])
            .down("switch login: ");
        for b in user.bytes() {
            c.up([b]).down([b]);
        }
        c.up("\r\0").down("\r\nPassword: ");
        for b in pass.bytes() {
            c.up([b]);
        }
        c.up("\r\0").down(&shell);
        for b in b"show version" {
            c.up([*b]).down([*b]);
        }
    });
    add("telnet-lines", telnet, 1, 23, &|c| {
        c.down("Username:")
            .up(format!("{user}\r\n"))
            .down("Password:")
            .up(format!("{pass}\r\n"))
            .down(&shell);
    });

    // ================ look-alikes: quiet
    let mut rng = Rng::new(9);
    let hello = pktgen::tls_client_hello("mail.example", &mut rng);
    let data = pktgen::tls_app_data(600, &mut rng);
    let tls = |c: &mut Conn| {
        c.up(&hello)
            .down(&data)
            .up(&data)
            .down(&data)
            .up(&data[..200]);
    };
    add("smtp-starttls", None, 0, 587, &|c| {
        ehlo(c, true);
        c.up("STARTTLS\r\n")
            .down("220 2.0.0 Ready to start TLS\r\n");
        tls(c);
    });
    add("imap-starttls", None, 0, 143, &|c| {
        c.down(hi).up("a1 STARTTLS\r\n").down("a1 OK Begin TLS\r\n");
        tls(c);
    });
    add("pop3-stls", None, 0, 110, &|c| {
        c.down("+OK POP3 server ready\r\n")
            .up("STLS\r\n")
            .down("+OK Begin TLS\r\n");
        tls(c);
    });
    add("ftp-auth-tls", None, 0, 21, &|c| {
        c.down("220 ftp.example ready\r\n")
            .up("AUTH TLS\r\n")
            .down("234 Proceed with negotiation\r\n");
        tls(c);
    });
    add("ftp-anonymous", None, 0, 21, &|c| {
        c.down("220 ftp.example ready\r\n")
            .up("USER anonymous\r\n")
            .down("331 Any password will do\r\n")
            .up("PASS guest@pc.example\r\n")
            .down("230 Login successful\r\n");
    });
    add("smtp-message-about-logins", None, 0, 25, &|c| {
        ehlo(c, false);
        c.up("MAIL FROM:<a@example.com>\r\n")
            .down("250 OK\r\n")
            .up("RCPT TO:<b@example.org>\r\n")
            .down("250 OK\r\n")
            .up("DATA\r\n")
            .down("354 Go ahead\r\n")
            .up("Subject: how to log in\r\n\r\nEHLO x\r\nAUTH PLAIN AGFiYwBkZWY=\r\nUSER x\r\nPASS y\r\n.\r\n")
            .down("250 OK\r\n");
    });
    add("smtp-cram-md5", None, 0, 587, &|c| {
        ehlo(c, false);
        c.up("AUTH CRAM-MD5\r\n")
            .down("334 PDE4OTYuNjk3QG1haWwuZXhhbXBsZT4=\r\n")
            .up("ZGlnZXN0IGIzOWZhNGRj\r\n")
            .down("235 OK\r\n");
    });
    add("smtp-login-refused", None, 0, 25, &|c| {
        ehlo(c, false);
        c.up("AUTH LOGIN\r\n")
            .down("538 5.7.11 Encryption required\r\n")
            .up("QUIT\r\n")
            .down(bye);
    });
    add("pop3-apop", None, 0, 110, &|c| {
        c.down("+OK ready <1896.69@pop.example>\r\n")
            .up("APOP someone c4c9334bac560ecc979e58001b3e22fb\r\n")
            .down("+OK\r\n");
    });
    add("imap-append-text", None, 0, 143, &|c| {
        c.down(hi)
            .up("a1 AUTHENTICATE CRAM-MD5\r\n")
            .down("+ PDE4OTY=\r\n")
            .up("ZGlnZXN0\r\n")
            .down("a1 OK\r\n")
            .up("a2 APPEND Drafts {44}\r\n")
            .down("+ go on\r\n")
            .up("please LOGIN with your badge\r\nx LOGIN one two\r\n")
            .down("a2 OK\r\n");
    });
    add("imap-login-disabled", None, 0, 143, &|c| {
        c.down(hi)
            .up("a1 LOGIN {4}\r\n")
            .down("a1 NO LOGIN is disabled\r\n")
            .up("a2 LOGOUT now please\r\n")
            .down("* BYE\r\n");
    });
    let bearer = get("Authorization: Bearer 0123456789abcdef\r\n");
    let digest = get("Authorization: Digest username=\"someone\", response=\"6629fae4\"\r\n");
    add("http-other-schemes", None, 0, 80, &|c| {
        c.up(&bearer)
            .down("HTTP/1.1 401 Unauthorized\r\nWWW-Authenticate: Basic realm=\"x\"\r\n\r\n")
            .up(&digest)
            .down(ok);
    });
    add("http-body-about-basic", None, 0, 80, &|c| {
        c.up(
            "POST /wiki HTTP/1.1\r\nHost: wiki.example\r\nContent-Length: 44\r\n\r\n\
              text:\r\nAuthorization: Basic QWxhZGRpbjpv\r\n\r\n",
        )
        .down("HTTP/1.1 200 OK\r\n\r\nAuthorization: Basic QWxhZGRpbjpv\r\n");
    });
    add("telnet-no-login", None, 0, 23, &|c| {
        c.down("\r\nLast login: Tue Jan  6 10:00:00 on ttyS0\r\nPassword: expires soon\r\n> ")
            .up("help\r\n")
            .down("commands: ...\r\n> ");
    });
    out
}

/// DNS traffic of one client and what the detector must say about it.
pub struct DnsCase {
    pub name: &'static str,
    /// The tunnel's domain; None: a look-alike that must stay quiet.
    pub want: Option<&'static str>,
    /// Extra `dns_tunnel_ignore` entries for this case.
    pub ignore: Option<&'static str>,
    pub frames: Vec<Timed>,
}

/// Question type numbers.
pub mod qt {
    pub const A: u16 = 1;
    pub const CNAME: u16 = 5;
    pub const NULL: u16 = 10;
    pub const PTR: u16 = 12;
    pub const TXT: u16 = 16;
    pub const SRV: u16 = 33;
}

const B32: &[u8; 32] = b"abcdefghijklmnopqrstuvwxyz234567";
const HEX: &[u8; 16] = b"0123456789abcdef";

fn text(rng: &mut Rng, alphabet: &[u8], n: usize) -> String {
    (0..n)
        .map(|_| alphabet[rng.below(alphabet.len() as u32) as usize] as char)
        .collect()
}

/// A question and its answer, sent by `client` to `server`.
pub struct DnsPair {
    pub question: Vec<u8>,
    pub answer: Vec<u8>,
}

/// One exchange over UDP.
#[allow(clippy::too_many_arguments)]
pub fn dns_pair(
    eth: Eth,
    client: [u8; 4],
    server: [u8; 4],
    id: u16,
    name: &str,
    qtype: u16,
    rrs: &[DnsRr<'_>],
) -> DnsPair {
    let ip = Ip::v4(client, server);
    let (sport, dport) = (20_000 + id % 30_000, 53);
    DnsPair {
        question: pktgen::frame(
            &eth,
            ip,
            Proto::Udp { sport, dport },
            &pktgen::dns_query(id, name, qtype),
        ),
        answer: pktgen::frame(
            &eth.reversed(),
            ip.reversed(),
            Proto::Udp {
                sport: dport,
                dport: sport,
            },
            &pktgen::dns_answer(id, name, qtype, 0, rrs),
        ),
    }
}

/// Exchange `k` of a DNS tunnel under `domain`: two long encoded labels up,
/// a TXT record of encoded data down.
pub fn tunnel_pair(
    eth: Eth,
    client: [u8; 4],
    server: [u8; 4],
    k: u16,
    domain: &str,
    rng: &mut Rng,
) -> DnsPair {
    let name = format!("{}.{}.{domain}", text(rng, B32, 56), text(rng, B32, 48));
    let mut data = vec![180];
    data.extend_from_slice(text(rng, B32, 180).as_bytes());
    let rr = [DnsRr::Raw(&name, qt::TXT, &data, 0)];
    dns_pair(eth, client, server, 0x4000 + k, &name, qt::TXT, &rr)
}

const RESOLVER: [u8; 4] = [192, 0, 2, 1];

struct Dns {
    client: [u8; 4],
    id: u16,
    t: u64,
    step: u64,
    frames: Vec<Timed>,
}

impl Dns {
    fn ask(&mut self, name: &str, qtype: u16, rrs: &[DnsRr<'_>]) {
        self.ask_to(self.client, RESOLVER, name, qtype, rrs);
        self.t += self.step;
    }

    fn ask_to(&mut self, c: [u8; 4], s: [u8; 4], name: &str, qtype: u16, rrs: &[DnsRr<'_>]) {
        self.id += 1;
        let p = dns_pair(
            Eth::new(CLIENT_MAC, SERVER_MAC),
            c,
            s,
            self.id,
            name,
            qtype,
            rrs,
        );
        self.frames.push((self.t, p.question));
        self.frames.push((self.t + 9 * MS, p.answer));
    }

    fn a(&mut self, name: &str) {
        self.ask(name, qt::A, &[DnsRr::A(name, [198, 51, 100, 9], 60)]);
    }

    fn txt(&mut self, name: &str, data: &str) {
        let mut d = Vec::new();
        for c in data.as_bytes().chunks(255) {
            d.push(c.len() as u8);
            d.extend_from_slice(c);
        }
        self.ask(name, qt::TXT, &[DnsRr::Raw(name, qt::TXT, &d, 300)]);
    }
}

/// Tunnels of different kinds, then the known look-alikes (each busier
/// than a normal client). Each case has its own client address.
pub fn dns() -> Vec<DnsCase> {
    let mut out: Vec<DnsCase> = Vec::new();
    let mut add = |name: &'static str,
                   want: Option<&'static str>,
                   ignore: Option<&'static str>,
                   per_s: u64,
                   talk: &dyn Fn(&mut Dns, &mut Rng)| {
        let n = out.len() as u8;
        let mut d = Dns {
            client: [192, 0, 2, 100 + n],
            id: n as u16 * 1000,
            t: n as u64 * 150 * S,
            step: S / per_s,
            frames: Vec::new(),
        };
        talk(&mut d, &mut Rng::new(100 + n as u64));
        d.frames.sort_by_key(|f| f.0);
        out.push(DnsCase {
            name,
            want,
            ignore,
            frames: d.frames,
        });
    };

    // ---- tunnels
    add("tunnel-txt", Some("example.com"), None, 5, &|d, r| {
        for _ in 0..200 {
            let q = format!("{}.{}.t.example.com", text(r, B32, 56), text(r, B32, 40));
            let a = text(r, B32, 180);
            d.txt(&q, &a);
        }
    });
    add("tunnel-null", Some("example.net"), None, 20, &|d, r| {
        for _ in 0..400 {
            let q = format!("{}.{}.example.net", text(r, B32, 60), text(r, B32, 60));
            let a = pktgen::random(600, r);
            d.ask(&q, qt::NULL, &[DnsRr::Raw(&q, qt::NULL, &a, 0)]);
        }
    });
    // Upload only, with ordinary A questions and short answers.
    add("tunnel-a-upload", Some("example.org"), None, 4, &|d, r| {
        for _ in 0..250 {
            let q = format!("{}.{}.example.org", text(r, HEX, 60), text(r, HEX, 60));
            d.a(&q);
        }
    });
    // Download only: short counting names, large TXT answers.
    add(
        "tunnel-txt-download",
        Some("example.test"),
        None,
        2,
        &|d, r| {
            for k in 0..150 {
                let a = text(r, B32, 400);
                d.txt(&format!("{k}.f.example.test"), &a);
            }
        },
    );
    // Seen twice: the client asks the resolver, the resolver asks on.
    add(
        "tunnel-through-resolver",
        Some("example.com"),
        None,
        5,
        &|d, r| {
            for _ in 0..200 {
                let q = format!("{}.{}.example.com", text(r, B32, 56), text(r, B32, 40));
                let me = d.client;
                d.ask_to(me, [192, 0, 2, 53], &q, qt::TXT, &[]);
                d.t += 2 * MS;
                d.ask_to([192, 0, 2, 53], [203, 0, 113, 53], &q, qt::TXT, &[]);
                d.t += d.step;
            }
        },
    );

    // ---- look-alikes
    add("cdn-hosts", None, None, 5, &|d, r| {
        for k in 0..400 {
            let host = format!("r{}---sn-{}.cdn.example.net", k % 9, text(r, B32, 8));
            let edge = format!("{}.edge.example.org", text(r, B32, 14));
            d.ask(
                &host,
                qt::A,
                &[
                    DnsRr::Cname(&host, &edge, 60),
                    DnsRr::A(&edge, [198, 51, 100, 3], 20),
                ],
            );
        }
    });
    add("cloud-hosts", None, None, 3, &|d, r| {
        for k in 0..300u32 {
            let h = format!("ec2-203-0-113-{}.eu-central-1.compute.example.com", k % 250);
            d.a(&h);
            // Resources named by a random id.
            let id = [8, 4, 4, 4, 12].map(|n| text(r, HEX, n)).join("-");
            if k % 4 == 0 {
                d.a(&format!("{id}.blob.example.com"));
            }
        }
    });
    add("dnsbl", None, None, 5, &|d, r| {
        for k in 0..400 {
            let ip: Vec<String> = (0..4).map(|_| r.below(256).to_string()).collect();
            let q = format!("{}.zen.example.org", ip.join("."));
            d.a(&q);
            // A listed sender: the reason as text.
            if k % 6 == 0 {
                d.txt(&q, "https://www.example.org/query/listed");
            }
            // IPv6 senders: 32 nibbles.
            if k % 5 == 0 {
                let n: Vec<String> = (0..32).map(|_| text(r, HEX, 1)).collect();
                d.a(&format!("{}.zen.example.org", n.join(".")));
            }
        }
    });
    add("antivirus-lookups", None, None, 1, &|d, r| {
        for _ in 0..140 {
            let q = format!("{}.{}.av.example.com", text(r, B32, 50), text(r, B32, 26));
            d.a(&q);
        }
    });
    // A full scan: as much data as a tunnel. Only the ignore list knows.
    add(
        "antivirus-full-scan",
        None,
        Some("av.example.com"),
        20,
        &|d, r| {
            for _ in 0..800 {
                let q = format!("{}.{}.av.example.com", text(r, B32, 50), text(r, B32, 40));
                d.txt(&q, "clean");
            }
        },
    );
    add("reverse-dns", None, None, 10, &|d, r| {
        for k in 0..500u32 {
            let q = if k % 2 == 0 {
                format!("{}.113.0.203.in-addr.arpa", k % 256)
            } else {
                let n: Vec<String> = (0..32).map(|_| text(r, HEX, 1)).collect();
                format!("{}.ip6.arpa", n.join("."))
            };
            let host = format!("host-{k}.example.net");
            d.ask(&q, qt::PTR, &[DnsRr::Ptr(&q, &host, 300)]);
        }
    });
    add("mdns", None, None, 10, &|d, _| {
        for k in 0..300u32 {
            let f = pktgen::frame(
                &Eth::new(CLIENT_MAC, [0x01, 0, 0x5e, 0, 0, 0xfb]),
                Ip::v4(d.client, [224, 0, 0, 251]),
                Proto::Udp {
                    sport: 5353,
                    dport: 5353,
                },
                &pktgen::dns_query(
                    0,
                    &format!("speaker-{k}-1a2b3c4d5e6f7a8b9c0d1e2f.local"),
                    qt::TXT,
                ),
            );
            d.frames.push((d.t, f));
            d.t += d.step;
        }
    });
    add("dns-sd", None, None, 5, &|d, r| {
        for k in 0..200u32 {
            let q = format!(
                "Office-Printer-{k}-{}._ipp._tcp.example.com",
                text(r, HEX, 12)
            );
            d.txt(
                &q,
                &format!("txtvers=1 rp=ipp/print ty={}", "x".repeat(200)),
            );
            d.ask(&q, qt::SRV, &[]);
        }
    });
    add("mail-policy", None, None, 10, &|d, r| {
        // A mail server checks SPF, DKIM and DMARC of many senders ...
        for k in 0..150u32 {
            let dom = format!("sender{k}.example");
            d.txt(
                &format!("mail.{dom}"),
                "v=spf1 include:_spf.example.net ~all",
            );
            d.txt(
                &format!("s{k}._domainkey.{dom}"),
                &format!("v=DKIM1; k=rsa; p={}", text(r, B32, 392)),
            );
            d.txt(&format!("_dmarc.{dom}"), "v=DMARC1; p=reject");
        }
        // ... and of many customers of one mail service.
        for k in 0..25u32 {
            d.txt(
                &format!("s{k}._domainkey.example.com"),
                &format!("v=DKIM1; k=rsa; p={}", text(r, B32, 392)),
            );
        }
    });
    add("tracking", None, None, 1, &|d, r| {
        for _ in 0..200 {
            let host = format!("{}.track.example.net", text(r, HEX, 32));
            d.ask(
                &host,
                qt::A,
                &[
                    DnsRr::Cname(&host, "collect.example.org", 60),
                    DnsRr::A("collect.example.org", [203, 0, 113, 4], 60),
                ],
            );
        }
    });
    // One answer after another for the same few names (0x20 case mixing).
    add("mixed-case", None, None, 10, &|d, r| {
        for _ in 0..600 {
            let q: String = "download-0123456789abcdef0123.cdn.example.com"
                .chars()
                .map(|c| {
                    if r.below(2) == 0 {
                        c.to_ascii_uppercase()
                    } else {
                        c
                    }
                })
                .collect();
            d.txt(&q, "short");
        }
    });
    out
}

/// Every way a user name or password could still be recognised: all
/// [`TRACE`]-byte pieces of both, plain and in every Base64 form the
/// protocols send. No output of the program may contain one (tests).
pub fn traces(user: &str, pass: &str) -> std::collections::BTreeSet<Vec<u8>> {
    let mut out = std::collections::BTreeSet::new();
    for s in [
        user.to_string(),
        pass.to_string(),
        base64(user.as_bytes()),
        base64(pass.as_bytes()),
        base64(format!("{user}:{pass}").as_bytes()),
        base64(format!("\0{user}\0{pass}").as_bytes()),
    ] {
        out.extend(
            s.trim_end_matches('=')
                .as_bytes()
                .windows(TRACE)
                .map(<[u8]>::to_vec),
        );
    }
    out
}

pub const TRACE: usize = 5;

/// The first of `traces` found in `hay`.
pub fn find_trace<'a>(
    hay: &[u8],
    traces: &'a std::collections::BTreeSet<Vec<u8>>,
) -> Option<&'a [u8]> {
    hay.windows(TRACE)
        .find_map(|w| traces.get(w))
        .map(Vec::as_slice)
}
