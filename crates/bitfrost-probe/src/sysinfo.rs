//! Interfaces, their addresses and block devices (for `bitfrost list` and the
//! capture setup). Reads /sys and `getifaddrs`, needs no privileges.

use std::collections::BTreeMap;
use std::ffi::CStr;
use std::fs;
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};
use std::path::Path;

#[derive(Clone, Debug, Default)]
pub struct NetIface {
    pub name: String,
    pub index: u32,
    /// ARPHRD_* from /sys/class/net/X/type.
    pub hw_type: u16,
    pub mac: Option<String>,
    pub up: bool,
    pub carrier: Option<bool>,
    pub speed_mbps: Option<u32>,
    pub mtu: Option<u32>,
    pub wireless: bool,
    pub virtual_: bool,
    pub addrs: Vec<IpAddr>,
}

impl NetIface {
    pub fn kind_label(&self) -> &'static str {
        match self.hw_type {
            772 => "loopback",
            65534 => "tunnel (raw IP)",
            1 if self.wireless => "wifi",
            1 if self.virtual_ => "virtual ethernet",
            1 => "ethernet",
            512 => "ppp",
            768 | 769 | 776 => "tunnel",
            801..=803 => "wifi (monitor)",
            _ => "other",
        }
    }
}

#[derive(Clone, Debug, Default)]
pub struct BlockDev {
    pub name: String,
    pub size_bytes: u64,
    pub rotational: bool,
    pub removable: bool,
    pub model: Option<String>,
}

fn read_trim(p: &Path) -> Option<String> {
    fs::read_to_string(p).ok().map(|s| s.trim().to_string())
}

/// All network interfaces with addresses, sorted by index.
pub fn interfaces() -> Vec<NetIface> {
    let mut out = Vec::new();
    let addrs = local_addresses();
    if let Ok(rd) = fs::read_dir("/sys/class/net") {
        for e in rd.flatten() {
            let name = e.file_name().to_string_lossy().into_owned();
            let p = e.path();
            let num = |f: &str| read_trim(&p.join(f)).and_then(|s| s.parse::<i64>().ok());
            let flags = read_trim(&p.join("flags"))
                .and_then(|s| i64::from_str_radix(s.trim_start_matches("0x"), 16).ok())
                .unwrap_or(0);
            let real = fs::canonicalize(&p)
                .map(|r| r.to_string_lossy().into_owned())
                .unwrap_or_default();
            out.push(NetIface {
                index: num("ifindex").unwrap_or(0) as u32,
                hw_type: num("type").unwrap_or(0) as u16,
                mac: read_trim(&p.join("address"))
                    .filter(|m| !m.is_empty() && m != "00:00:00:00:00:00"),
                up: flags & 1 != 0,
                carrier: num("carrier").map(|c| c == 1),
                speed_mbps: num("speed").filter(|&s| s > 0).map(|s| s as u32),
                mtu: num("mtu").map(|m| m as u32),
                wireless: p.join("wireless").exists() || p.join("phy80211").exists(),
                virtual_: real.contains("/devices/virtual/"),
                addrs: addrs.get(&name).cloned().unwrap_or_default(),
                name,
            });
        }
    }
    out.sort_by_key(|i| i.index);
    out
}

pub fn interface(name: &str) -> Option<NetIface> {
    interfaces().into_iter().find(|i| i.name == name)
}

/// Addresses per interface from getifaddrs(3).
pub fn local_addresses() -> BTreeMap<String, Vec<IpAddr>> {
    let mut map: BTreeMap<String, Vec<IpAddr>> = BTreeMap::new();
    let mut ifap: *mut libc::ifaddrs = std::ptr::null_mut();
    // SAFETY: getifaddrs fills a linked list that we walk read-only and free.
    unsafe {
        if libc::getifaddrs(&mut ifap) != 0 {
            return map;
        }
        let mut cur = ifap;
        while !cur.is_null() {
            let ifa = &*cur;
            cur = ifa.ifa_next;
            if ifa.ifa_addr.is_null() || ifa.ifa_name.is_null() {
                continue;
            }
            let name = CStr::from_ptr(ifa.ifa_name).to_string_lossy().into_owned();
            let fam = (*ifa.ifa_addr).sa_family as i32;
            let ip = match fam {
                libc::AF_INET => {
                    let sa = &*(ifa.ifa_addr as *const libc::sockaddr_in);
                    IpAddr::V4(Ipv4Addr::from(u32::from_be(sa.sin_addr.s_addr)))
                }
                libc::AF_INET6 => {
                    let sa = &*(ifa.ifa_addr as *const libc::sockaddr_in6);
                    IpAddr::V6(Ipv6Addr::from(sa.sin6_addr.s6_addr))
                }
                _ => continue,
            };
            map.entry(name).or_default().push(ip);
        }
        libc::freeifaddrs(ifap);
    }
    map
}

/// Subnets per interface from getifaddrs(3): every address with its
/// netmask as a prefix (the on-link networks, rc8).
pub fn local_prefixes() -> BTreeMap<String, Vec<bitfrost_core::netmodel::Cidr>> {
    use bitfrost_core::netmodel::Cidr;
    let mut map: BTreeMap<String, Vec<Cidr>> = BTreeMap::new();
    let mut ifap: *mut libc::ifaddrs = std::ptr::null_mut();
    // SAFETY: getifaddrs fills a linked list that we walk read-only and free.
    unsafe {
        if libc::getifaddrs(&mut ifap) != 0 {
            return map;
        }
        let mut cur = ifap;
        while !cur.is_null() {
            let ifa = &*cur;
            cur = ifa.ifa_next;
            if ifa.ifa_addr.is_null() || ifa.ifa_netmask.is_null() || ifa.ifa_name.is_null() {
                continue;
            }
            let name = CStr::from_ptr(ifa.ifa_name).to_string_lossy().into_owned();
            let fam = (*ifa.ifa_addr).sa_family as i32;
            let mut a = [0u8; 16];
            let (v6, len) = match fam {
                libc::AF_INET => {
                    let sa = &*(ifa.ifa_addr as *const libc::sockaddr_in);
                    let m = &*(ifa.ifa_netmask as *const libc::sockaddr_in);
                    a[..4].copy_from_slice(&sa.sin_addr.s_addr.to_ne_bytes());
                    (false, u32::from_be(m.sin_addr.s_addr).leading_ones() as u8)
                }
                libc::AF_INET6 => {
                    let sa = &*(ifa.ifa_addr as *const libc::sockaddr_in6);
                    let m = &*(ifa.ifa_netmask as *const libc::sockaddr_in6);
                    a = sa.sin6_addr.s6_addr;
                    (
                        true,
                        u128::from_be_bytes(m.sin6_addr.s6_addr).leading_ones() as u8,
                    )
                }
                _ => continue,
            };
            // A host route (/32, /128) says nothing about the link.
            if (!v6 && len >= 32) || (v6 && len >= 128) || len == 0 {
                continue;
            }
            map.entry(name).or_default().push(Cidr::new(a, v6, len));
        }
        libc::freeifaddrs(ifap);
    }
    map
}

/// Whole disks (no partitions, no loop/ram devices with zero size).
pub fn block_devices() -> Vec<BlockDev> {
    let mut out = Vec::new();
    if let Ok(rd) = fs::read_dir("/sys/block") {
        for e in rd.flatten() {
            let name = e.file_name().to_string_lossy().into_owned();
            let p = e.path();
            let sectors: u64 = read_trim(&p.join("size"))
                .and_then(|s| s.parse().ok())
                .unwrap_or(0);
            if sectors == 0 || name.starts_with("ram") {
                continue;
            }
            if name.starts_with("loop") && !p.join("loop/backing_file").exists() {
                continue;
            }
            out.push(BlockDev {
                size_bytes: sectors * 512,
                rotational: read_trim(&p.join("queue/rotational")).as_deref() == Some("1"),
                removable: read_trim(&p.join("removable")).as_deref() == Some("1"),
                model: read_trim(&p.join("device/model")).filter(|m| !m.is_empty()),
                name,
            });
        }
    }
    out.sort_by(|a, b| a.name.cmp(&b.name));
    out
}

pub fn human_bytes(b: u64) -> String {
    const U: [&str; 6] = ["B", "KiB", "MiB", "GiB", "TiB", "PiB"];
    let mut v = b as f64;
    let mut i = 0;
    while v >= 1024.0 && i + 1 < U.len() {
        v /= 1024.0;
        i += 1;
    }
    if i == 0 {
        format!("{b} B")
    } else {
        format!("{v:.1} {}", U[i])
    }
}

/// Effective capabilities of this process (bit mask from /proc/self/status).
pub fn effective_caps() -> Option<u64> {
    let s = fs::read_to_string("/proc/self/status").ok()?;
    let line = s.lines().find(|l| l.starts_with("CapEff:"))?;
    u64::from_str_radix(line.split_whitespace().nth(1)?, 16).ok()
}

pub const CAP_NET_ADMIN: u32 = 12;
pub const CAP_NET_RAW: u32 = 13;

pub fn has_cap(cap: u32) -> bool {
    effective_caps().is_some_and(|c| c & (1 << cap) != 0)
}

/// Interface carrying the IPv4 default route (from /proc/net/route).
pub fn default_route_iface() -> Option<String> {
    let s = fs::read_to_string("/proc/net/route").ok()?;
    s.lines()
        .skip(1)
        .filter_map(|l| {
            let f: Vec<&str> = l.split_whitespace().collect();
            (f.len() > 7 && f[1] == "00000000" && f[7] == "00000000")
                .then(|| (f[0].to_string(), f[6].parse::<u32>().unwrap_or(0)))
        })
        .min_by_key(|(_, metric)| *metric)
        .map(|(n, _)| n)
}

/// What the system says about `iface`: all its addresses, the gateways of
/// its default routes (IPv4 from `/proc/net/route`, IPv6 from
/// `/proc/net/ipv6_route`) and its MAC.
pub fn identity(iface: &str) -> bitfrost_core::identity::LocalIdentity {
    use bitfrost_core::identity::{LocalIdentity, parse_route_v4, parse_route_v6};
    let ifc = interface(iface);
    let mut gateways = fs::read_to_string("/proc/net/route")
        .map(|t| parse_route_v4(&t, iface))
        .unwrap_or_default();
    gateways.extend(
        fs::read_to_string("/proc/net/ipv6_route")
            .map(|t| parse_route_v6(&t, iface))
            .unwrap_or_default(),
    );
    let mac = ifc.as_ref().and_then(|i| i.mac.as_deref()).and_then(|m| {
        let mut b = [0u8; 6];
        let mut it = m.split(':');
        for x in &mut b {
            *x = u8::from_str_radix(it.next()?, 16).ok()?;
        }
        Some(b)
    });
    LocalIdentity {
        iface: iface.to_string(),
        addrs: ifc.map(|i| i.addrs).unwrap_or_default(),
        gateways,
        mac,
        nets: local_prefixes().remove(iface).unwrap_or_default(),
    }
}

/// WiFi PHYs (monitor mode support is queried over nl80211 in M6).
pub fn wifi_phys() -> Vec<String> {
    let mut v: Vec<String> = fs::read_dir("/sys/class/ieee80211")
        .map(|rd| {
            rd.flatten()
                .map(|e| e.file_name().to_string_lossy().into_owned())
                .collect()
        })
        .unwrap_or_default();
    v.sort();
    v
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn loopback_is_listed() {
        let ifs = interfaces();
        let lo = ifs
            .iter()
            .find(|i| i.name == "lo")
            .expect("lo exists on Linux");
        assert_eq!(lo.kind_label(), "loopback");
        assert!(lo.index > 0);
    }

    #[test]
    fn human() {
        assert_eq!(human_bytes(512), "512 B");
        assert_eq!(human_bytes(3 * 1024 * 1024 * 1024), "3.0 GiB");
    }
}
