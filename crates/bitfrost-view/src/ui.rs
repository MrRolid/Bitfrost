//! Everything that decides how text looks on screen: the UI language, the
//! privacy level and the promo mapping. All text drawn by the viewer goes
//! through [`Ui`], so the promo guarantee ("a real value never appears")
//! holds in one place.

use bitfrost_core::markup::{self, Piece, SpanKind};
use bitfrost_core::promo::{Promo, PromoConfig};
use bitfrost_core::{FlowRecord, NameKind};

use crate::i18n::{Arg, I18n, Lang};

/// Privacy levels (SPEC 8, key P).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Privacy {
    /// Everything visible.
    Lab,
    /// Everything visible (default; office policy decides what is captured).
    #[default]
    Office,
    /// Addresses, names and readable payload hidden.
    Stealth,
    /// Realistic fake identifiers for filming (SPEC 8.1).
    Promo,
}

impl Privacy {
    pub const ALL: [Privacy; 4] = [
        Privacy::Lab,
        Privacy::Office,
        Privacy::Stealth,
        Privacy::Promo,
    ];

    pub fn id(self) -> &'static str {
        match self {
            Privacy::Lab => "lab",
            Privacy::Office => "office",
            Privacy::Stealth => "stealth",
            Privacy::Promo => "promo",
        }
    }

    /// Names or the old numbers 0..=2 (and 3 = promo).
    pub fn parse(s: &str) -> Option<Privacy> {
        Some(match s.trim().to_ascii_lowercase().as_str() {
            "lab" | "0" => Privacy::Lab,
            "office" | "1" => Privacy::Office,
            "stealth" | "2" => Privacy::Stealth,
            "promo" | "3" => Privacy::Promo,
            _ => return None,
        })
    }

    pub fn next(self) -> Privacy {
        let i = Privacy::ALL.iter().position(|&p| p == self).unwrap_or(0);
        Privacy::ALL[(i + 1) % Privacy::ALL.len()]
    }

    /// Addresses and names are not shown at all.
    pub fn hides(self) -> bool {
        self == Privacy::Stealth
    }

    /// Raw payload bytes may be drawn as readable text (in promo they could
    /// contain real names, so they are drawn as hex / katakana).
    pub fn readable_payload(self) -> bool {
        matches!(self, Privacy::Lab | Privacy::Office)
    }
}

pub struct Ui {
    pub i18n: I18n,
    pub privacy: Privacy,
    pub promo: Promo,
}

impl Ui {
    pub fn new(lang: Lang, privacy: Privacy, promo: PromoConfig) -> Ui {
        Ui {
            i18n: I18n::new(lang),
            privacy,
            promo: Promo::new(promo),
        }
    }

    pub fn t(&self, id: &str) -> String {
        self.i18n.t(id)
    }

    pub fn ta(&self, id: &str, args: &[(&str, Arg<'_>)]) -> String {
        self.i18n.ta(id, args)
    }

    fn word(&self, key: &str) -> String {
        self.i18n.t(&format!("w-{key}"))
    }

    /// A marked-up probe string (ticker, anomaly, falling words) as shown
    /// at the current language and privacy level.
    pub fn render(&self, s: &str) -> String {
        match self.privacy {
            Privacy::Promo => self.promo.render(s, &|k| self.word(k)),
            Privacy::Stealth => {
                let mut out = String::new();
                for p in markup::pieces(s) {
                    match p {
                        Piece::Text(t) => out.push_str(t),
                        Piece::Span(SpanKind::Word, k) => out.push_str(&self.word(k)),
                        Piece::Span(_, v) => {
                            out.extend(std::iter::repeat_n('▒', v.chars().count().clamp(3, 8)))
                        }
                    }
                }
                out
            }
            Privacy::Lab | Privacy::Office => {
                let mut out = String::new();
                for p in markup::pieces(s) {
                    match p {
                        Piece::Text(t) => out.push_str(t),
                        Piece::Span(SpanKind::Word, k) => out.push_str(&self.word(k)),
                        Piece::Span(_, v) => out.push_str(v),
                    }
                }
                out
            }
        }
    }

    /// Free text that is not marked up (source names, file names in the
    /// HUD): scrubbed in promo.
    pub fn plain(&self, s: &str) -> String {
        match self.privacy {
            Privacy::Promo => self.promo.scrub(s),
            _ => s.to_string(),
        }
    }

    /// Remote address of a flow record.
    pub fn record_ip(&self, rec: &FlowRecord) -> std::net::IpAddr {
        let a = rec.remote_addr();
        if self.privacy != Privacy::Promo {
            return a;
        }
        match a {
            std::net::IpAddr::V4(v) => self.promo.ipv4(v).into(),
            std::net::IpAddr::V6(v) => self.promo.ipv6(v).into(),
        }
    }

    /// Name of a flow record by its kind.
    pub fn record_name(&self, kind: NameKind, name: &str) -> String {
        if self.privacy != Privacy::Promo {
            return name.to_string();
        }
        match kind {
            NameKind::None => String::new(),
            NameKind::Sni | NameKind::Dns => self.promo.name(name),
            NameKind::File => self.promo.path(name),
            NameKind::Url => self.promo.url(name),
            NameKind::Host => self.promo.host(name),
        }
    }

    /// The user's name of a device (`[devices]`, N in the info card)
    /// through the privacy level: stealth hides it, promo fakes it.
    pub fn device_name(&self, mac: &[u8; 6]) -> Option<String> {
        if self.privacy.hides() {
            return None;
        }
        let n = bitfrost_core::devnames::get(mac)?;
        Some(match self.privacy {
            Privacy::Promo => self.promo.host(&n),
            _ => n,
        })
    }

    /// A bare local host name (promo fakes it, other levels keep it).
    pub fn plain_host(&self, s: &str) -> String {
        match self.privacy {
            Privacy::Promo => self.promo.host(s),
            _ => s.to_string(),
        }
    }

    /// Translated class label.
    pub fn class(&self, vc: bitfrost_core::VisualClass) -> String {
        self.i18n.t(&format!("class-{}", vc.id()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bitfrost_core::markup as mk;

    /// A device name in a Watcher line (the return notice) is a local
    /// name: promo fakes it, stealth hides it.
    #[test]
    fn device_names_follow_the_privacy_level() {
        let s = format!(
            "{} {} 2 h 5 min",
            mk::host("Garden camera"),
            mk::word("back-after")
        );
        let ui = |p| Ui::new(Lang::En, p, PromoConfig::default());
        assert_eq!(
            ui(Privacy::Office).render(&s),
            "Garden camera is back after 2 h 5 min"
        );
        let promo = ui(Privacy::Promo).render(&s);
        assert!(!promo.contains("Garden"), "{promo}");
        assert!(!ui(Privacy::Stealth).render(&s).contains("Garden"));
    }

    /// A randomized MAC is marked as such in evidence (and so in `bitfrost
    /// watch`), with the "possibly" hint from a matching announced name;
    /// promo fakes and stealth hides the hinted name.
    #[test]
    fn randomized_macs_are_marked_with_a_hint() {
        use bitfrost_core::devnames;
        let named = [0x02, 0x44, 0x55, 0x66, 0x77, 0x01];
        let rotated = [0x2a, 0x44, 0x55, 0x66, 0x77, 0x02];
        devnames::set(named, "Garden tablet", devnames::Origin::User);
        devnames::announce(named, "garden-tab");
        devnames::announce(rotated, "garden-tab");
        let ev = bitfrost_core::watch::mac_vendor(&rotated);
        let ui = |p| Ui::new(Lang::En, p, PromoConfig::default());
        assert_eq!(
            ui(Privacy::Office).render(&ev),
            "2a:44:55:66:77:02 (randomized MAC · possibly Garden tablet)"
        );
        let promo = ui(Privacy::Promo).render(&ev);
        assert!(
            promo.contains("randomized MAC") && !promo.contains("Garden"),
            "{promo}"
        );
        let stealth = ui(Privacy::Stealth).render(&ev);
        assert!(
            stealth.contains("randomized MAC") && !stealth.contains("Garden"),
            "{stealth}"
        );
        let cs = Ui::new(Lang::Cs, Privacy::Office, PromoConfig::default());
        let word = cs.render(&bitfrost_core::markup::word("randomized-mac"));
        assert_eq!(word, cs.i18n.t("w-randomized-mac"));
        assert_ne!(word, ui(Privacy::Office).i18n.t("w-randomized-mac"));
        devnames::set(named, "", devnames::Origin::User);
    }

    #[test]
    fn levels_render_differently() {
        let s = format!("{} · {}", mk::word("to-us"), mk::ip("192.168.1.5"));
        let mut ui = Ui::new(Lang::En, Privacy::Office, PromoConfig::default());
        assert_eq!(ui.render(&s), "to us · 192.168.1.5");
        ui.i18n.set_lang(Lang::Cs);
        let to_us = ui.i18n.t("w-to-us");
        assert_ne!(to_us, "to us");
        assert_eq!(ui.render(&s), format!("{to_us} · 192.168.1.5"));
        ui.privacy = Privacy::Stealth;
        assert!(!ui.render(&s).contains("192"));
        ui.privacy = Privacy::Promo;
        let r = ui.render(&s);
        assert!(
            r.starts_with(&format!("{to_us} · 192.168.")) && !r.contains("192.168.1.5"),
            "{r}"
        );
        assert_eq!(Privacy::parse("2"), Some(Privacy::Stealth));
        assert_eq!(Privacy::Promo.next(), Privacy::Lab);
    }
}
