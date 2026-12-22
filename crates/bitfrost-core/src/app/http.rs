//! HTTP/1.x request and response heads, and SSDP (HTTP over UDP 1900).

use super::rd::text;
use crate::markup as mk;

pub const METHODS: [&str; 9] = [
    "GET", "POST", "HEAD", "PUT", "DELETE", "OPTIONS", "PATCH", "CONNECT", "PROPFIND",
];

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Head {
    /// Request: method; response: empty.
    pub method: String,
    /// Request target or response status code.
    pub target: String,
    pub status: u16,
    pub host: Option<String>,
    pub content_type: Option<String>,
    pub content_length: Option<u64>,
    pub server: Option<String>,
    pub user_agent: Option<String>,
    /// SSDP fields.
    pub st: Option<String>,
    pub nt: Option<String>,
    pub nts: Option<String>,
    pub usn: Option<String>,
    pub location: Option<String>,
}

impl Head {
    pub fn is_request(&self) -> bool {
        !self.method.is_empty()
    }
}

/// Parse the head at the start of `d` (may be cut by the snaplen).
pub fn parse(d: &[u8]) -> Option<Head> {
    let end = d
        .windows(4)
        .position(|w| w == b"\r\n\r\n")
        .unwrap_or(d.len())
        .min(4096);
    let head = &d[..end];
    let mut lines = head
        .split(|&b| b == b'\n')
        .map(|l| l.strip_suffix(b"\r").unwrap_or(l));
    let first = lines.next()?;
    let mut parts = first.splitn(3, |&b| b == b' ');
    let a = parts.next()?;
    let b = parts.next()?;
    let c = parts.next().unwrap_or(b"");
    let mut h = Head::default();
    if a.starts_with(b"HTTP/1.") {
        h.status = std::str::from_utf8(b).ok()?.parse().ok()?;
        h.target = text(c, 40);
    } else {
        let m = std::str::from_utf8(a).ok()?;
        let known = METHODS.contains(&m) || m == "M-SEARCH" || m == "NOTIFY" || m == "SUBSCRIBE";
        if !known || !c.starts_with(b"HTTP/1.") {
            return None;
        }
        h.method = m.to_string();
        h.target = text(b, 400);
    }
    for l in lines {
        let Some(colon) = l.iter().position(|&x| x == b':') else {
            continue;
        };
        let name = &l[..colon];
        let val = text(&l[colon + 1..], 200);
        let eq = |n: &str| name.eq_ignore_ascii_case(n.as_bytes());
        if eq("host") {
            h.host = Some(val);
        } else if eq("content-type") {
            h.content_type = Some(val);
        } else if eq("content-length") {
            h.content_length = val.parse().ok();
        } else if eq("server") {
            h.server = Some(val);
        } else if eq("user-agent") {
            h.user_agent = Some(val);
        } else if eq("st") {
            h.st = Some(val);
        } else if eq("nt") {
            h.nt = Some(val);
        } else if eq("nts") {
            h.nts = Some(val);
        } else if eq("usn") {
            h.usn = Some(val);
        } else if eq("location") {
            h.location = Some(val);
        }
    }
    Some(h)
}

/// "http://host/path" for a request.
pub fn url(h: &Head) -> String {
    if h.target.starts_with("http://") || h.target.starts_with("https://") {
        return without_userinfo(&h.target);
    }
    match &h.host {
        Some(host) => format!("http://{host}{}", h.target),
        None => h.target.clone(),
    }
}

/// `http://user:secret@host/` without the login (RFC 9110, 4.2.4).
fn without_userinfo(url: &str) -> String {
    let Some((scheme, rest)) = url.split_once("://") else {
        return url.to_string();
    };
    let end = rest.find(['/', '?', '#']).unwrap_or(rest.len());
    match rest[..end].rfind('@') {
        Some(at) => format!("{scheme}://{}", &rest[at + 1..]),
        None => url.to_string(),
    }
}

/// Request uploads data to the server (direction of the body).
pub fn uploads(h: &Head) -> bool {
    matches!(h.method.as_str(), "POST" | "PUT" | "PATCH")
}

pub fn human_size(n: u64) -> String {
    match n {
        0..=9_999 => format!("{n} B"),
        10_000..=9_999_999 => format!("{} kB", n / 1000),
        _ => format!("{:.1} MB", n as f64 / 1e6),
    }
}

/// Response line for the ticker: "200 text/html 12 kB".
pub fn response_summary(h: &Head) -> String {
    let mut s = format!("{}", h.status);
    if let Some(ct) = &h.content_type {
        s.push(' ');
        s.push_str(ct.split(';').next().unwrap_or(ct).trim());
    }
    if let Some(n) = h.content_length {
        s.push(' ');
        s.push_str(&human_size(n));
    }
    if let Some(sv) = &h.server {
        s.push_str(" · ");
        s.push_str(&text(sv.as_bytes(), 30));
    }
    s
}

fn short_urn(u: &str) -> String {
    // "urn:schemas-upnp-org:device:MediaRenderer:1" -> "MediaRenderer"
    let parts: Vec<&str> = u.split(':').collect();
    if parts.len() >= 4 && parts[0] == "urn" {
        return parts[parts.len() - 2].to_string();
    }
    u.to_string()
}

/// SSDP line for the ticker (device kind).
pub fn ssdp_summary(h: &Head) -> Option<String> {
    let server = h
        .server
        .as_deref()
        .map(|s| format!(" · {}", text(s.as_bytes(), 40)))
        .unwrap_or_default();
    if h.method == "M-SEARCH" {
        return Some(format!(
            "{} {}",
            mk::word("looking-for"),
            short_urn(h.st.as_deref().unwrap_or("?"))
        ));
    }
    if h.method == "NOTIFY" {
        let what = short_urn(h.nt.as_deref().unwrap_or("?"));
        let bye = h.nts.as_deref() == Some("ssdp:byebye");
        return Some(format!(
            "{}{what}{server}",
            if bye {
                format!("{} ", mk::word("leaving"))
            } else {
                String::new()
            }
        ));
    }
    if !h.is_request() && h.status == 200 {
        return Some(format!(
            "{}{server}",
            h.st.as_deref()
                .or(h.usn.as_deref())
                .map_or_else(|| mk::word("reply"), short_urn)
        ));
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn request_and_response() {
        let h = parse(
            b"GET /photos/office.jpg HTTP/1.1\r\nHost: intranet.corp.test\r\nUser-Agent: x\r\n\r\n",
        )
        .unwrap();
        assert_eq!(url(&h), "http://intranet.corp.test/photos/office.jpg");
        assert!(!uploads(&h));
        let r = parse(b"HTTP/1.1 200 OK\r\nContent-Type: image/jpeg\r\nContent-Length: 12000\r\nServer: nginx\r\n\r\n").unwrap();
        assert_eq!(response_summary(&r), "200 image/jpeg 12 kB · nginx");
        // Cut by snaplen in the middle of the head.
        let h = parse(b"POST /api/upload HTTP/1.1\r\nHo").unwrap();
        assert!(uploads(&h));
        assert!(parse(b"GETX / HTTP/1.1\r\n").is_none());
        assert!(parse(b"\x16\x03\x01").is_none());
    }

    #[test]
    fn ssdp() {
        let n = parse(b"NOTIFY * HTTP/1.1\r\nHOST: 239.255.255.250:1900\r\nNT: urn:schemas-upnp-org:device:MediaRenderer:1\r\nNTS: ssdp:alive\r\nSERVER: Linux/5.10 UPnP/1.0 TV/2.0\r\n\r\n").unwrap();
        assert_eq!(
            ssdp_summary(&n).unwrap(),
            "MediaRenderer · Linux/5.10 UPnP/1.0 TV/2.0"
        );
        let m = parse(b"M-SEARCH * HTTP/1.1\r\nST: ssdp:all\r\n\r\n").unwrap();
        assert_eq!(
            crate::markup::plain(&ssdp_summary(&m).unwrap()),
            "looking-for ssdp:all"
        );
    }
}
