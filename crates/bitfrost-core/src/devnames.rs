//! Names the user gave devices, by MAC address: from the config
//! (`[devices]`, `"aa:bb:cc:dd:ee:ff" = "Living room TV"`) and from the
//! viewer (N in the info card of a LAN device, saved to the known-devices
//! state file of live capture).
//!
//! One process-wide table, so the Watcher (capture thread) names devices in
//! its notes, the viewer in its labels and cards, and `bitfrost watch` in
//! its output, all from the same source. A name identifies a person's
//! device: it is always emitted as a local-name span (`markup::host`), so
//! promo replaces it with a fake name and stealth hides it.

use std::collections::BTreeMap;
use std::sync::RwLock;
use std::sync::atomic::{AtomicU64, Ordering};

/// Longest name kept (characters).
pub const MAX_CHARS: usize = 40;

/// Where a name came from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Origin {
    /// `[devices]` in the config.
    Config,
    /// Set in the program (N in the info card) or loaded from the state
    /// file; written back to the state file by live capture.
    User,
}

static NAMES: RwLock<BTreeMap<[u8; 6], (String, Origin)>> = RwLock::new(BTreeMap::new());
/// Host names devices announced (DHCP, mDNS, NetBIOS; this capture and
/// the known-devices files): stable hints across MAC rotation.
static ANNOUNCED: RwLock<BTreeMap<[u8; 6], Vec<String>>> = RwLock::new(BTreeMap::new());
/// Bounds of [`ANNOUNCED`].
const ANNOUNCED_MACS: usize = 8192;
const NAMES_PER_MAC: usize = 4;
/// Bumped on every change by the user (live capture saves then).
static USER_GEN: AtomicU64 = AtomicU64::new(0);

/// A name as stored: no control characters, no commas or tabs (they would
/// break the state file), trimmed, at most [`MAX_CHARS`].
pub fn clean(name: &str) -> String {
    let s: String = name
        .chars()
        .map(|c| {
            if c.is_control() || c == ',' || c == '\t' {
                ' '
            } else {
                c
            }
        })
        .collect();
    s.split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .chars()
        .take(MAX_CHARS)
        .collect()
}

/// Set (or with an empty name remove) the name of `mac`.
pub fn set(mac: [u8; 6], name: &str, origin: Origin) {
    let name = clean(name);
    let Ok(mut m) = NAMES.write() else { return };
    let changed = if name.is_empty() {
        m.remove(&mac).is_some()
    } else {
        m.insert(mac, (name.clone(), origin)).as_ref() != Some(&(name, origin))
    };
    if changed && origin == Origin::User {
        USER_GEN.fetch_add(1, Ordering::Relaxed);
    }
}

/// The name of `mac`, if it has one.
pub fn get(mac: &[u8; 6]) -> Option<String> {
    NAMES.read().ok()?.get(mac).map(|(n, _)| n.clone())
}

/// Every name with its origin, by MAC.
pub fn all() -> Vec<([u8; 6], String, Origin)> {
    NAMES
        .read()
        .map(|m| m.iter().map(|(k, (n, o))| (*k, n.clone(), *o)).collect())
        .unwrap_or_default()
}

/// The names set or loaded by the user (to write to the state file).
pub fn user_names() -> BTreeMap<[u8; 6], String> {
    all()
        .into_iter()
        .filter(|(_, _, o)| *o == Origin::User)
        .map(|(m, n, _)| (m, n))
        .collect()
}

/// Changes by the user so far (compare to see whether to save).
pub fn user_generation() -> u64 {
    USER_GEN.load(Ordering::Relaxed)
}

/// `mac` announced the host name `name` (DHCP, mDNS, NetBIOS).
pub fn announce(mac: [u8; 6], name: &str) {
    if mac == [0; 6] || name.trim().is_empty() {
        return;
    }
    if let Ok(m) = ANNOUNCED.read()
        && m.get(&mac)
            .is_some_and(|v| v.iter().any(|n| same_name(n, name)))
    {
        return;
    }
    let Ok(mut m) = ANNOUNCED.write() else { return };
    if m.len() >= ANNOUNCED_MACS && !m.contains_key(&mac) {
        return;
    }
    let v = m.entry(mac).or_default();
    if !v.iter().any(|n| same_name(n, name)) {
        if v.len() >= NAMES_PER_MAC {
            v.remove(0);
        }
        v.push(clean(name));
    }
}

/// The host names `mac` announced.
pub fn announced(mac: &[u8; 6]) -> Vec<String> {
    ANNOUNCED
        .read()
        .ok()
        .and_then(|m| m.get(mac).cloned())
        .unwrap_or_default()
}

/// A hint for a randomized MAC without a name of its own: the name of
/// another device the user named that announced one of the same host names
/// ("possibly Kim's phone"). Only a hint – nothing is merged.
pub fn possibly(mac: &[u8; 6]) -> Option<String> {
    if !crate::oui::randomized(mac) || get(mac).is_some() {
        return None;
    }
    let mine = announced(mac);
    if mine.is_empty() {
        return None;
    }
    let ann = ANNOUNCED.read().ok()?;
    let names = NAMES.read().ok()?;
    for (other, (name, _)) in names.iter() {
        if other == mac {
            continue;
        }
        if let Some(theirs) = ann.get(other)
            && theirs.iter().any(|t| mine.iter().any(|n| same_name(n, t)))
        {
            return Some(name.clone());
        }
    }
    None
}

/// Does `name` (case-insensitive; `.local`-like suffixes ignored) name
/// `candidate`?
pub fn same_name(name: &str, candidate: &str) -> bool {
    // Without allocating: the Watcher calls this for every announcement.
    fn norm(s: &str) -> &str {
        let s = s.trim().trim_end_matches('.');
        let n = s.len();
        if n >= 6 && s.is_char_boundary(n - 6) && s[n - 6..].eq_ignore_ascii_case(".local") {
            &s[..n - 6]
        } else {
            s
        }
    }
    let (a, b) = (norm(name), norm(candidate));
    !a.is_empty()
        && a.chars()
            .flat_map(char::to_lowercase)
            .eq(b.chars().flat_map(char::to_lowercase))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The name table and its generation counter are process-wide: the
    /// tests that set user names run one after another.
    static LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

    #[test]
    fn names_are_cleaned_set_and_removed() {
        let _g = LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let mac = [0x02, 0xde, 0xad, 0, 0, 0x01];
        let g = user_generation();
        set(mac, "  Living\troom, TV\n ", Origin::User);
        assert_eq!(get(&mac).as_deref(), Some("Living room TV"));
        assert!(user_generation() > g);
        assert_eq!(
            user_names().get(&mac).map(String::as_str),
            Some("Living room TV")
        );
        let g = user_generation();
        set(mac, "Living room TV", Origin::User);
        assert_eq!(user_generation(), g, "no change, no save");
        set(mac, "", Origin::User);
        assert_eq!(get(&mac), None);
        let other = [0x02, 0xde, 0xad, 0, 0, 0x02];
        set(other, &"x".repeat(100), Origin::Config);
        assert_eq!(get(&other).unwrap().chars().count(), MAX_CHARS);
        assert!(!user_names().contains_key(&other));
        set(other, "", Origin::Config);
        assert!(same_name("NAS", "nas.local"));
        assert!(!same_name("", ""));
    }

    /// A phone named by the user rotates its MAC: the new randomized MAC
    /// that announces the same host name gets the hint, nothing is merged.
    #[test]
    fn rotated_mac_gets_a_possibly_hint_only() {
        let _g = LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let old = [0x6a, 0x10, 0x20, 0x30, 0x40, 0x01];
        let new = [0x7e, 0x99, 0x88, 0x77, 0x66, 0x02];
        let stranger = [0x7e, 0x99, 0x88, 0x77, 0x66, 0x03];
        let vendor_mac = [0x00, 0x17, 0x88, 0x77, 0x66, 0x04];
        set(old, "Kim's phone", Origin::User);
        announce(old, "Kims-iPhone");
        announce(new, "kims-iphone.local");
        announce(stranger, "Other-Phone");
        announce(vendor_mac, "Kims-iPhone");
        assert_eq!(possibly(&new).as_deref(), Some("Kim's phone"));
        assert_eq!(get(&new), None, "never merged");
        assert_eq!(possibly(&stranger), None);
        assert_eq!(possibly(&old), None, "named itself");
        assert_eq!(possibly(&vendor_mac), None, "only randomized MACs");
        assert_eq!(announced(&new), vec!["kims-iphone.local".to_string()]);
        set(old, "", Origin::User);
        assert_eq!(possibly(&new), None);
    }
}
