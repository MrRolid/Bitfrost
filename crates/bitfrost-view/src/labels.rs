//! Flow labels (M2): the viewer keeps the probe's flow records in a map
//! (source, flow id) -> record with expiry, and labels the packet shapes
//! (SPEC 3.2) of the busiest flows with the remote address (IPv4 octets
//! stacked vertically, IPv6 only the last two groups), the port and the
//! name (SNI, DNS name, file). Stealth hides addresses and names; promo
//! shows fake ones (SPEC 8.1).

use std::collections::HashMap;

use bitfrost_core::{FlowRecord, NameKind, l7};

use crate::ui::Ui;

/// Records not refreshed for this long are dropped (seconds).
pub const EXPIRY_S: f64 = 120.0;
/// Upper bound of the map; beyond it the oldest half is dropped.
pub const MAX_FLOWS: usize = 65_536;
/// Longest name line (characters).
pub const NAME_CHARS: usize = 24;

#[derive(Clone, Copy, Debug)]
pub struct FlowInfo {
    pub rec: FlowRecord,
    pub updated: f64,
}

#[derive(Default)]
pub struct FlowInfoMap {
    map: HashMap<(u8, u32), FlowInfo>,
    last_expire: f64,
}

impl FlowInfoMap {
    pub fn new() -> FlowInfoMap {
        FlowInfoMap::default()
    }

    pub fn len(&self) -> usize {
        self.map.len()
    }

    pub fn is_empty(&self) -> bool {
        self.map.is_empty()
    }

    /// Merge a record: a record without a name keeps the known name.
    pub fn update(&mut self, r: FlowRecord, now: f64) {
        let e = self
            .map
            .entry((r.source_id, r.flow_id))
            .or_insert(FlowInfo {
                rec: r,
                updated: now,
            });
        let keep_name = r.name_kind == NameKind::None && e.rec.name_kind != NameKind::None;
        let old = e.rec;
        e.rec = r;
        if keep_name {
            e.rec.name_kind = old.name_kind;
            e.rec.name_len = old.name_len;
            e.rec.name_buf = old.name_buf;
        }
        e.updated = now;
        if self.map.len() > MAX_FLOWS {
            self.expire(now, true);
        }
    }

    /// The flow is still active (keeps its record alive).
    pub fn touch(&mut self, source: u8, fid: u32, now: f64) {
        if let Some(e) = self.map.get_mut(&(source, fid)) {
            e.updated = now;
        }
    }

    pub fn get(&self, source: u8, fid: u32) -> Option<&FlowRecord> {
        self.map.get(&(source, fid)).map(|e| &e.rec)
    }

    /// Drop expired records (at most once per second unless `force`).
    pub fn expire(&mut self, now: f64, force: bool) {
        if !force && now - self.last_expire < 1.0 {
            return;
        }
        self.last_expire = now;
        self.map.retain(|_, e| now - e.updated < EXPIRY_S);
        if self.map.len() > MAX_FLOWS {
            let mut ages: Vec<f64> = self.map.values().map(|e| e.updated).collect();
            ages.sort_by(|a, b| a.total_cmp(b));
            let cut = ages[ages.len() / 2];
            self.map.retain(|_, e| e.updated > cut);
        }
    }
}

fn shorten(name: &str, kind: NameKind) -> String {
    let n = name.chars().count();
    if n <= NAME_CHARS {
        return name.to_string();
    }
    if matches!(kind, NameKind::File | NameKind::Url) {
        // File names matter more than directories.
        let tail: String = name.chars().skip(n - (NAME_CHARS - 2)).collect();
        format!("..{tail}")
    } else {
        let head: String = name.chars().take(NAME_CHARS - 2).collect();
        format!("{head}..")
    }
}

/// Label lines for one flow, top to bottom.
pub fn lines(rec: &FlowRecord, ui: &Ui) -> Vec<String> {
    let mut out = Vec::with_capacity(7);
    let proto = l7::name(rec.l7);
    let port = if rec.l7 == l7::UNKNOWN {
        format!(":{}", rec.remote_port)
    } else {
        format!(":{} {proto}", rec.remote_port)
    };
    if ui.privacy.hides() {
        out.push(port);
        return out;
    }
    match ui.record_ip(rec) {
        std::net::IpAddr::V6(a) => {
            let s = a.segments();
            out.push(format!("{:x}", s[6]));
            out.push(format!("{:x}", s[7]));
        }
        std::net::IpAddr::V4(a) => out.extend(a.octets().iter().map(|o| o.to_string())),
    }
    out.push(port);
    // A LAN device: the user's name, or "randomized MAC" (stealth already
    // returned).
    out.extend(device_lines(rec, ui));
    if rec.name_kind != NameKind::None {
        let name = ui.record_name(rec.name_kind, rec.name());
        out.push(shorten(&name, rec.name_kind));
    }
    out
}

/// Label lines about the flow's LAN device: the name the user gave it;
/// without one, a randomized MAC says so, with the "possibly <name>" hint
/// (never merged).
pub fn device_lines(rec: &FlowRecord, ui: &Ui) -> Vec<String> {
    use bitfrost_core::markup as mk;
    let Some(m) = crate::infocard::lan_device(rec) else {
        return Vec::new();
    };
    if let Some(n) = ui.device_name(&m) {
        return vec![shorten(&n, NameKind::Host)];
    }
    if !bitfrost_core::oui::randomized(&m) {
        return Vec::new();
    }
    let mut v = vec![ui.render(&mk::word("randomized-mac"))];
    if let Some(n) = bitfrost_core::devnames::possibly(&m) {
        let t = ui.render(&format!("{} {}", mk::word("possibly"), mk::host(&n)));
        v.push(shorten(&t, NameKind::Host));
    }
    v
}

/// A device name shortened for a label.
pub fn short_device(name: &str) -> String {
    shorten(name, NameKind::Host)
}

/// A DNS-like name shortened for a 3D label (same rule as the rain).
pub fn short_name(name: &str) -> String {
    shorten(name, NameKind::Dns)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::i18n::Lang;
    use crate::ui::Privacy;
    use bitfrost_core::promo::PromoConfig;

    fn ui(p: Privacy) -> Ui {
        Ui::new(Lang::En, p, PromoConfig::default())
    }

    fn rec(v6: bool, name: Option<(NameKind, &str)>) -> FlowRecord {
        let mut r = FlowRecord {
            flow_id: 7,
            v6,
            l7: l7::TLS,
            remote_port: 443,
            ..Default::default()
        };
        if v6 {
            r.remote_ip = [
                0x20, 0x01, 0x0d, 0xb8, 0, 0, 0, 0, 0, 0, 0, 0, 0xab, 0xcd, 0x00, 0x42,
            ];
        } else {
            r.remote_ip[..4].copy_from_slice(&[140, 82, 121, 4]);
        }
        if let Some((k, n)) = name {
            r.set_name(k, n);
        }
        r
    }

    #[test]
    fn ipv4_octets_are_stacked() {
        let r = rec(false, Some((NameKind::Sni, "github.com")));
        assert_eq!(
            lines(&r, &ui(Privacy::Office)),
            ["140", "82", "121", "4", ":443 tls", "github.com"]
        );
        assert_eq!(
            lines(&r, &ui(Privacy::Lab)),
            lines(&r, &ui(Privacy::Office))
        );
        assert_eq!(lines(&r, &ui(Privacy::Stealth)), [":443 tls"]);
        let p = lines(&r, &ui(Privacy::Promo));
        assert_eq!(&p[..2], ["140", "82"]);
        assert_ne!(&p[2..4], ["121", "4"]);
        assert_eq!(p[5], "github.com", "public domains kept by default");
    }

    #[test]
    fn ipv6_last_two_groups_and_long_names() {
        let r = rec(
            true,
            Some((
                NameKind::File,
                r"\\nas\data\projects\2026\budget-final.xlsx",
            )),
        );
        let l = lines(&r, &ui(Privacy::Office));
        assert_eq!(&l[..3], ["abcd", "42", ":443 tls"]);
        assert!(
            l[3].starts_with("..") && l[3].ends_with("budget-final.xlsx"),
            "{l:?}"
        );
        assert!(l[3].chars().count() <= NAME_CHARS);
    }

    #[test]
    fn map_keeps_names_and_expires() {
        let mut m = FlowInfoMap::new();
        m.update(rec(false, Some((NameKind::Sni, "a.example"))), 1.0);
        let mut later = rec(false, None);
        later.l7 = l7::HTTP;
        m.update(later, 2.0);
        let r = m.get(0, 7).unwrap();
        assert_eq!((r.name(), r.l7), ("a.example", l7::HTTP));
        m.touch(0, 7, 100.0);
        m.expire(150.0, true);
        assert!(m.get(0, 7).is_some());
        m.expire(100.0 + EXPIRY_S + 1.0, true);
        assert!(m.is_empty());
    }
}
