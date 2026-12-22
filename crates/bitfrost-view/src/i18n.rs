//! UI languages (Fluent). The UI is natively English; `assets/i18n/<lang>.ftl`
//! holds every text the viewer shows: HUD, ticker words, labels, legends,
//! help. Code only refers to message ids.
//!
//! Why Fluent and not TOML: plural rules per language (Czech has four
//! forms, Japanese and Chinese none), variables and selectors inside the
//! message instead of string concatenation in code, comments for
//! translators, and a standard format that translation tools (Pontoon,
//! Weblate) understand. The files are embedded in the binary.

use std::borrow::Cow;

use fluent_bundle::{FluentArgs, FluentBundle, FluentResource, FluentValue};
use unic_langid::LanguageIdentifier;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Lang {
    #[default]
    En,
    Cs,
    Ja,
    De,
    ZhCn,
    Es,
}

impl Lang {
    pub const ALL: [Lang; 6] = [Lang::En, Lang::Cs, Lang::Ja, Lang::De, Lang::ZhCn, Lang::Es];

    pub fn code(self) -> &'static str {
        match self {
            Lang::En => "en",
            Lang::Cs => "cs",
            Lang::Ja => "ja",
            Lang::De => "de",
            Lang::ZhCn => "zh-CN",
            Lang::Es => "es",
        }
    }

    pub fn parse(s: &str) -> Option<Lang> {
        let s = s.trim().to_ascii_lowercase().replace('_', "-");
        Some(match s.as_str() {
            "en" | "en-us" | "en-gb" | "english" => Lang::En,
            "cs" | "cs-cz" | "cz" | "czech" => Lang::Cs,
            "ja" | "ja-jp" | "jp" | "japanese" => Lang::Ja,
            "de" | "de-de" | "german" => Lang::De,
            "zh-cn" | "zh" | "zh-hans" | "chinese" => Lang::ZhCn,
            "es" | "es-es" | "spanish" => Lang::Es,
            _ => return None,
        })
    }

    pub fn next(self) -> Lang {
        let i = Lang::ALL.iter().position(|&l| l == self).unwrap_or(0);
        Lang::ALL[(i + 1) % Lang::ALL.len()]
    }

    /// Embedded message file.
    pub fn source(self) -> &'static str {
        match self {
            Lang::En => include_str!("../../../assets/i18n/en.ftl"),
            Lang::Cs => include_str!("../../../assets/i18n/cs.ftl"),
            Lang::Ja => include_str!("../../../assets/i18n/ja.ftl"),
            Lang::De => include_str!("../../../assets/i18n/de.ftl"),
            Lang::ZhCn => include_str!("../../../assets/i18n/zh-CN.ftl"),
            Lang::Es => include_str!("../../../assets/i18n/es.ftl"),
        }
    }

    pub fn is_cjk(self) -> bool {
        matches!(self, Lang::Ja | Lang::ZhCn)
    }
}

fn bundle(lang: Lang) -> FluentBundle<FluentResource> {
    let id: LanguageIdentifier = lang.code().parse().expect("valid language id");
    let mut b = FluentBundle::new(vec![id]);
    // No Unicode isolation marks around variables (they would be drawn).
    b.set_use_isolating(false);
    let res = FluentResource::try_new(lang.source().to_string()).unwrap_or_else(|(res, errs)| {
        log::error!("{}.ftl: {} syntax errors", lang.code(), errs.len());
        res
    });
    if let Err(errs) = b.add_resource(res) {
        log::error!("{}.ftl: {} duplicate messages", lang.code(), errs.len());
    }
    b
}

/// Message argument.
pub enum Arg<'a> {
    Str(&'a str),
    Num(f64),
}

impl<'a> From<&'a str> for Arg<'a> {
    fn from(s: &'a str) -> Self {
        Arg::Str(s)
    }
}

impl<'a> From<&'a String> for Arg<'a> {
    fn from(s: &'a String) -> Self {
        Arg::Str(s)
    }
}

impl From<f64> for Arg<'_> {
    fn from(v: f64) -> Self {
        Arg::Num(v)
    }
}

impl From<u64> for Arg<'_> {
    fn from(v: u64) -> Self {
        Arg::Num(v as f64)
    }
}

impl From<u32> for Arg<'_> {
    fn from(v: u32) -> Self {
        Arg::Num(v as f64)
    }
}

impl From<usize> for Arg<'_> {
    fn from(v: usize) -> Self {
        Arg::Num(v as f64)
    }
}

pub struct I18n {
    lang: Lang,
    bundle: FluentBundle<FluentResource>,
    fallback: FluentBundle<FluentResource>,
}

impl I18n {
    pub fn new(lang: Lang) -> I18n {
        I18n {
            lang,
            bundle: bundle(lang),
            fallback: bundle(Lang::En),
        }
    }

    pub fn lang(&self) -> Lang {
        self.lang
    }

    pub fn set_lang(&mut self, lang: Lang) {
        if lang != self.lang {
            self.lang = lang;
            self.bundle = bundle(lang);
        }
    }

    pub fn has(&self, id: &str) -> bool {
        self.bundle.has_message(id)
    }

    /// Message without arguments.
    pub fn t(&self, id: &str) -> String {
        self.ta(id, &[])
    }

    /// Message with arguments. A missing message falls back to English,
    /// then to the id itself (visible, so a missing key is noticed).
    pub fn ta(&self, id: &str, args: &[(&str, Arg<'_>)]) -> String {
        let mut fa = FluentArgs::new();
        for (k, v) in args {
            match v {
                Arg::Str(s) => fa.set(*k, FluentValue::from(*s)),
                Arg::Num(n) => fa.set(*k, FluentValue::from(*n)),
            }
        }
        for b in [&self.bundle, &self.fallback] {
            if let Some(m) = b.get_message(id)
                && let Some(p) = m.value()
            {
                let mut errs = Vec::new();
                let s: Cow<str> = b.format_pattern(p, Some(&fa), &mut errs);
                return s.into_owned();
            }
        }
        id.to_string()
    }
}

/// Message ids of a .ftl source (for tests).
pub fn ids(source: &str) -> Vec<String> {
    let res = match FluentResource::try_new(source.to_string()) {
        Ok(r) => r,
        Err((r, _)) => r,
    };
    res.entries()
        .filter_map(|e| match e {
            fluent_syntax::ast::Entry::Message(m) => Some(m.id.name.to_string()),
            _ => None,
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeSet;

    #[test]
    fn every_language_parses_and_has_every_message() {
        let en: BTreeSet<String> = ids(Lang::En.source()).into_iter().collect();
        assert!(en.len() > 100, "{}", en.len());
        for lang in Lang::ALL {
            let src = lang.source();
            if let Err((_, errs)) = FluentResource::try_new(src.to_string()) {
                panic!("{}.ftl syntax: {errs:?}", lang.code());
            }
            let have: BTreeSet<String> = ids(src).into_iter().collect();
            let missing: Vec<_> = en.difference(&have).collect();
            let extra: Vec<_> = have.difference(&en).collect();
            assert!(missing.is_empty(), "{} missing {missing:?}", lang.code());
            assert!(extra.is_empty(), "{} extra {extra:?}", lang.code());
            // Every message formats without errors with typical arguments.
            let b = bundle(lang);
            let mut fa = FluentArgs::new();
            for (k, v) in [
                ("n", 3.0),
                ("pps", 1234.0),
                ("mbit", 12.5),
                ("iops", 40.0),
                ("mbs", 1.5),
                ("pct", 40.0),
                ("ctrl", 20.0),
                ("vol", 50.0),
                ("events", 10.0),
                ("dropped", 0.0),
                ("kernel", 0.0),
                ("drained", 5.0),
                ("particles", 9.0),
                ("drops", 3.0),
                ("shapes", 3.0),
                ("sparks", 3.0),
                ("flows", 7.0),
                ("strings", 1.0),
                ("spawns", 0.0),
                ("packets", 12.0),
                ("seconds", 60.0),
                ("planets", 4.0),
                ("measured", 3.0),
                ("pn", 1.0),
                ("triggers", 2.0),
                ("names", 12.0),
                ("nx", 1.0),
                ("ln", 1.0),
                ("s", 30.0),
                ("birds", 40.0),
                ("flocks", 5.0),
                ("predators", 1.0),
            ] {
                fa.set(k, FluentValue::from(v));
            }
            for k in [
                "level",
                "adapter",
                "lang",
                "source",
                "key",
                "time",
                "scene",
                "fps",
                "cpu",
                "gpu",
                "bloom",
                "trails",
                "scan",
                "crt",
                "total",
                "down",
                "up",
                "age",
                "idle",
                "first",
                "entropy",
                "printable",
                "filter",
                "row",
                "peak",
                "layout",
                "min",
                "srtt",
                "rate",
                "class",
                "last",
                "span",
                "times",
                "reason",
                "name",
                "device",
                "absent",
                "p",
                "subnet",
                "preset",
                "error",
                "proto",
                "port",
                "ago",
                "lan",
                "internet",
                "flows",
                "by",
                "mode",
                "share",
                "why",
                "detector",
                "client",
            ] {
                fa.set(k, FluentValue::from("x"));
            }
            for id in &en {
                let m = b.get_message(id).unwrap();
                let Some(p) = m.value() else {
                    panic!("{}: {id} has no value", lang.code())
                };
                let mut errs = Vec::new();
                let _ = b.format_pattern(p, Some(&fa), &mut errs);
                assert!(errs.is_empty(), "{} {id}: {errs:?}", lang.code());
            }
        }
    }

    /// Every message id written literally in the viewer's code (`t("..")`,
    /// `ta("..", ..)`, scene names, help groups) exists in en.ftl.
    #[test]
    fn every_id_used_in_code_exists() {
        let en: BTreeSet<String> = ids(Lang::En.source()).into_iter().collect();
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
        let mut missing = Vec::new();
        for f in std::fs::read_dir(&dir).unwrap() {
            let path = f.unwrap().path();
            if path.extension().is_none_or(|e| e != "rs") {
                continue;
            }
            let src = std::fs::read_to_string(&path).unwrap();
            let b = src.as_bytes();
            let mut i = 0;
            while let Some(off) = src[i..].find('"') {
                let start = i + off + 1;
                let Some(len) = src[start..].find('"') else {
                    break;
                };
                let lit = &src[start..start + len];
                i = start + len + 1;
                // Text before the literal (skipping whitespace).
                let mut j = start - 1;
                while j > 0 && b[j - 1].is_ascii_whitespace() {
                    j -= 1;
                }
                let before = &src[..j];
                let call = before.ends_with(".t(") || before.ends_with(".ta(");
                let named = ["scene-", "help-group-", "legend-section-"]
                    .iter()
                    .any(|p| lit.starts_with(p));
                let id_like = !lit.is_empty()
                    && !lit.ends_with('-')
                    && lit
                        .bytes()
                        .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == b'-');
                if (call || named) && id_like && lit != "no-such-message" && !en.contains(lit) {
                    missing.push(format!(
                        "{}: {lit}",
                        path.file_name().unwrap().to_string_lossy()
                    ));
                }
            }
        }
        assert!(missing.is_empty(), "missing in en.ftl: {missing:?}");
        for f in ["all", "text", "encrypted", "compressed", "flow"] {
            assert!(en.contains(&format!("tri-filter-{f}")), "{f}");
        }
    }

    /// Every id the Watcher's notes can carry has a message: detectors,
    /// severities, rules, evidence fields and summary words.
    /// Every kind of ticker line has its tag (the anomaly tag was shown as
    /// the raw id "tag-ANOM" up to v0.11.0-rc2).
    #[test]
    fn every_ticker_tag_exists() {
        use bitfrost_core::StrKind::*;
        for lang in Lang::ALL {
            let i = I18n::new(lang);
            for k in [
                Dns,
                Sni,
                Alpn,
                Device,
                Dhcp,
                Banner,
                Http,
                Arp,
                Process,
                Anomaly,
                File,
                Fingerprint,
                Vpn,
            ] {
                let id = crate::hud::tag_id(k);
                assert!(!i.t(&id).starts_with("tag-"), "{lang:?}: no message {id}");
            }
        }
    }

    #[test]
    fn every_watcher_id_exists() {
        use bitfrost_core::watch::{Detector, FIELD_IDS, RULES, Severity, WORDS};
        let en: BTreeSet<String> = ids(Lang::En.source()).into_iter().collect();
        let mut want: Vec<String> = Detector::ALL
            .iter()
            .map(|d| format!("watch-det-{}", d.key()))
            .collect();
        for s in Severity::ALL {
            want.push(format!("watch-sev-{}", s.key()));
        }
        want.extend(RULES.iter().map(|r| format!("watch-rule-{r}")));
        want.extend(FIELD_IDS.iter().map(|f| format!("watch-field-{f}")));
        want.extend(WORDS.iter().map(|w| format!("w-{w}")));
        let missing: Vec<_> = want.iter().filter(|w| !en.contains(*w)).collect();
        assert!(missing.is_empty(), "missing in en.ftl: {missing:?}");
    }

    /// The demo timeline's phase labels (ids from the probe crate).
    #[test]
    fn demo_phases_are_translated() {
        for l in Lang::ALL {
            let set: BTreeSet<String> = ids(l.source()).into_iter().collect();
            for p in bitfrost_probe::home::Phase::ALL {
                assert!(set.contains(p.key()), "{l:?}: {}", p.key());
            }
        }
    }

    #[test]
    fn plurals_and_fallback() {
        let cs = I18n::new(Lang::Cs);
        assert_ne!(
            cs.ta("overlay-flows", &[("flows", 1u64.into())]),
            cs.ta("overlay-flows", &[("flows", 5u64.into())])
        );
        let en = I18n::new(Lang::En);
        assert_eq!(en.t("no-such-message"), "no-such-message");
        assert_eq!(Lang::parse("zh_CN"), Some(Lang::ZhCn));
        assert_eq!(Lang::Es.next(), Lang::En);
    }
}
