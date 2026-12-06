//! VPN / tunnel control messages (SPEC 2.2): WireGuard message types,
//! IKEv1/IKEv2 exchange types, OpenVPN opcodes. Only handshakes and
//! control messages produce strings; data packets do not.

use super::rd::Rd;

/// WireGuard: message type name for handshake/cookie messages.
pub fn wireguard(d: &[u8], payload_len: u32) -> Option<&'static str> {
    if d.len() < 4 || d[1..4] != [0, 0, 0] {
        return None;
    }
    match (d[0], payload_len) {
        (1, 148) => Some("handshake init"),
        (2, 92) => Some("handshake response"),
        (3, 64) => Some("cookie"),
        (4, 32) => Some("keepalive"),
        _ => None,
    }
}

fn ike_exchange(v2: bool, t: u8) -> String {
    let n = if v2 {
        match t {
            34 => "IKE_SA_INIT",
            35 => "IKE_AUTH",
            36 => "CREATE_CHILD_SA",
            37 => "INFORMATIONAL",
            _ => "",
        }
    } else {
        match t {
            2 => "Main Mode",
            4 => "Aggressive Mode",
            5 => "Informational",
            32 => "Quick Mode",
            _ => "",
        }
    };
    if n.is_empty() {
        format!("exchange {t}")
    } else {
        n.to_string()
    }
}

/// IKE header (UDP 500, or 4500 after the 4-byte non-ESP marker).
pub fn ike(d: &[u8], natt: bool) -> Option<String> {
    let d = if natt {
        if d.get(..4)? != [0, 0, 0, 0] {
            return None; // ESP in UDP
        }
        &d[4..]
    } else {
        d
    };
    let mut r = Rd::new(d);
    r.skip(16)?;
    let _next = r.u8()?;
    let ver = r.u8()?;
    let ex = r.u8()?;
    let flags = r.u8()?;
    let v2 = ver >> 4 == 2;
    if !(v2 || ver >> 4 == 1) {
        return None;
    }
    let role = if v2 {
        match (flags & 0x08 != 0, flags & 0x20 != 0) {
            (true, false) => " (initiator)",
            (_, true) => " (responder)",
            _ => "",
        }
    } else {
        ""
    };
    Some(format!(
        "IKEv{} {}{role}",
        if v2 { 2 } else { 1 },
        ike_exchange(v2, ex)
    ))
}

/// OpenVPN opcode of a UDP payload (TCP: after the 2-byte length).
pub fn openvpn(d: &[u8]) -> Option<&'static str> {
    let op = d.first()? >> 3;
    if d.len() < 9 {
        return None;
    }
    Some(match op {
        1 | 7 | 10 => "hard reset client",
        2 | 8 => "hard reset server",
        3 => "soft reset",
        4 | 11 => "control",
        5 => return None,     // ACK
        6 | 9 => return None, // data
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Rng, pktgen};

    #[test]
    fn wg_types() {
        let mut rng = Rng::new(1);
        assert_eq!(
            wireguard(&pktgen::wireguard(1, 0, &mut rng), 148),
            Some("handshake init")
        );
        assert_eq!(
            wireguard(&pktgen::wireguard(2, 0, &mut rng), 92),
            Some("handshake response")
        );
        assert_eq!(wireguard(&pktgen::wireguard(4, 512, &mut rng), 544), None);
    }

    #[test]
    fn ike_and_openvpn() {
        let p = pktgen::ike_v2(34, true);
        assert_eq!(ike(&p, false).unwrap(), "IKEv2 IKE_SA_INIT (initiator)");
        let mut natt = vec![0, 0, 0, 0];
        natt.extend_from_slice(&pktgen::ike_v2(35, false));
        assert_eq!(ike(&natt, true).unwrap(), "IKEv2 IKE_AUTH (responder)");
        assert!(ike(&[1, 2, 3, 4, 5], true).is_none());
        assert_eq!(
            openvpn(&pktgen::openvpn_reset(true)),
            Some("hard reset client")
        );
        assert_eq!(openvpn(&[0x48, 1, 2, 3, 4, 5, 6, 7, 8, 9]), None);
    }
}
