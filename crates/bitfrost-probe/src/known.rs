//! The known-devices state files of live capture
//! (`<state dir>/devices-<iface>.tsv`, format in
//! [`bitfrost_core::watch::known`]). Only live capture uses them; demo and
//! pcap replay keep no state.

use std::path::{Path, PathBuf};

use bitfrost_core::watch::SeenDevice;
use bitfrost_core::watch::known::KnownDevices;

/// `$XDG_STATE_HOME/bitfrost` or `~/.local/state/bitfrost`;
/// `%LOCALAPPDATA%\Bitfrost` on Windows.
pub fn default_state_dir() -> Option<PathBuf> {
    if cfg!(windows) {
        return std::env::var_os("LOCALAPPDATA")
            .map(PathBuf::from)
            .filter(|p| p.is_absolute())
            .map(|p| p.join("Bitfrost"));
    }
    std::env::var_os("XDG_STATE_HOME")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".local").join("state")))
        .map(|p| p.join("bitfrost"))
}

/// File of one interface (the name is reduced to `[A-Za-z0-9._-]`).
pub fn path(dir: &Path, iface: &str) -> PathBuf {
    let safe: String = iface
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-') {
                c
            } else {
                '_'
            }
        })
        .collect();
    dir.join(format!("devices-{safe}.tsv"))
}

/// The devices known on `iface`; empty when there is no file yet.
pub fn load(dir: &Path, iface: &str) -> KnownDevices {
    let p = path(dir, iface);
    match std::fs::read_to_string(&p) {
        Ok(t) => KnownDevices::parse(&t),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => KnownDevices::default(),
        Err(e) => {
            log::warn!("cannot read known devices {}: {e}", p.display());
            KnownDevices::default()
        }
    }
}

/// Write atomically (temporary file + rename); the directory is created
/// private to the user (the file lists the devices of a home network).
pub fn save(dir: &Path, iface: &str, k: &KnownDevices) -> std::io::Result<()> {
    let mut b = std::fs::DirBuilder::new();
    b.recursive(true);
    #[cfg(unix)]
    std::os::unix::fs::DirBuilderExt::mode(&mut b, 0o700);
    b.create(dir)?;
    let p = path(dir, iface);
    let tmp = p.with_extension("tsv.tmp");
    std::fs::write(&tmp, k.format(iface))?;
    std::fs::rename(&tmp, &p)
}

/// The known devices of every captured interface, kept in step with what
/// the Watcher sees.
pub struct Store {
    dir: PathBuf,
    /// (interface, its devices, changed since the last save), by source id.
    ifaces: Vec<(String, KnownDevices, bool)>,
}

impl Store {
    /// Load the files of `ifaces` (index = source id). The user's device
    /// names in them go to [`bitfrost_core::devnames`].
    pub fn open(dir: PathBuf, ifaces: &[String]) -> Store {
        let ifaces: Vec<(String, KnownDevices, bool)> = ifaces
            .iter()
            .map(|i| (i.clone(), load(&dir, i), false))
            .collect();
        for (_, k, _) in &ifaces {
            for (mac, label) in k.labels() {
                bitfrost_core::devnames::set(mac, label, bitfrost_core::devnames::Origin::User);
            }
            // Names announced in earlier runs: hints across MAC rotation.
            for (mac, d) in &k.devices {
                for n in &d.names {
                    bitfrost_core::devnames::announce(*mac, n);
                }
            }
        }
        Store { dir, ifaces }
    }

    /// Make the files' user names match `names`: a name goes to the file
    /// that knows the device (the first interface's file if none does),
    /// a name no longer in `names` is removed.
    pub fn set_labels(&mut self, names: &std::collections::BTreeMap<[u8; 6], String>) {
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_secs());
        for (_, k, dirty) in &mut self.ifaces {
            let stale: Vec<[u8; 6]> = k
                .labels()
                .filter(|(m, _)| !names.contains_key(m))
                .map(|(m, _)| m)
                .collect();
            for m in stale {
                *dirty |= k.set_label(m, "", now);
            }
        }
        for (mac, name) in names {
            let i = self
                .ifaces
                .iter()
                .position(|(_, k, _)| k.devices.contains_key(mac))
                .unwrap_or(0);
            if let Some((_, k, dirty)) = self.ifaces.get_mut(i) {
                *dirty |= k.set_label(*mac, name, now);
            }
        }
    }

    /// Every MAC known on any of the interfaces (for
    /// `WatchConfig::remembered`).
    pub fn macs(&self) -> Vec<[u8; 6]> {
        let mut v: Vec<[u8; 6]> = self.ifaces.iter().flat_map(|(_, k, _)| k.macs()).collect();
        v.sort_unstable();
        v.dedup();
        v
    }

    /// Devices whose return alert is switched off.
    pub fn quiet(&self) -> Vec<[u8; 6]> {
        let mut v: Vec<[u8; 6]> = self.ifaces.iter().flat_map(|(_, k, _)| k.quiet()).collect();
        v.sort_unstable();
        v.dedup();
        v
    }

    /// Fold in the Watcher's devices; each goes to the file of the
    /// interface it was last seen on.
    pub fn update(&mut self, seen: &[SeenDevice]) {
        for d in seen {
            if let Some((_, k, dirty)) = self.ifaces.get_mut(d.source as usize)
                && k.merge(d)
            {
                *dirty = true;
            }
        }
    }

    /// Write the files that changed.
    pub fn save(&mut self) {
        for (iface, k, dirty) in &mut self.ifaces {
            if !*dirty {
                continue;
            }
            k.prune();
            // The Devices page may have changed the flags meanwhile.
            k.keep_flags(&load(&self.dir, iface));
            match save(&self.dir, iface, k) {
                Ok(()) => *dirty = false,
                Err(e) => log::warn!(
                    "cannot write known devices {}: {e}",
                    path(&self.dir, iface).display()
                ),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dev(mac: [u8; 6], source: u8, t: u64) -> SeenDevice {
        SeenDevice {
            mac,
            source,
            first_ns: t * 1_000_000_000,
            last_ns: t * 1_000_000_000,
            vendor: String::new(),
            names: vec!["host.local".into()],
        }
    }

    #[test]
    fn files_per_interface_round_trip() {
        let dir = std::env::temp_dir().join(format!("bitfrost-known-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let ifaces = vec!["eth0".to_string(), "wl/an".to_string()];
        let mut s = Store::open(dir.clone(), &ifaces);
        assert!(s.macs().is_empty());
        s.update(&[
            dev([2, 0, 0, 0, 0, 1], 0, 10),
            dev([2, 0, 0, 0, 0, 2], 1, 20),
        ]);
        s.save();
        assert!(path(&dir, "eth0").exists());
        assert!(dir.join("devices-wl_an.tsv").exists());
        let s = Store::open(dir.clone(), &ifaces);
        assert_eq!(s.macs(), vec![[2, 0, 0, 0, 0, 1], [2, 0, 0, 0, 0, 2]]);
        // Only the interfaces being captured are loaded.
        let s = Store::open(dir.clone(), &ifaces[..1]);
        assert_eq!(s.macs(), vec![[2, 0, 0, 0, 0, 1]]);
        let k = load(&dir, "eth0");
        assert_eq!(k.devices.values().next().unwrap().names, vec!["host.local"]);
        // A user name goes to the file that knows the device, is loaded
        // back into the name table, and removing it clears the file.
        let mut s = Store::open(dir.clone(), &ifaces);
        let names: std::collections::BTreeMap<[u8; 6], String> =
            [([2, 0, 0, 0, 0, 2], "Kitchen tablet".to_string())].into();
        s.set_labels(&names);
        s.save();
        assert_eq!(load(&dir, "wl/an").labels().count(), 1);
        assert_eq!(load(&dir, "eth0").labels().count(), 0);
        let mut s = Store::open(dir.clone(), &ifaces);
        assert_eq!(
            bitfrost_core::devnames::get(&[2, 0, 0, 0, 0, 2]).as_deref(),
            Some("Kitchen tablet")
        );
        bitfrost_core::devnames::set(
            [2, 0, 0, 0, 0, 2],
            "",
            bitfrost_core::devnames::Origin::User,
        );
        s.set_labels(&Default::default());
        s.save();
        assert_eq!(load(&dir, "wl/an").labels().count(), 0);
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = std::fs::metadata(&dir).unwrap().permissions().mode();
            assert_eq!(mode & 0o077, 0, "state dir is private");
        }
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn flags_from_the_devices_page_survive_the_capture() {
        let dir = std::env::temp_dir().join(format!("bitfrost-flags-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let ifaces = vec!["eth0".to_string()];
        let mut s = Store::open(dir.clone(), &ifaces);
        s.update(&[
            dev([2, 0, 0, 0, 0, 1], 0, 10),
            dev([2, 0, 0, 0, 0, 2], 0, 10),
        ]);
        s.save();
        // The Devices page switches one device to "not known, no alert".
        let mut k = load(&dir, "eth0");
        let d = k.devices.get_mut(&[2, 0, 0, 0, 0, 2]).unwrap();
        d.known = false;
        d.return_alert = false;
        save(&dir, "eth0", &k).unwrap();
        // The running capture saves its own copy: the flags stay.
        s.update(&[dev([2, 0, 0, 0, 0, 2], 0, 30)]);
        s.save();
        let s = Store::open(dir.clone(), &ifaces);
        assert_eq!(s.macs(), vec![[2, 0, 0, 0, 0, 1]]);
        assert_eq!(s.quiet(), vec![[2, 0, 0, 0, 0, 2]]);
        let k = load(&dir, "eth0");
        assert_eq!(k.devices[&[2, 0, 0, 0, 0, 2]].last_seen, 30);
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
