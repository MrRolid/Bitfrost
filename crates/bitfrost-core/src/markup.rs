//! Structured ticker text. The probe never builds finished sentences: a
//! string event is plain protocol text (domains, "A?", "TLS 1.3") with typed
//! spans for identifiers and for words that the viewer translates.
//!
//! A span is `\u{1}` + one type letter + content + `\u{2}`:
//!
//! | letter | meaning | viewer |
//! |---|---|---|
//! | `w` | word key (`to-us`, `share`, ...) | translated (`w-<key>` in the .ftl files) |
//! | `i` | IP address | stealth: hidden, promo: faked |
//! | `m` | MAC address | promo: vendor prefix kept, rest faked |
//! | `h` | local name (mDNS, DHCP, NetBIOS host, service instance) | promo: generic name |
//! | `p` | local path or share (SMB, NFS, FTP, rsync) | promo: generic names, extension kept |
//! | `d` | public domain (SNI, DNS question) | promo: kept or faked (`promo_domains`) |
//! | `u` | URL (`host/path`) | promo: host as a name, path as a path |
//! | `x` | machine-readable trailer (anomaly evidence) | never shown: display text ends here |
//!
//! Text outside spans is protocol vocabulary and is shown as is.
//!
//! An `x` span starts the trailer of a string: everything from it on is
//! data for programs (the Watcher's evidence, see `watch::decode`), not
//! display text. [`pieces`], [`plain`] and every renderer stop there.

pub const START: char = '\u{1}';
pub const END: char = '\u{2}';

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SpanKind {
    Word,
    Ip,
    Mac,
    Host,
    Path,
    Domain,
    Url,
    /// Start of the machine-readable trailer (never displayed).
    Meta,
}

impl SpanKind {
    pub fn letter(self) -> char {
        match self {
            SpanKind::Word => 'w',
            SpanKind::Ip => 'i',
            SpanKind::Mac => 'm',
            SpanKind::Host => 'h',
            SpanKind::Path => 'p',
            SpanKind::Domain => 'd',
            SpanKind::Url => 'u',
            SpanKind::Meta => 'x',
        }
    }

    pub fn from_letter(c: char) -> Option<SpanKind> {
        Some(match c {
            'w' => SpanKind::Word,
            'i' => SpanKind::Ip,
            'm' => SpanKind::Mac,
            'h' => SpanKind::Host,
            'p' => SpanKind::Path,
            'd' => SpanKind::Domain,
            'u' => SpanKind::Url,
            'x' => SpanKind::Meta,
            _ => return None,
        })
    }
}

/// One piece of a marked-up string.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Piece<'a> {
    Text(&'a str),
    Span(SpanKind, &'a str),
}

fn span(kind: SpanKind, s: &str) -> String {
    // Control characters inside a value would break the markup.
    let clean: String = s.chars().filter(|&c| c != START && c != END).collect();
    let mut out = String::with_capacity(clean.len() + 3);
    out.push(START);
    out.push(kind.letter());
    out.push_str(&clean);
    out.push(END);
    out
}

/// A translated word (key without the `w-` prefix).
pub fn word(key: &str) -> String {
    span(SpanKind::Word, key)
}

pub fn ip(s: &str) -> String {
    span(SpanKind::Ip, s)
}

pub fn mac(s: &str) -> String {
    span(SpanKind::Mac, s)
}

pub fn host(s: &str) -> String {
    span(SpanKind::Host, s)
}

pub fn path(s: &str) -> String {
    span(SpanKind::Path, s)
}

pub fn domain(s: &str) -> String {
    span(SpanKind::Domain, s)
}

pub fn url(s: &str) -> String {
    span(SpanKind::Url, s)
}

/// A trailer item (machine-readable; ends the display text).
pub fn meta(s: &str) -> String {
    span(SpanKind::Meta, s)
}

const META_START: &str = "\u{1}x";

/// The display part of a string: everything before its trailer.
pub fn display(s: &str) -> &str {
    match s.find(META_START) {
        Some(i) => &s[..i],
        None => s,
    }
}

/// The trailer as (meta content, marked-up text up to the next meta item).
pub fn trailer(s: &str) -> impl Iterator<Item = (&str, &str)> {
    let mut rest = s.find(META_START).map_or("", |i| &s[i..]);
    std::iter::from_fn(move || {
        let body = rest.strip_prefix(META_START)?;
        let (content, after) = match body.find(END) {
            Some(e) => (&body[..e], &body[e + END.len_utf8()..]),
            None => (body, ""),
        };
        let next = after.find(META_START).unwrap_or(after.len());
        let value = &after[..next];
        rest = &after[next..];
        Some((content, value))
    })
}

/// A DNS-like name: local names (`.local`, `.lan`, single label, ...) are
/// `h`, everything else `d`; IP literals are `i`.
pub fn name(s: &str) -> String {
    if s.parse::<std::net::IpAddr>().is_ok() {
        ip(s)
    } else if is_local_name(s) {
        host(s)
    } else {
        domain(s)
    }
}

/// Names that only make sense inside the local network.
pub fn is_local_name(s: &str) -> bool {
    let s = s.trim_end_matches('.').to_ascii_lowercase();
    const LOCAL: [&str; 9] = [
        ".local",
        ".lan",
        ".home",
        ".home.arpa",
        ".internal",
        ".localdomain",
        ".corp",
        ".intranet",
        ".private",
    ];
    !s.contains('.') || LOCAL.iter().any(|t| s.ends_with(t)) || s.ends_with(".in-addr.arpa")
}

/// Iterate over the pieces of a marked-up string. Malformed markup (no end
/// marker) ends as a span of the rest, so nothing is ever shown raw.
pub fn pieces(s: &str) -> impl Iterator<Item = Piece<'_>> {
    let mut rest = display(s);
    std::iter::from_fn(move || {
        if rest.is_empty() {
            return None;
        }
        if let Some(body) = rest.strip_prefix(START) {
            let mut chars = body.chars();
            let kind = chars
                .next()
                .and_then(SpanKind::from_letter)
                .unwrap_or(SpanKind::Host);
            let after = chars.as_str();
            let (content, next) = match after.find(END) {
                Some(e) => (&after[..e], &after[e + END.len_utf8()..]),
                None => (after, ""),
            };
            rest = next;
            Some(Piece::Span(kind, content))
        } else {
            let e = rest.find(START).unwrap_or(rest.len());
            let (t, next) = rest.split_at(e);
            rest = next;
            Some(Piece::Text(t))
        }
    })
}

/// The string without markup, words as their keys (logs, hashes, tests).
pub fn plain(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for p in pieces(s) {
        match p {
            Piece::Text(t) | Piece::Span(_, t) => out.push_str(t),
        }
    }
    out
}

/// Contains a word span with this key.
pub fn has_word(s: &str, key: &str) -> bool {
    pieces(s).any(|p| p == Piece::Span(SpanKind::Word, key))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trip() {
        let s = format!(
            "{} · {} · {}",
            word("to-us"),
            ip("10.0.0.5"),
            path(r"\\nas\a.txt")
        );
        let p: Vec<Piece> = pieces(&s).collect();
        assert_eq!(
            p,
            [
                Piece::Span(SpanKind::Word, "to-us"),
                Piece::Text(" · "),
                Piece::Span(SpanKind::Ip, "10.0.0.5"),
                Piece::Text(" · "),
                Piece::Span(SpanKind::Path, r"\\nas\a.txt"),
            ]
        );
        assert_eq!(plain(&s), r"to-us · 10.0.0.5 · \\nas\a.txt");
        assert!(has_word(&s, "to-us"));
        // Broken markup never leaks raw.
        let p: Vec<Piece> = pieces("a\u{1}ixyz").collect();
        assert_eq!(p, [Piece::Text("a"), Piece::Span(SpanKind::Ip, "xyz")]);
    }

    #[test]
    fn trailer_is_never_displayed() {
        let s = format!(
            "{} {}{}{}{}{}",
            word("arp-spoof"),
            ip("10.0.0.1"),
            meta("v1|a"),
            meta("f|ip"),
            ip("10.0.0.1"),
            meta("f|n")
        );
        assert_eq!(plain(&s), "arp-spoof 10.0.0.1");
        assert_eq!(
            display(&s),
            format!("{} {}", word("arp-spoof"), ip("10.0.0.1"))
        );
        let t: Vec<_> = trailer(&s).collect();
        assert_eq!(
            t,
            [("v1|a", ""), ("f|ip", ip("10.0.0.1").as_str()), ("f|n", "")]
        );
        assert_eq!(trailer("no trailer").count(), 0);
    }

    #[test]
    fn names_are_classified() {
        assert!(name("printer.local").starts_with("\u{1}h"));
        assert!(name("NAS").starts_with("\u{1}h"));
        assert!(name("www.example.com").starts_with("\u{1}d"));
        assert!(name("192.168.1.2").starts_with("\u{1}i"));
        assert!(name("fe80::1").starts_with("\u{1}i"));
    }
}
