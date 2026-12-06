//! This host as the operating system reports it, for `bitfrost diag`:
//! the interfaces with a default route, every address on them and the
//! gateway (getifaddrs + the kernel routing table on Linux,
//! GetAdaptersAddresses on Windows).

use bitfrost_core::identity::LocalIdentity;

#[cfg(target_os = "linux")]
pub fn system_identities() -> Vec<LocalIdentity> {
    use bitfrost_probe::sysinfo;
    let mut v: Vec<LocalIdentity> = sysinfo::interfaces()
        .into_iter()
        .filter(|i| i.up && i.name != "lo")
        .map(|i| sysinfo::identity(&i.name))
        .filter(|id| !id.addrs.is_empty())
        .collect();
    // The default route's interface first.
    let def = sysinfo::default_route_iface();
    v.sort_by_key(|id| (Some(&id.iface) != def.as_ref(), id.gateways.is_empty()));
    v
}

#[cfg(windows)]
pub fn system_identities() -> Vec<LocalIdentity> {
    use std::net::IpAddr;
    use windows_sys::Win32::NetworkManagement::IpHelper::{
        GAA_FLAG_INCLUDE_GATEWAYS, GAA_FLAG_SKIP_ANYCAST, GAA_FLAG_SKIP_DNS_SERVER,
        GAA_FLAG_SKIP_MULTICAST, GetAdaptersAddresses, IP_ADAPTER_ADDRESSES_LH,
    };
    use windows_sys::Win32::NetworkManagement::Ndis::IfOperStatusUp;
    use windows_sys::Win32::Networking::WinSock::{AF_UNSPEC, SOCKET_ADDRESS};

    // SAFETY: the socket address points at a SOCKADDR of the given length.
    unsafe fn ip(a: &SOCKET_ADDRESS) -> Option<IpAddr> {
        if a.lpSockaddr.is_null() {
            return None;
        }
        let b = unsafe {
            std::slice::from_raw_parts(a.lpSockaddr as *const u8, a.iSockaddrLength.max(0) as usize)
        };
        let fam = u16::from_ne_bytes([*b.first()?, *b.get(1)?]);
        match fam {
            2 if b.len() >= 8 => Some(IpAddr::from([b[4], b[5], b[6], b[7]])),
            23 if b.len() >= 24 => {
                let mut o = [0u8; 16];
                o.copy_from_slice(&b[8..24]);
                Some(IpAddr::from(o))
            }
            _ => None,
        }
    }

    let flags = GAA_FLAG_INCLUDE_GATEWAYS
        | GAA_FLAG_SKIP_ANYCAST
        | GAA_FLAG_SKIP_MULTICAST
        | GAA_FLAG_SKIP_DNS_SERVER;
    let mut size: u32 = 16 * 1024;
    let mut buf: Vec<u64> = Vec::new();
    let mut ok = false;
    for _ in 0..3 {
        buf = vec![0u64; (size as usize).div_ceil(8)];
        // SAFETY: the buffer is `size` bytes, 8-byte aligned.
        let r = unsafe {
            GetAdaptersAddresses(
                AF_UNSPEC as u32,
                flags,
                std::ptr::null(),
                buf.as_mut_ptr() as *mut IP_ADAPTER_ADDRESSES_LH,
                &mut size,
            )
        };
        if r == 0 {
            ok = true;
            break;
        }
        if r != 111 {
            // Not ERROR_BUFFER_OVERFLOW.
            break;
        }
    }
    let mut out = Vec::new();
    if !ok {
        return out;
    }
    let mut cur = buf.as_ptr() as *const IP_ADAPTER_ADDRESSES_LH;
    // SAFETY: a linked list in `buf`, read while `buf` lives.
    unsafe {
        while !cur.is_null() {
            let a = &*cur;
            cur = a.Next;
            if a.OperStatus != IfOperStatusUp || a.IfType == 24 {
                // Down, or the software loopback.
                continue;
            }
            let mut id = LocalIdentity {
                iface: wide(a.FriendlyName),
                ..LocalIdentity::default()
            };
            let mut u = a.FirstUnicastAddress;
            while !u.is_null() {
                if let Some(x) = ip(&(*u).Address) {
                    id.addrs.push(x);
                    let len = (*u).OnLinkPrefixLength;
                    let full = if x.is_ipv4() { 32 } else { 128 };
                    if len > 0 && len < full {
                        let (k, v6) = match x {
                            IpAddr::V4(a) => {
                                let mut k = [0u8; 16];
                                k[..4].copy_from_slice(&a.octets());
                                (k, false)
                            }
                            IpAddr::V6(a) => (a.octets(), true),
                        };
                        id.nets.push(bitfrost_core::netmodel::Cidr::new(k, v6, len));
                    }
                }
                u = (*u).Next;
            }
            let mut g = a.FirstGatewayAddress;
            while !g.is_null() {
                if let Some(x) = ip(&(*g).Address) {
                    id.gateways.push(x);
                }
                g = (*g).Next;
            }
            if a.PhysicalAddressLength == 6 {
                let mut m = [0u8; 6];
                m.copy_from_slice(&a.PhysicalAddress[..6]);
                id.mac = Some(m);
            }
            if !id.addrs.is_empty() {
                out.push(id);
            }
        }
    }
    out.sort_by_key(|id| id.gateways.is_empty());
    out
}

#[cfg(windows)]
unsafe fn wide(p: *const u16) -> String {
    if p.is_null() {
        return String::new();
    }
    let mut n = 0;
    // SAFETY: a NUL-terminated wide string from the system.
    unsafe {
        while *p.add(n) != 0 {
            n += 1;
        }
        String::from_utf16_lossy(std::slice::from_raw_parts(p, n))
    }
}

#[cfg(not(any(target_os = "linux", windows)))]
pub fn system_identities() -> Vec<LocalIdentity> {
    Vec::new()
}

/// Up interfaces without any address (candidates for a mirror port).
#[cfg(target_os = "linux")]
pub fn addressless() -> Vec<String> {
    bitfrost_probe::sysinfo::interfaces()
        .into_iter()
        .filter(|i| i.up && i.name != "lo" && i.addrs.is_empty())
        .map(|i| i.name)
        .collect()
}

#[cfg(not(target_os = "linux"))]
pub fn addressless() -> Vec<String> {
    Vec::new()
}

/// The capture mode `bitfrost diag` reports: the configured mode, and for
/// `auto` what each interface would start with and why.
pub fn mode_lines(
    cfg: &bitfrost_core::netmodel::NetConfig,
    ids: &[LocalIdentity],
    addressless: &[String],
) -> Vec<String> {
    use bitfrost_core::netmodel::Mode;
    let mut v = Vec::new();
    match cfg.mode {
        Mode::Host => v.push("  host (set by [capture] mode): this host from the system".into()),
        Mode::Mirror => v.push(
            "  mirror (set by [capture] mode): no \"this host\", the gateway is the centre".into(),
        ),
        Mode::Auto => {
            v.push(format!(
                "  auto: mirror when the interface has no address, or when its addresses are in \
                 under {:.1} % of the packets of a 30 s window",
                cfg.mirror_share * 100.0
            ));
            for id in ids {
                v.push(format!(
                    "     {}: host for now (the first 30 s of traffic decide)",
                    id.iface
                ));
            }
            for i in addressless {
                v.push(format!("     {i}: mirror (the interface has no address)"));
            }
        }
    }
    if !cfg.gateways.is_empty() {
        let g: Vec<String> = cfg.gateways.iter().map(|g| g.to_string()).collect();
        v.push(format!("  gateway (given): {}", g.join(", ")));
    }
    if !cfg.local_nets.is_empty() {
        let n: Vec<String> = cfg.local_nets.iter().map(|c| c.to_string()).collect();
        v.push(format!("  local networks (given, the rest is Internet): {}", n.join(", ")));
    }
    v
}

/// The lines `bitfrost diag` prints.
pub fn diag_lines(ids: &[LocalIdentity]) -> Vec<String> {
    if ids.is_empty() {
        return vec!["  no interface with an address".into()];
    }
    let mut v = Vec::new();
    for id in ids {
        let addrs: Vec<String> = id.addrs.iter().map(|a| a.to_string()).collect();
        v.push(format!("  {}: {}", id.iface, addrs.join(", ")));
        if !id.gateways.is_empty() {
            let g: Vec<String> = id.gateways.iter().map(|a| a.to_string()).collect();
            v.push(format!("     gateway (default route): {}", g.join(", ")));
        }
    }
    v
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn diag_lists_every_address_and_the_gateway() {
        let id = LocalIdentity {
            iface: "eth0".into(),
            addrs: vec!["10.20.30.1".parse().unwrap(), "fd00:1::1".parse().unwrap()],
            gateways: vec!["10.20.30.254".parse().unwrap()],
            mac: None,
            nets: Vec::new(),
        };
        let l = diag_lines(std::slice::from_ref(&id));
        assert_eq!(l[0], "  eth0: 10.20.30.1, fd00:1::1");
        assert_eq!(l[1], "     gateway (default route): 10.20.30.254");
        // The capture mode: auto, with an addressless mirror interface.
        let mut cfg = bitfrost_core::netmodel::NetConfig::default();
        let m = mode_lines(&cfg, &[id], &["eth1".into()]);
        assert!(m[0].contains("auto") && m[0].contains("2.0 %"), "{m:?}");
        assert!(m[1].contains("eth0: host"), "{m:?}");
        assert_eq!(m[2], "     eth1: mirror (the interface has no address)");
        cfg.mode = bitfrost_core::netmodel::Mode::Mirror;
        cfg.local_nets = vec![bitfrost_core::netmodel::Cidr::parse("10.20.0.0/16").unwrap()];
        cfg.gateways = vec![bitfrost_core::netmodel::GatewaySpec::parse("10.20.0.1").unwrap()];
        let m = mode_lines(&cfg, &[], &[]);
        assert!(m[0].starts_with("  mirror"), "{m:?}");
        assert_eq!(m[1], "  gateway (given): 10.20.0.1");
        assert!(m[2].ends_with("10.20.0.0/16"), "{m:?}");
    }
}
