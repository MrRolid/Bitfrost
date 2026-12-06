//! Promo mode (SPEC 8.1): realistic-looking but fake identifiers for filming
//! videos. Every real value maps to a fake one through HMAC-SHA256 with a
//! random key that lives only in memory, so within one run the same real
//! address, MAC or name always gets the same fake one (the animation stays
//! consistent) and nothing can be reversed after the run.

use std::net::{Ipv4Addr, Ipv6Addr};

use sha2::{Digest, Sha256};

use crate::markup::{self, Piece, SpanKind};

/// `promo_ip`: how much of an IP address is replaced.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum PromoIp {
    /// IPv4: first two octets kept, last two fake; IPv6: the /32 kept.
    #[default]
    Partial,
    /// The whole address is fake (private stays private-looking, public
    /// stays public-looking).
    Full,
}

/// `promo_domains`: public domains (SNI, DNS).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum PromoDomains {
    #[default]
    Keep,
    Fake,
}

impl PromoIp {
    pub fn parse(s: &str) -> Option<PromoIp> {
        match s.trim().to_ascii_lowercase().as_str() {
            "partial" => Some(PromoIp::Partial),
            "full" => Some(PromoIp::Full),
            _ => None,
        }
    }
}

impl PromoDomains {
    pub fn parse(s: &str) -> Option<PromoDomains> {
        match s.trim().to_ascii_lowercase().as_str() {
            "keep" => Some(PromoDomains::Keep),
            "fake" => Some(PromoDomains::Fake),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct PromoConfig {
    pub ip: PromoIp,
    pub domains: PromoDomains,
}

pub struct Promo {
    key: [u8; 32],
    pub cfg: PromoConfig,
}

impl std::fmt::Debug for Promo {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        // Never print the key.
        f.debug_struct("Promo").field("cfg", &self.cfg).finish()
    }
}

/// Generic host names used for fakes (not identifying).
pub const HOSTS: &[&str] = &[
    "desk-pc",
    "laptop",
    "printer",
    "nas",
    "tv",
    "phone",
    "tablet",
    "camera",
    "router",
    "server",
    "workstation",
    "media-box",
    "speaker",
    "thermostat",
    "dev-box",
    "kiosk",
];
/// Generic directory names used for fakes (not identifying).
pub const DIRS: &[&str] = &[
    "projects", "shared", "home", "data", "docs", "backup", "media", "team", "archive", "users",
    "reports", "assets",
];
const SYL: &[&str] = &[
    "lu", "mo", "ra", "ve", "xa", "no", "ti", "ka", "zen", "bri", "qua", "sol", "vi", "dor", "pex",
    "fin", "ly", "tor", "mi", "sa",
];
const KEEP_LABELS: &[&str] = &["www", "api", "cdn", "mail", "static", "img", "m"];

impl Promo {
    /// New mapping with a fresh random key (kept only in memory).
    pub fn new(cfg: PromoConfig) -> Promo {
        let mut key = [0u8; 32];
        if getrandom::fill(&mut key).is_err() {
            // No OS randomness: fall back to time and address entropy
            // (still never written anywhere).
            let t = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0);
            let a = &key as *const _ as usize as u128;
            key = Sha256::digest((t ^ (a << 64)).to_le_bytes()).into();
        }
        Promo { key, cfg }
    }

    /// Fixed key (tests).
    pub fn with_key(key: [u8; 32], cfg: PromoConfig) -> Promo {
        Promo { key, cfg }
    }

    fn mac_of(&self, kind: u8, v: &[u8]) -> [u8; 32] {
        // HMAC-SHA256 (RFC 2104), block size 64.
        let mut k = [0u8; 64];
        k[..32].copy_from_slice(&self.key);
        let mut inner = Sha256::new();
        inner.update(k.map(|b| b ^ 0x36));
        inner.update([kind]);
        inner.update(v);
        let ih = inner.finalize();
        let mut outer = Sha256::new();
        outer.update(k.map(|b| b ^ 0x5c));
        outer.update(ih);
        outer.finalize().into()
    }

    fn pick<'a>(&self, kind: u8, v: &str, list: &[&'a str]) -> (&'a str, u32) {
        let h = self.mac_of(kind, v.as_bytes());
        let i = u32::from_le_bytes([h[0], h[1], h[2], h[3]]);
        let n = u32::from_le_bytes([h[4], h[5], h[6], h[7]]);
        (list[i as usize % list.len()], 10 + n % 90)
    }

    pub fn ipv4(&self, a: Ipv4Addr) -> Ipv4Addr {
        let o = a.octets();
        if a.is_unspecified() || a.is_loopback() || a.is_broadcast() || a.is_multicast() {
            return a;
        }
        let mut ctr = 0u8;
        loop {
            let mut v = o.to_vec();
            v.push(ctr);
            let h = self.mac_of(4, &v);
            let last = 1 + h[3] % 254;
            let fake = match self.cfg.ip {
                PromoIp::Partial => [o[0], o[1], h[2], last],
                PromoIp::Full => match o {
                    [10, ..] => [10, h[1], h[2], last],
                    [172, b, ..] if (16..32).contains(&b) => [172, 16 + h[1] % 16, h[2], last],
                    [192, 168, ..] => [192, 168, h[2], last],
                    [100, b, ..] if (64..128).contains(&b) => [100, 64 + h[1] % 64, h[2], last],
                    [169, 254, ..] => [169, 254, h[2], last],
                    _ => [1 + h[0] % 223, h[1], h[2], last],
                },
            };
            let f = Ipv4Addr::from(fake);
            let public_ok = self.cfg.ip == PromoIp::Partial || !is_public4(a) || is_public4(f);
            // Never the real /24: a fake in the real subnet could be another
            // real device's address (and would give the subnet away).
            let other_net = fake[..3] != o[..3];
            if (other_net && public_ok) || ctr == 255 {
                return f;
            }
            ctr += 1;
        }
    }

    pub fn ipv6(&self, a: Ipv6Addr) -> Ipv6Addr {
        if let Some(v4) = a.to_ipv4_mapped() {
            return self.ipv4(v4).to_ipv6_mapped();
        }
        let o = a.octets();
        if a.is_unspecified() || a.is_loopback() || a.is_multicast() {
            return a;
        }
        let h = self.mac_of(6, &o);
        let mut f = o;
        let keep = match self.cfg.ip {
            PromoIp::Partial => 4,
            PromoIp::Full if o[0] == 0xfe && o[1] & 0xc0 == 0x80 => 8, // link-local prefix
            PromoIp::Full => 0,
        };
        f[keep..].copy_from_slice(&h[keep..16]);
        if self.cfg.ip == PromoIp::Full && keep == 0 {
            if o[0] & 0xfe == 0xfc {
                f[0] = 0xfd; // unique local stays unique local
            } else {
                f[0] = 0x20 | (h[0] & 0x1f); // global unicast 2000::/3
                if f[0] == 0x20 && f[1] == 0x01 && f[2] == 0x0d && f[3] == 0xb8 {
                    f[2] = 0x0e;
                }
            }
        }
        if f == o {
            f[15] ^= 1;
        }
        Ipv6Addr::from(f)
    }

    /// An IP in text form; anything unparsable becomes a fake host name.
    pub fn ip_str(&self, s: &str) -> String {
        let t = s.trim();
        if let Ok(a) = t.parse::<Ipv4Addr>() {
            self.ipv4(a).to_string()
        } else if let Ok(a) = t.trim_matches(['[', ']']).parse::<Ipv6Addr>() {
            self.ipv6(a).to_string()
        } else {
            self.host(t)
        }
    }

    /// MAC: the vendor prefix (OUI) stays, the rest is fake.
    pub fn mac(&self, s: &str) -> String {
        let sep = if s.contains('-') { '-' } else { ':' };
        let bytes: Vec<u8> = s
            .split([':', '-'])
            .filter_map(|p| u8::from_str_radix(p, 16).ok())
            .collect();
        if bytes.len() != 6 {
            return self.host(s);
        }
        if bytes.iter().all(|&b| b == 0xff) || bytes.iter().all(|&b| b == 0) {
            return s.to_string();
        }
        let h = self.mac_of(7, &bytes);
        let mut f = [bytes[0], bytes[1], bytes[2], h[0], h[1], h[2]];
        if f[3..] == bytes[3..] {
            f[5] ^= 1;
        }
        let upper = s.chars().any(|c| c.is_ascii_uppercase());
        let parts: Vec<String> = f
            .iter()
            .map(|b| {
                if upper {
                    format!("{b:02X}")
                } else {
                    format!("{b:02x}")
                }
            })
            .collect();
        parts.join(&sep.to_string())
    }

    /// Local name (mDNS, DHCP, NetBIOS, service instance): a plausible
    /// generic one; a `.local`-like suffix and the letter case style stay.
    pub fn host(&self, s: &str) -> String {
        if s.is_empty() {
            return String::new();
        }
        let lower = s.to_ascii_lowercase();
        let suffix = [
            ".local",
            ".lan",
            ".home.arpa",
            ".home",
            ".internal",
            ".localdomain",
        ]
        .iter()
        .find(|t| lower.ends_with(*t))
        .map(|t| &s[s.len() - t.len()..])
        .unwrap_or("");
        let base = &s[..s.len() - suffix.len()];
        let (name, n) = self.pick(1, base, HOSTS);
        let out = format!("{name}-{n}");
        let letters: Vec<char> = base.chars().filter(|c| c.is_alphabetic()).collect();
        let all_upper = !letters.is_empty() && letters.iter().all(|c| c.is_uppercase());
        let out = if all_upper { out.to_uppercase() } else { out };
        format!("{out}{suffix}")
    }

    fn dir(&self, s: &str) -> String {
        let (d, n) = self.pick(2, s, DIRS);
        if n % 3 == 0 {
            format!("{d}-{n}")
        } else {
            d.to_string()
        }
    }

    /// Generic file name words used for fakes (not identifying).
    pub const FILE_KINDS: &'static [&'static str] = &[
        "photo", "video", "audio", "document", "sheet", "slides", "archive", "database", "file",
    ];

    fn file(&self, s: &str) -> String {
        let (stem, ext) = split_ext(s);
        let base = match ext.to_ascii_lowercase().trim_start_matches('.') {
            "jpg" | "jpeg" | "png" | "heic" | "gif" | "webp" | "raw" => "photo",
            "mp4" | "mkv" | "mov" | "avi" | "webm" => "video",
            "mp3" | "flac" | "wav" | "ogg" | "m4a" => "audio",
            "pdf" | "doc" | "docx" | "odt" | "txt" | "md" | "rtf" => "document",
            "xls" | "xlsx" | "ods" | "csv" => "sheet",
            "ppt" | "pptx" | "odp" => "slides",
            "zip" | "gz" | "tgz" | "7z" | "rar" | "xz" | "bz2" | "zst" => "archive",
            "sql" | "db" | "sqlite" | "bak" => "database",
            _ => "file",
        };
        let n = u32::from_le_bytes(
            self.mac_of(3, stem.as_bytes())[..4]
                .try_into()
                .unwrap_or([0; 4]),
        );
        format!("{base}-{}{ext}", 10 + n % 90)
    }

    /// Local path or share: every component replaced, separators, a `..`
    /// prefix, a trailing separator and the file extension stay.
    pub fn path(&self, s: &str) -> String {
        let mut out = String::with_capacity(s.len());
        let (lead, rest) = match s.strip_prefix("..") {
            Some(r) => ("..", r),
            None => ("", s),
        };
        out.push_str(lead);
        let unc = rest.starts_with("\\\\") || rest.starts_with("//");
        let comps: Vec<(&str, Option<char>)> = split_keep(rest);
        let last_named = comps.iter().rposition(|(c, _)| !c.is_empty());
        let mut first_named = true;
        for (i, (c, sep)) in comps.iter().enumerate() {
            if !c.is_empty() {
                let fake = if unc && first_named {
                    self.host(c)
                } else if Some(i) == last_named && has_ext(c) {
                    self.file(c)
                } else {
                    self.dir(c)
                };
                first_named = false;
                out.push_str(&fake);
            }
            if let Some(sep) = sep {
                out.push(*sep);
            }
        }
        out
    }

    /// Public domain: kept, or (promo_domains = "fake") made-up labels with
    /// the same top-level domain.
    pub fn domain(&self, s: &str) -> String {
        if self.cfg.domains == PromoDomains::Keep {
            return s.to_string();
        }
        let labels: Vec<&str> = s.trim_end_matches('.').split('.').collect();
        if labels.len() < 2 {
            return self.host(s);
        }
        let tld_n = if labels.len() >= 3 && labels[labels.len() - 2].len() <= 3 {
            2 // co.uk, com.au
        } else {
            1
        };
        let mut out: Vec<String> = Vec::new();
        for (i, l) in labels.iter().enumerate() {
            if i >= labels.len() - tld_n
                || (i + tld_n + 1 < labels.len() && KEEP_LABELS.contains(l))
            {
                out.push((*l).to_string());
            } else {
                let h = self.mac_of(5, l.as_bytes());
                let n = 2 + (h[0] % 2) as usize;
                let w: String = (0..n).map(|k| SYL[h[1 + k] as usize % SYL.len()]).collect();
                out.push(w);
            }
        }
        out.join(".")
    }

    /// A DNS-like name decided at render time.
    pub fn name(&self, s: &str) -> String {
        if s.parse::<std::net::IpAddr>().is_ok() {
            self.ip_str(s)
        } else if markup::is_local_name(s) {
            self.host(s)
        } else {
            self.domain(s)
        }
    }

    /// URL: `[scheme://]host[:port][/path]`. The host follows `name`; the
    /// path is always faked (it names files and may carry private data),
    /// the query and fragment are dropped.
    pub fn url(&self, s: &str) -> String {
        let (scheme, rest) = match s.find("://") {
            Some(i) => (&s[..i + 3], &s[i + 3..]),
            None => ("", s),
        };
        let (hostport, path) = match rest.find('/') {
            Some(i) => (&rest[..i], &rest[i..]),
            None => (rest, ""),
        };
        let (host, port) = match hostport.rsplit_once(':') {
            Some((h, p)) if p.chars().all(|c| c.is_ascii_digit()) && !h.contains(':') => {
                (h, &hostport[h.len()..])
            }
            _ => (hostport, ""),
        };
        let path = if path.is_empty() {
            String::new()
        } else {
            let p = path.split(['?', '#']).next().unwrap_or("");
            if p == "/" {
                p.to_string()
            } else {
                self.path(p)
            }
        };
        let host = if host.is_empty() {
            String::new()
        } else {
            self.name(host)
        };
        format!("{scheme}{host}{port}{path}")
    }

    /// Free text (banners, protocol text): IP and MAC literals and local
    /// names found in it are replaced.
    pub fn scrub(&self, s: &str) -> String {
        let mut out = String::with_capacity(s.len());
        let mut tok = String::new();
        let flush = |tok: &mut String, out: &mut String| {
            if !tok.is_empty() {
                out.push_str(&self.token(tok));
                tok.clear();
            }
        };
        for c in s.chars() {
            if c.is_whitespace() || "()[]<>,;\"'=".contains(c) && !(c == '[' || c == ']') {
                flush(&mut tok, &mut out);
                out.push(c);
            } else {
                tok.push(c);
            }
        }
        flush(&mut tok, &mut out);
        out
    }

    fn token(&self, t: &str) -> String {
        let core = t.trim_end_matches(['.', ':', '!', '?']);
        let tail = &t[core.len()..];
        let core = core.trim_start_matches('[');
        let head = &t[..t.len() - tail.len() - core.len()];
        // ip:port
        if let Some((h, p)) = core.rsplit_once(':')
            && h.parse::<Ipv4Addr>().is_ok()
            && p.chars().all(|c| c.is_ascii_digit())
        {
            return format!("{head}{}:{p}{tail}", self.ip_str(h));
        }
        let bare = core.trim_end_matches(']');
        let close = &core[bare.len()..];
        if bare.parse::<Ipv4Addr>().is_ok() || bare.parse::<Ipv6Addr>().is_ok() {
            return format!("{head}{}{close}{tail}", self.ip_str(bare));
        }
        if is_mac(bare) {
            return format!("{head}{}{close}{tail}", self.mac(bare));
        }
        if bare.contains('.')
            && markup::is_local_name(bare)
            && bare.chars().any(|c| c.is_alphabetic())
        {
            return format!("{head}{}{close}{tail}", self.host(bare));
        }
        t.to_string()
    }

    /// Render a marked-up string with every identifier span faked (words
    /// are left to the caller: `word` translates a key).
    pub fn render(&self, s: &str, word: &dyn Fn(&str) -> String) -> String {
        let mut out = String::with_capacity(s.len());
        for p in markup::pieces(s) {
            match p {
                Piece::Text(t) => out.push_str(&self.scrub(t)),
                Piece::Span(k, v) => out.push_str(&match k {
                    SpanKind::Word => word(v),
                    SpanKind::Ip => self.ip_str(v),
                    SpanKind::Mac => self.mac(v),
                    SpanKind::Host => self.host(v),
                    SpanKind::Path => self.path(v),
                    SpanKind::Domain => self.domain(v),
                    SpanKind::Url => self.url(v),
                    // `pieces` ends before the trailer.
                    SpanKind::Meta => String::new(),
                }),
            }
        }
        out
    }
}

fn is_public4(a: Ipv4Addr) -> bool {
    let o = a.octets();
    !(a.is_private()
        || a.is_loopback()
        || a.is_link_local()
        || a.is_multicast()
        || a.is_broadcast()
        || a.is_unspecified()
        || a.is_documentation()
        || o[0] == 0
        || o[0] >= 224
        || (o[0] == 100 && (64..128).contains(&o[1]))
        || (o[0] == 198 && (o[1] == 18 || o[1] == 19))
        || (o[0] == 192 && o[1] == 0 && o[2] == 0))
}

fn is_mac(s: &str) -> bool {
    let parts: Vec<&str> = s.split([':', '-']).collect();
    parts.len() == 6
        && parts
            .iter()
            .all(|p| p.len() == 2 && p.chars().all(|c| c.is_ascii_hexdigit()))
}

/// Split into components, each with the separator that follows it.
fn split_keep(s: &str) -> Vec<(&str, Option<char>)> {
    let mut out = Vec::new();
    let mut start = 0;
    for (i, c) in s.char_indices() {
        if c == '/' || c == '\\' {
            out.push((&s[start..i], Some(c)));
            start = i + c.len_utf8();
        }
    }
    out.push((&s[start..], None));
    out
}

fn split_ext(s: &str) -> (&str, &str) {
    // Multi-part extensions like .tar.gz / .sql.gz: short alphanumeric parts.
    let mut cut = s.len();
    let mut rest = s;
    while let Some(i) = rest.rfind('.') {
        let ext = &rest[i + 1..];
        if i == 0
            || ext.is_empty()
            || ext.len() > 5
            || !ext.chars().all(|c| c.is_ascii_alphanumeric())
        {
            break;
        }
        cut = i;
        rest = &rest[..i];
        if s.len() - cut > 10 {
            break;
        }
    }
    (&s[..cut], &s[cut..])
}

fn has_ext(s: &str) -> bool {
    !split_ext(s).1.is_empty()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::markup as mk;

    fn p(ip: PromoIp, domains: PromoDomains) -> Promo {
        Promo::with_key([7; 32], PromoConfig { ip, domains })
    }

    #[test]
    fn ipv4_partial_and_full() {
        let pr = p(PromoIp::Partial, PromoDomains::Keep);
        let a: Ipv4Addr = "192.168.1.20".parse().unwrap();
        let f = pr.ipv4(a);
        assert_eq!(&f.octets()[..2], &[192, 168]);
        assert_ne!(f, a);
        assert_eq!(pr.ipv4(a), f, "deterministic");
        let full = p(PromoIp::Full, PromoDomains::Keep);
        for s in [
            "10.1.2.3",
            "172.20.1.1",
            "192.168.7.9",
            "140.82.121.4",
            "8.8.8.8",
        ] {
            let a: Ipv4Addr = s.parse().unwrap();
            let f = full.ipv4(a);
            assert_ne!(f, a);
            assert_eq!(a.is_private(), f.is_private(), "{a} -> {f}");
            assert_eq!(is_public4(a), is_public4(f), "{a} -> {f}");
        }
        for s in ["127.0.0.1", "255.255.255.255", "224.0.0.251"] {
            assert_eq!(full.ip_str(s), s);
        }
        // A different key gives a different mapping.
        let other = Promo::with_key([8; 32], PromoConfig::default());
        assert_ne!(other.ip_str("192.168.1.20"), pr.ip_str("192.168.1.20"));
    }

    /// A fake address never stays in the real /24, whatever the key (so
    /// it cannot be a neighbour's real address there).
    #[test]
    fn ipv4_fake_leaves_the_real_subnet() {
        for k in 0..64u8 {
            for ip in [PromoIp::Partial, PromoIp::Full] {
                let f = Promo::with_key(
                    [k; 32],
                    PromoConfig {
                        ip,
                        ..Default::default()
                    },
                );
                for last in 1..=254u8 {
                    for a in [[192, 168, 1, last], [10, 0, 0, last], [8, 8, 8, last]] {
                        let x = f.ipv4(Ipv4Addr::from(a)).octets();
                        assert_ne!(x[..3], a[..3], "{a:?} -> {x:?}");
                    }
                }
            }
        }
    }

    #[test]
    fn ipv6_kinds() {
        let pr = p(PromoIp::Partial, PromoDomains::Keep);
        let a: Ipv6Addr = "2001:db8:aa:bb::42".parse().unwrap();
        let f = pr.ipv6(a);
        assert_eq!(f.segments()[..2], a.segments()[..2]);
        assert_ne!(f, a);
        let full = p(PromoIp::Full, PromoDomains::Keep);
        let ll: Ipv6Addr = "fe80::1234:5678".parse().unwrap();
        assert_eq!(full.ipv6(ll).segments()[0], 0xfe80);
        let ula: Ipv6Addr = "fd12:3456::1".parse().unwrap();
        assert_eq!(full.ipv6(ula).octets()[0], 0xfd);
        let g: Ipv6Addr = "2a00:1450::200e".parse().unwrap();
        assert_eq!(full.ipv6(g).octets()[0] & 0xe0, 0x20);
        assert_eq!(full.ip_str("::1"), "::1");
    }

    #[test]
    fn mac_keeps_vendor() {
        let pr = p(PromoIp::Partial, PromoDomains::Keep);
        let f = pr.mac("3c:22:fb:12:34:56");
        assert!(f.starts_with("3c:22:fb:"));
        assert_ne!(f, "3c:22:fb:12:34:56");
        assert_eq!(pr.mac("ff:ff:ff:ff:ff:ff"), "ff:ff:ff:ff:ff:ff");
    }

    #[test]
    fn names_paths_domains() {
        let pr = p(PromoIp::Partial, PromoDomains::Keep);
        let h = pr.host("copier-2f.local");
        assert!(h.ends_with(".local") && !h.contains("copier"), "{h}");
        assert_eq!(pr.host("copier-2f.local"), h);
        assert!(pr.host("COPIER-2F").chars().all(|c| !c.is_lowercase()));
        let path = pr.path(r"\\nas\data\projects\budget-final.xlsx");
        assert!(
            path.starts_with("\\\\") && path.ends_with(".xlsx"),
            "{path}"
        );
        assert!(
            !path.contains("nas\\") && !path.contains("budget"),
            "{path}"
        );
        let path = pr.path("/backups/2026/database-jan.sql.gz");
        assert!(path.starts_with('/') && path.ends_with(".sql.gz"), "{path}");
        assert!(pr.path("backups/pics/").ends_with('/'));
        assert_eq!(pr.domain("www.github.com"), "www.github.com");
        let fake = p(PromoIp::Partial, PromoDomains::Fake);
        let d = fake.domain("api.github.com");
        assert!(
            d.starts_with("api.") && d.ends_with(".com") && !d.contains("github"),
            "{d}"
        );
        let u = pr.url("http://intranet.corp.local/api/upload.json?x=1");
        assert!(
            u.starts_with("http://") && !u.contains("intranet") && !u.contains("upload"),
            "{u}"
        );
        assert!(u.ends_with(".json"), "{u}");
        let u = pr.url("deb.debian.org/debian/pool/x.deb");
        assert!(
            u.starts_with("deb.debian.org/") && !u.contains("pool") && u.ends_with(".deb"),
            "{u}"
        );
    }

    #[test]
    fn render_and_scrub() {
        let pr = p(PromoIp::Partial, PromoDomains::Keep);
        let s = format!(
            "{} · {} · {} SSH 192.168.1.5:22 nas.lan aa:bb:cc:dd:ee:ff",
            mk::word("to-us"),
            mk::ip("192.168.1.5"),
            mk::path(r"\\nas\pics\a.jpg")
        );
        let out = pr.render(&s, &|k| format!("<{k}>"));
        assert!(out.starts_with("<to-us> · 192.168."), "{out}");
        for real in ["192.168.1.5", "nas\\pics", "nas.lan", "dd:ee:ff"] {
            assert!(!out.contains(real), "{real} in {out}");
        }
        assert!(out.contains("aa:bb:cc:"));
        assert!(out.contains("SSH"));
    }
}
