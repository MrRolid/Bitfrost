//! Info card (SCENES 7.3): clicking any object in any panel shows the flow
//! it was drawn from – protocol, peer, name, volume, age, class, entropy –
//! and which events it came from (SCENES 0.1/11). The same card for every
//! scene; every identifier goes through [`Ui`] (stealth hides, promo fakes).

use bitfrost_core::{FlowRecord, NameKind, kind, l7};

use crate::flows::{FlowKey, FlowStats};
use crate::ui::Ui;

/// Human readable byte count (B, kB, MB, GB; decimal).
pub fn bytes(n: u64) -> String {
    let f = n as f64;
    if f < 1e3 {
        format!("{n} B")
    } else if f < 1e6 {
        format!("{:.1} kB", f / 1e3)
    } else if f < 1e9 {
        format!("{:.1} MB", f / 1e6)
    } else {
        format!("{:.2} GB", f / 1e9)
    }
}

/// Duration as m:ss or h:mm:ss.
pub fn duration(s: f64) -> String {
    let s = s.max(0.0) as u64;
    if s >= 3600 {
        format!("{}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60)
    } else {
        format!("{}:{:02}", s / 60, s % 60)
    }
}

/// Milliseconds with a sensible precision ("0.30 ms", "8.0 ms", "250 ms").
pub fn ms(us: u32) -> String {
    let m = us as f64 / 1000.0;
    if m < 1.0 {
        format!("{m:.2} ms")
    } else if m < 100.0 {
        format!("{m:.1} ms")
    } else {
        format!("{m:.0} ms")
    }
}

/// RTT line: "min / smoothed, n samples"; "not measured" only when the
/// probe has no sample for the flow.
pub fn rtt_value(rtt: Option<bitfrost_core::RttStats>, ui: &Ui) -> String {
    match rtt {
        Some(r) if r.measured() => ui.ta(
            if r.mirror {
                "card-rtt-mirror"
            } else {
                "card-rtt-value"
            },
            &[
                ("min", ms(r.min_us).as_str().into()),
                ("srtt", ms(r.srtt_us).as_str().into()),
                ("n", r.samples.into()),
            ],
        ),
        _ => ui.t("card-rtt-unknown"),
    }
}

/// The open card: which flow, opened in which panel.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Card {
    pub key: FlowKey,
    pub pid: u32,
    pub panel: usize,
    /// Where it was clicked (window px), the card is placed next to it.
    pub at: (f32, f32),
}

/// Transport / kind name.
fn transport(k: u8, ip_proto: Option<u8>) -> &'static str {
    match (k, ip_proto) {
        (kind::TCP, _) | (_, Some(6)) => "TCP",
        (kind::UDP, _) | (_, Some(17)) => "UDP",
        (kind::ICMP, _) => "ICMP",
        (kind::ARP, _) => "ARP",
        _ => "",
    }
}

/// The LAN device a card is about: the flow's on-link far side with its
/// MAC (the device N names). A host behind the gateway arrives with the
/// router's MAC and is no device of its own here (rc8).
pub fn lan_device(rec: &FlowRecord) -> Option<[u8; 6]> {
    let m = rec.remote_mac;
    let usable = m != [0; 6] && !bitfrost_core::oui::group(&m);
    let private = bitfrost_core::netmodel::on_link(&rec.remote_ip, rec.v6)
        && rec.remote_ip.iter().any(|&b| b != 0);
    (usable && private).then_some(m)
}

/// "Living room TV (Vendor)", the vendor alone, or the MAC; a randomized
/// MAC says so ("randomized MAC · possibly Kim's phone").
pub fn device_value(mac: &[u8; 6], ui: &Ui) -> String {
    let vendor = bitfrost_core::watch::vendor_markup(mac).map(|v| ui.render(&v));
    match (ui.device_name(mac), vendor) {
        (Some(n), Some(v)) => format!("{n} ({v})"),
        (Some(n), None) => n,
        (None, Some(v)) => v.to_string(),
        (None, None) => ui.render(&bitfrost_core::markup::mac(
            &bitfrost_core::watch::mac_text(mac),
        )),
    }
}

/// Card lines (label, value), top to bottom.
pub fn lines(
    key: FlowKey,
    stats: Option<&FlowStats>,
    rec: Option<&FlowRecord>,
    source: &str,
    clock: f64,
    ui: &Ui,
) -> Vec<(String, String)> {
    let mut out = Vec::with_capacity(10);
    let hidden = ui.t("card-hidden");
    let none = "–".to_string();
    let l7v = rec.map(|r| r.l7).or(stats.map(|s| s.l7)).unwrap_or(0);
    let k = stats.map(|s| s.kind).unwrap_or(0);
    let proto = match k {
        kind::DISK_R => ui.t("card-disk-read"),
        kind::DISK_W | kind::DISK_FLUSH => ui.t("card-disk-write"),
        _ => {
            let t = transport(k, rec.map(|r| r.ip_proto));
            if l7v == l7::UNKNOWN {
                if t.is_empty() {
                    none.clone()
                } else {
                    t.to_string()
                }
            } else {
                format!("{} / {t}", l7::name(l7v).to_uppercase())
            }
        }
    };
    out.push((ui.t("card-protocol"), proto));
    let peer = match rec {
        _ if ui.privacy.hides() => hidden.clone(),
        Some(r) => {
            let ip = ui.record_ip(r);
            match ip {
                std::net::IpAddr::V6(a) => format!("[{a}]:{}", r.remote_port),
                std::net::IpAddr::V4(a) => format!("{a}:{}", r.remote_port),
            }
        }
        None => none.clone(),
    };
    out.push((ui.t("card-peer"), peer));
    let name = match rec {
        Some(r) if r.name_kind != NameKind::None => {
            if ui.privacy.hides() {
                hidden.clone()
            } else {
                ui.record_name(r.name_kind, r.name())
            }
        }
        _ => none.clone(),
    };
    out.push((ui.t("card-name"), name));
    if let Some(mac) = rec.and_then(lan_device) {
        let v = if ui.privacy.hides() {
            hidden.clone()
        } else {
            device_value(&mac, ui)
        };
        out.push((ui.t("card-device"), v));
    }
    match stats {
        Some(s) => {
            out.push((
                ui.t("card-volume"),
                ui.ta(
                    "card-volume-value",
                    &[
                        ("total", bytes(s.bytes()).as_str().into()),
                        ("down", bytes(s.bytes_in).as_str().into()),
                        ("up", bytes(s.bytes_out).as_str().into()),
                    ],
                ),
            ));
            out.push((
                ui.t("card-age"),
                ui.ta(
                    "card-age-value",
                    &[
                        ("age", duration(clock - s.first).as_str().into()),
                        ("idle", duration(clock - s.last).as_str().into()),
                    ],
                ),
            ));
            out.push((ui.t("card-class"), ui.class(s.vclass)));
            out.push((
                ui.t("card-entropy"),
                format!("{:.1} b/B", s.entropy as f32 / 255.0 * 8.0),
            ));
            out.push((
                ui.t("card-events"),
                ui.ta(
                    "card-events-value",
                    &[
                        ("packets", s.packets.into()),
                        ("first", duration(s.first).as_str().into()),
                    ],
                ),
            ));
        }
        None => out.push((ui.t("card-volume"), ui.t("card-expired"))),
    }
    out.push((ui.t("card-rtt"), rtt_value(rec.map(|r| r.rtt), ui)));
    out.push((ui.t("card-source"), ui.plain(source)));
    let _ = key;
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::i18n::Lang;
    use crate::ui::Privacy;
    use bitfrost_core::VisualClass;
    use bitfrost_core::promo::PromoConfig;

    fn rec() -> FlowRecord {
        let mut r = FlowRecord {
            flow_id: 9,
            l7: l7::TLS,
            ip_proto: 6,
            remote_port: 443,
            ..Default::default()
        };
        r.remote_ip[..4].copy_from_slice(&[198, 51, 100, 7]);
        r.set_name(NameKind::Sni, "intranet.corp.local");
        r
    }

    fn stats() -> FlowStats {
        FlowStats {
            first: 10.0,
            last: 70.0,
            packets: 42,
            bytes_in: 120_000,
            bytes_out: 3_000,
            vclass: VisualClass::Tls,
            entropy: 250,
            l7: l7::TLS,
            kind: kind::TCP,
            src_port: 50000,
            dst_port: 443,
            outbound: true,
        }
    }

    #[test]
    fn card_shows_the_flow_and_hides_by_privacy() {
        let r = rec();
        let s = stats();
        let office = Ui::new(Lang::En, Privacy::Office, PromoConfig::default());
        let l = lines((0, 9), Some(&s), Some(&r), "lan", 75.0, &office);
        let all: Vec<String> = l.iter().map(|(a, b)| format!("{a} {b}")).collect();
        let text = all.join("\n");
        assert!(text.contains("TLS / TCP"), "{text}");
        assert!(text.contains("198.51.100.7:443"), "{text}");
        assert!(text.contains("intranet.corp.local"), "{text}");
        assert!(text.contains("123.0 kB"), "{text}");
        assert!(text.contains("1:05"), "{text}");
        assert!(text.contains("RTT not measured"), "{text}");
        let mut r2 = r;
        r2.rtt.add(8_000);
        r2.rtt.add(9_600);
        let text: String = lines((0, 9), Some(&s), Some(&r2), "lan", 75.0, &office)
            .iter()
            .map(|(a, b)| format!("{a} {b}\n"))
            .collect();
        assert!(
            text.contains("RTT min 8.0 ms / smoothed 8.2 ms (2 samples)"),
            "{text}"
        );
        r2.rtt.mirror = true;
        let text: String = lines((0, 9), Some(&s), Some(&r2), "lan", 75.0, &office)
            .iter()
            .map(|(a, b)| format!("{a} {b}\n"))
            .collect();
        assert!(text.contains("between the two hosts"), "{text}");
        assert_eq!(ms(300), "0.30 ms");
        assert_eq!(ms(250_000), "250 ms");
        let stealth = Ui::new(Lang::En, Privacy::Stealth, PromoConfig::default());
        let text: String = lines((0, 9), Some(&s), Some(&r), "lan", 75.0, &stealth)
            .iter()
            .map(|(a, b)| format!("{a} {b}\n"))
            .collect();
        assert!(
            !text.contains("198.51") && !text.contains("intranet"),
            "{text}"
        );
        let promo = Ui::new(Lang::En, Privacy::Promo, PromoConfig::default());
        let text: String = lines((0, 9), Some(&s), Some(&r), "lan", 75.0, &promo)
            .iter()
            .map(|(a, b)| format!("{a} {b}\n"))
            .collect();
        assert!(
            !text.contains("198.51.100.7") && !text.contains("intranet"),
            "{text}"
        );
    }

    #[test]
    fn lan_device_line_shows_the_users_name_by_privacy() {
        let mac = [0x02, 0x5a, 0x11, 0x22, 0x33, 0x44];
        let mut r = rec();
        r.remote_ip = [0; 16];
        r.remote_ip[..4].copy_from_slice(&[192, 168, 1, 77]);
        r.remote_mac = mac;
        assert_eq!(lan_device(&r), Some(mac));
        bitfrost_core::devnames::set(mac, "Garden camera", bitfrost_core::devnames::Origin::User);
        let text = |p: Privacy| -> String {
            let ui = Ui::new(Lang::En, p, PromoConfig::default());
            lines((0, 9), None, Some(&r), "lan", 1.0, &ui)
                .iter()
                .map(|(a, b)| format!("{a} {b}\n"))
                .collect()
        };
        assert!(
            text(Privacy::Office).contains("device Garden camera"),
            "{}",
            text(Privacy::Office)
        );
        assert!(!text(Privacy::Stealth).contains("Garden"));
        let promo = text(Privacy::Promo);
        assert!(
            promo.contains("device ") && !promo.contains("Garden"),
            "{promo}"
        );
        bitfrost_core::devnames::set(mac, "", bitfrost_core::devnames::Origin::User);
        // A public far side is no LAN device.
        assert_eq!(lan_device(&rec()), None);
    }

    #[test]
    fn randomized_lan_device_is_marked_in_card_and_label() {
        let mac = [0x5e, 0x01, 0x02, 0x03, 0x04, 0x05];
        let mut r = rec();
        r.remote_ip = [0; 16];
        r.remote_ip[..4].copy_from_slice(&[192, 168, 1, 88]);
        r.remote_mac = mac;
        let ui = Ui::new(Lang::En, Privacy::Office, PromoConfig::default());
        let card: String = lines((0, 9), None, Some(&r), "lan", 1.0, &ui)
            .iter()
            .map(|(a, b)| format!("{a} {b}\n"))
            .collect();
        assert!(card.contains("device randomized MAC"), "{card}");
        let label = crate::labels::lines(&r, &ui);
        assert!(label.iter().any(|l| l == "randomized MAC"), "{label:?}");
    }

    #[test]
    fn formats() {
        assert_eq!(bytes(999), "999 B");
        assert_eq!(bytes(1_500_000), "1.5 MB");
        assert_eq!(duration(3725.0), "1:02:05");
    }
}
