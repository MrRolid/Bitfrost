//! Device vendor by MAC address (OUI, the first three bytes).
//!
//! A small built-in excerpt of the public IEEE registry: vendors of typical
//! home and office devices. Not the full registry (SCENES 0 lists the full
//! offline table as future data); an address that is not listed has no
//! vendor, a locally administered one (randomised phone addresses, virtual
//! machines) is reported as such.

/// (OUI, vendor) sorted by OUI.
const TABLE: &[([u8; 3], &str)] = &[
    ([0x00, 0x03, 0x93], "Apple"),
    ([0x00, 0x09, 0x5b], "Netgear"),
    ([0x00, 0x0e, 0x58], "Sonos"),
    ([0x00, 0x11, 0x32], "Synology"),
    ([0x00, 0x14, 0x22], "Dell"),
    ([0x00, 0x17, 0x88], "Philips Hue"),
    ([0x00, 0x1b, 0x21], "Intel"),
    ([0x00, 0x1c, 0xb3], "Apple"),
    ([0x00, 0xd9, 0xd1], "Sony Interactive"),
    ([0x08, 0x3a, 0xf2], "Espressif"),
    ([0x18, 0xb4, 0x30], "Nest Labs"),
    ([0x24, 0x0a, 0xc4], "Espressif"),
    ([0x30, 0xae, 0xa4], "Espressif"),
    ([0x3c, 0x22, 0xfb], "Apple"),
    ([0x3c, 0x5a, 0xb4], "Google"),
    ([0x3c, 0xd9, 0x2b], "HP"),
    ([0x44, 0x61, 0x32], "ecobee"),
    ([0x48, 0xa6, 0xb8], "Sonos"),
    ([0x50, 0x14, 0x79], "iRobot"),
    ([0x50, 0xc7, 0xbf], "TP-Link"),
    ([0x84, 0xcc, 0xa8], "Espressif"),
    ([0x94, 0x83, 0xc4], "GL.iNet"),
    ([0xa4, 0xcf, 0x12], "Espressif"),
    ([0xb0, 0xa7, 0x37], "Roku"),
    ([0xb8, 0x27, 0xeb], "Raspberry Pi"),
    ([0xc4, 0x5b, 0xbe], "Espressif"),
    ([0xd8, 0x3a, 0xdd], "Raspberry Pi"),
    ([0xdc, 0xa6, 0x32], "Raspberry Pi"),
    ([0xf0, 0x18, 0x98], "Apple"),
    ([0xf4, 0xf5, 0xd8], "Google"),
];

/// Locally administered address (bit 1 of the first byte): randomised
/// "private" Wi-Fi addresses of phones, virtual machines, containers.
pub fn locally_administered(mac: &[u8; 6]) -> bool {
    mac[0] & 0x02 != 0
}

/// Group (multicast / broadcast) address.
pub fn group(mac: &[u8; 6]) -> bool {
    mac[0] & 0x01 != 0
}

/// Vendor of a universally administered address, if it is in the table.
pub fn vendor(mac: &[u8; 6]) -> Option<&'static str> {
    if locally_administered(mac) || group(mac) {
        return None;
    }
    let k = [mac[0], mac[1], mac[2]];
    TABLE
        .binary_search_by(|(o, _)| o.cmp(&k))
        .ok()
        .map(|i| TABLE[i].1)
}

/// A randomized ("private") MAC: locally administered unicast, as phones
/// and laptops use per network or rotate. Names, the known-device memory
/// and return notices follow the MAC, so a rotated MAC is a new device.
pub fn randomized(mac: &[u8; 6]) -> bool {
    mac != &[0; 6] && !group(mac) && locally_administered(mac)
}

/// Plain text (state files, logs): the vendor, "randomized MAC" for a
/// locally administered address, `None` otherwise. Displays use
/// `watch::vendor_markup` (translated, with the "possibly" hint).
pub fn describe(mac: &[u8; 6]) -> Option<&'static str> {
    if mac == &[0; 6] || group(mac) {
        None
    } else if locally_administered(mac) {
        Some("randomized MAC")
    } else {
        vendor(mac)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn table_is_sorted_and_lookups_work() {
        assert!(TABLE.windows(2).all(|w| w[0].0 < w[1].0));
        assert_eq!(vendor(&[0x00, 0x17, 0x88, 1, 2, 3]), Some("Philips Hue"));
        assert_eq!(vendor(&[0xdc, 0xa6, 0x32, 9, 9, 9]), Some("Raspberry Pi"));
        assert_eq!(vendor(&[0x00, 0x00, 0x01, 0, 0, 0]), None);
        assert_eq!(describe(&[0x5a, 1, 2, 3, 4, 5]), Some("randomized MAC"));
        assert!(randomized(&[0x5a, 1, 2, 3, 4, 5]));
        assert!(!randomized(&[0x00, 0x17, 0x88, 1, 2, 3]));
        assert!(!randomized(&[0x33, 0x33, 0, 0, 0, 1]));
        assert_eq!(describe(&[0xff; 6]), None);
        assert_eq!(describe(&[0; 6]), None);
    }
}
