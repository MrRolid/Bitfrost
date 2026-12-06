//! Known devices across runs: the state file a live capture keeps per
//! interface (`~/.local/state/bitfrost/devices-<iface>.tsv`).
//!
//! A device seen in any earlier live run is never "new" (NewDevice): a
//! quiet device that did not talk during the learning window of this run
//! (a Raspberry Pi that only announces itself now and then) is still known.
//! Demo and pcap replay never read or write this file.
//!
//! Format: UTF-8 text, `#` comments, one device per line, tab-separated:
//! MAC, first seen and last seen (Unix seconds), vendor, names it announced
//! (comma-separated), the name the user gave it (N in the info card;
//! may be missing) and flags set in the launcher's Devices page (may be
//! missing): `no-return` (no return alert for this device), `not-known`
//! (treated as never seen: reported as a new device again). Unknown or malformed lines are skipped, so a damaged
//! file only forgets devices, it never stops the capture.

use std::collections::BTreeMap;

use super::{SeenDevice, mac_text};

/// At most this many devices per file (the oldest are forgotten).
pub const MAX_DEVICES: usize = 2048;
/// Names kept per device.
pub const MAX_NAMES: usize = 4;

const HEADER: &str = "# bitfrost known devices v1";

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct KnownDevice {
    pub mac: [u8; 6],
    /// Unix seconds.
    pub first_seen: u64,
    pub last_seen: u64,
    pub vendor: String,
    pub names: Vec<String>,
    /// The user's name for it (empty = none).
    pub label: String,
    /// Report it when it comes back after a long absence (default true).
    pub return_alert: bool,
    /// Counts as known (default true); false = reported as new again.
    pub known: bool,
}

/// The known devices of one interface, keyed by MAC.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct KnownDevices {
    pub devices: BTreeMap<[u8; 6], KnownDevice>,
}

fn parse_mac(s: &str) -> Option<[u8; 6]> {
    let mut m = [0u8; 6];
    let mut parts = s.split(':');
    for b in &mut m {
        let p = parts.next()?;
        if p.len() != 2 {
            return None;
        }
        *b = u8::from_str_radix(p, 16).ok()?;
    }
    parts.next().is_none().then_some(m)
}

/// A field must not break the line format.
fn clean(s: &str) -> String {
    s.chars()
        .map(|c| if c.is_control() || c == ',' { '_' } else { c })
        .collect::<String>()
        .trim()
        .chars()
        .take(64)
        .collect()
}

impl KnownDevices {
    pub fn parse(text: &str) -> KnownDevices {
        let mut k = KnownDevices::default();
        for line in text.lines() {
            if line.starts_with('#') || line.trim().is_empty() {
                continue;
            }
            let mut f = line.split('\t');
            let (Some(mac), Some(first), Some(last)) = (f.next(), f.next(), f.next()) else {
                continue;
            };
            let (Some(mac), Ok(first_seen), Ok(last_seen)) =
                (parse_mac(mac.trim()), first.parse(), last.parse())
            else {
                continue;
            };
            let vendor = f.next().map(clean).unwrap_or_default();
            let names = f
                .next()
                .map(|n| {
                    n.split(',')
                        .map(clean)
                        .filter(|n| !n.is_empty())
                        .take(MAX_NAMES)
                        .collect()
                })
                .unwrap_or_default();
            let label = f.next().map(crate::devnames::clean).unwrap_or_default();
            let flags = f.next().unwrap_or("");
            let has = |name: &str| flags.split(',').any(|x| x.trim() == name);
            k.devices.insert(
                mac,
                KnownDevice {
                    mac,
                    first_seen,
                    last_seen,
                    vendor,
                    names,
                    label,
                    return_alert: !has("no-return"),
                    known: !has("not-known"),
                },
            );
        }
        k
    }

    pub fn format(&self, iface: &str) -> String {
        let mut s = format!(
            "{HEADER} (interface {})\n# mac\tfirst_seen\tlast_seen\tvendor\tnames\tname\tflags \
             (times in Unix seconds; flags: no-return, not-known; delete a line to forget a \
             device)\n",
            clean(iface)
        );
        for d in self.devices.values() {
            let mut flags = Vec::new();
            if !d.return_alert {
                flags.push("no-return");
            }
            if !d.known {
                flags.push("not-known");
            }
            s.push_str(&format!(
                "{}\t{}\t{}\t{}\t{}\t{}\t{}\n",
                mac_text(&d.mac),
                d.first_seen,
                d.last_seen,
                clean(&d.vendor),
                d.names
                    .iter()
                    .map(|n| clean(n))
                    .collect::<Vec<_>>()
                    .join(","),
                crate::devnames::clean(&d.label),
                flags.join(",")
            ));
        }
        s
    }

    /// The devices that count as known (not switched to "not known").
    pub fn macs(&self) -> impl Iterator<Item = [u8; 6]> + '_ {
        self.devices.values().filter(|d| d.known).map(|d| d.mac)
    }

    /// Devices whose return alert is switched off.
    pub fn quiet(&self) -> impl Iterator<Item = [u8; 6]> + '_ {
        self.devices
            .values()
            .filter(|d| !d.return_alert)
            .map(|d| d.mac)
    }

    /// Take the launcher's flags from `disk` (the file as it is now): the
    /// capture's copy never changes them, the Devices page does.
    pub fn keep_flags(&mut self, disk: &KnownDevices) {
        for (mac, d) in &mut self.devices {
            if let Some(o) = disk.devices.get(mac) {
                d.return_alert = o.return_alert;
                d.known = o.known;
            }
        }
    }

    /// Fold in what this capture saw (`ts` in ns since the Unix epoch, as
    /// live capture stamps packets). Returns true when something changed.
    pub fn merge(&mut self, seen: &SeenDevice) -> bool {
        let first = seen.first_ns / 1_000_000_000;
        let last = seen.last_ns / 1_000_000_000;
        let before = self.devices.get(&seen.mac).cloned();
        let d = self.devices.entry(seen.mac).or_insert_with(|| KnownDevice {
            mac: seen.mac,
            first_seen: first,
            last_seen: last,
            vendor: String::new(),
            names: Vec::new(),
            label: String::new(),
            return_alert: true,
            known: true,
        });
        d.first_seen = d.first_seen.min(first);
        d.last_seen = d.last_seen.max(last);
        if !seen.vendor.is_empty() {
            d.vendor = seen.vendor.clone();
        }
        // The latest names first.
        let mut names: Vec<String> = seen.names.iter().map(|n| clean(n)).collect();
        for n in &d.names {
            if !names.contains(n) {
                names.push(n.clone());
            }
        }
        names.retain(|n| !n.is_empty());
        names.truncate(MAX_NAMES);
        d.names = names;
        before.as_ref() != Some(d)
    }

    /// Set the user's name of `mac` (empty: remove it); a device not in
    /// the file yet is added, seen at `now_s`. Returns true when something
    /// changed.
    pub fn set_label(&mut self, mac: [u8; 6], label: &str, now_s: u64) -> bool {
        let label = crate::devnames::clean(label);
        match self.devices.get_mut(&mac) {
            Some(d) if d.label == label => false,
            Some(d) => {
                d.label = label;
                true
            }
            None if label.is_empty() => false,
            None => {
                self.devices.insert(
                    mac,
                    KnownDevice {
                        mac,
                        first_seen: now_s,
                        last_seen: now_s,
                        vendor: crate::oui::describe(&mac).unwrap_or("").to_string(),
                        names: Vec::new(),
                        label,
                        return_alert: true,
                        known: true,
                    },
                );
                true
            }
        }
    }

    /// The user's names in this file.
    pub fn labels(&self) -> impl Iterator<Item = ([u8; 6], &str)> + '_ {
        self.devices
            .values()
            .filter(|d| !d.label.is_empty())
            .map(|d| (d.mac, d.label.as_str()))
    }

    /// Forget the devices not seen for the longest time beyond
    /// [`MAX_DEVICES`].
    pub fn prune(&mut self) {
        if self.devices.len() <= MAX_DEVICES {
            return;
        }
        let mut by_age: Vec<([u8; 6], u64)> = self
            .devices
            .values()
            .map(|d| (d.mac, d.last_seen))
            .collect();
        by_age.sort_by_key(|&(_, t)| t);
        let extra = self.devices.len() - MAX_DEVICES;
        for (mac, _) in by_age.into_iter().take(extra) {
            self.devices.remove(&mac);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn seen(mac: [u8; 6], first: u64, last: u64, names: &[&str]) -> SeenDevice {
        SeenDevice {
            mac,
            source: 0,
            first_ns: first * 1_000_000_000,
            last_ns: last * 1_000_000_000,
            vendor: "Raspberry Pi".into(),
            names: names.iter().map(|s| s.to_string()).collect(),
        }
    }

    #[test]
    fn round_trip_and_merge() {
        let mut k = KnownDevices::default();
        let pi = [0x02, 0, 0, 0, 0, 0x10];
        assert!(k.merge(&seen(pi, 100, 200, &["pi.local"])));
        assert!(!k.merge(&seen(pi, 100, 200, &["pi.local"])));
        assert!(k.merge(&seen(pi, 150, 900, &["pi-2.local"])));
        let d = &k.devices[&pi];
        assert_eq!((d.first_seen, d.last_seen), (100, 900));
        assert_eq!(d.names, vec!["pi-2.local", "pi.local"]);
        let text = k.format("eth0");
        assert!(text.starts_with(HEADER));
        assert_eq!(KnownDevices::parse(&text), k);
        // The user's name: kept by merges, round-trips, removable; a file
        // of rc2 (no name column) still parses.
        assert!(k.set_label(pi, "Garden\tsensor", 1000));
        assert!(!k.set_label(pi, "Garden sensor", 1000));
        assert!(!k.merge(&seen(pi, 150, 900, &["pi-2.local"])));
        assert_eq!(k.devices[&pi].label, "Garden sensor");
        let text = k.format("eth0");
        assert_eq!(KnownDevices::parse(&text), k);
        assert_eq!(k.labels().collect::<Vec<_>>(), vec![(pi, "Garden sensor")]);
        let tv = [0x02, 0, 0, 0, 0, 0x20];
        assert!(k.set_label(tv, "TV", 2000));
        assert_eq!(k.devices[&tv].first_seen, 2000);
        assert!(k.set_label(tv, "", 2000));
        assert!(k.devices[&tv].label.is_empty());
        let old = KnownDevices::parse("02:00:00:00:00:10\t1\t2\tVendor\ta.local\n");
        assert_eq!(old.devices[&pi].label, "");
    }

    #[test]
    fn damaged_lines_are_skipped_and_fields_cleaned() {
        let k = KnownDevices::parse(
            "# x\nnot a mac\t1\t2\n02:00:00:00:00:01\t1\nzz:00:00:00:00:01\t1\t2\t\t\n\
             02:00:00:00:00:02\t5\t6\tVendor\ta.local,,b.local\n",
        );
        assert_eq!(k.devices.len(), 1);
        let d = k.devices.values().next().unwrap();
        assert_eq!(d.names, vec!["a.local", "b.local"]);
        let mut k = KnownDevices::default();
        k.merge(&seen([2, 0, 0, 0, 0, 3], 1, 2, &["evil\tname\nx,y"]));
        let text = k.format("e\nth0");
        assert_eq!(text.lines().count(), 3, "{text}");
        assert_eq!(
            KnownDevices::parse(&text)
                .devices
                .values()
                .next()
                .unwrap()
                .names,
            vec!["evil_name_x_y"]
        );
    }

    #[test]
    fn prune_forgets_the_oldest() {
        let mut k = KnownDevices::default();
        for i in 0..(MAX_DEVICES as u64 + 10) {
            let b = i.to_be_bytes();
            k.merge(&seen([2, 0, 0, b[5], b[6], b[7]], i, i, &[]));
        }
        k.prune();
        assert_eq!(k.devices.len(), MAX_DEVICES);
        assert!(k.devices.values().all(|d| d.last_seen >= 10));
    }
}
