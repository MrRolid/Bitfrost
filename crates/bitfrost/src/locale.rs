//! The UI language from the operating system, used when neither `--lang`,
//! the config nor Settings chose one: `LC_ALL`, `LC_MESSAGES`, `LANG` on
//! Unix (the first one set wins, as for gettext), the user's UI language on
//! Windows. A language Bitfrost does not have gives English.

use bitfrost_view::i18n::Lang;

/// The language of a POSIX locale name ("cs_CZ.UTF-8", "de_AT@euro",
/// "zh_CN.GB2312"); None for "C", "POSIX" and languages without a
/// translation. Chinese is Simplified only for China and Singapore (or an
/// explicit Hans script): Taiwan and Hong Kong use Traditional characters.
#[cfg_attr(windows, allow(dead_code))]
pub fn from_posix(value: &str) -> Option<Lang> {
    let name = value.split(['.', '@']).next()?.trim();
    let mut parts = name.split(['_', '-']);
    let lang = parts.next()?.to_ascii_lowercase();
    let region = parts.next().map(str::to_ascii_lowercase);
    match lang.as_str() {
        "en" => Some(Lang::En),
        "cs" => Some(Lang::Cs),
        "ja" => Some(Lang::Ja),
        "de" => Some(Lang::De),
        "es" => Some(Lang::Es),
        "zh" => match region.as_deref() {
            None | Some("cn" | "sg" | "hans") => Some(Lang::ZhCn),
            _ => None,
        },
        _ => None,
    }
}

/// The language of the Unix environment `get` reads: the first of
/// `LC_ALL`, `LC_MESSAGES`, `LANG` that is set and not empty decides
/// (Some(En) when it names a language without a translation, None when
/// none is set).
#[cfg_attr(windows, allow(dead_code))]
pub fn from_env(get: impl Fn(&str) -> Option<String>) -> Option<Lang> {
    let v = ["LC_ALL", "LC_MESSAGES", "LANG"]
        .into_iter()
        .filter_map(&get)
        .find(|v| !v.trim().is_empty())?;
    Some(from_posix(&v).unwrap_or(Lang::En))
}

/// The language of a Windows LANGID (`GetUserDefaultUILanguage`): the
/// primary language in the low 10 bits, the sublanguage above them.
#[cfg_attr(not(windows), allow(dead_code))]
pub fn from_langid(id: u16) -> Lang {
    let (primary, sub) = (id & 0x3ff, id >> 10);
    match primary {
        0x05 => Lang::Cs,
        0x07 => Lang::De,
        0x0a => Lang::Es,
        0x11 => Lang::Ja,
        // Simplified: PRC (2) and Singapore (4).
        0x04 if matches!(sub, 2 | 4) => Lang::ZhCn,
        _ => Lang::En,
    }
}

/// The system's UI language (English when it has no translation).
pub fn system() -> Lang {
    #[cfg(windows)]
    {
        // SAFETY: no arguments; returns the user's UI language id.
        let id = unsafe { windows_sys::Win32::Globalization::GetUserDefaultUILanguage() };
        from_langid(id)
    }
    #[cfg(not(windows))]
    {
        from_env(|k| std::env::var(k).ok()).unwrap_or(Lang::En)
    }
}

/// Local time of day in minutes after midnight (kiosk quiet hours); None
/// when the system cannot say.
pub fn local_minutes() -> Option<u16> {
    #[cfg(windows)]
    {
        // SAFETY: fills the given SYSTEMTIME with the local time.
        let t = unsafe {
            let mut t = std::mem::zeroed::<windows_sys::Win32::Foundation::SYSTEMTIME>();
            windows_sys::Win32::System::SystemInformation::GetLocalTime(&mut t);
            t
        };
        (t.wHour < 24 && t.wMinute < 60).then_some(t.wHour * 60 + t.wMinute)
    }
    #[cfg(unix)]
    {
        // SAFETY: time() with a null pointer only returns the time;
        // localtime_r fills the given struct and returns null on failure.
        unsafe {
            let now = libc::time(std::ptr::null_mut());
            let mut tm = std::mem::zeroed::<libc::tm>();
            if libc::localtime_r(&now, &mut tm).is_null() {
                return None;
            }
            let (h, m) = (tm.tm_hour, tm.tm_min);
            ((0..24).contains(&h) && (0..60).contains(&m)).then_some((h * 60 + m) as u16)
        }
    }
    #[cfg(not(any(windows, unix)))]
    {
        None
    }
}

/// `--lang`, else the config / Settings, else the system: the language
/// and whether it was chosen (only a chosen one is saved by Settings).
pub fn resolve(flag: Option<Lang>, config: Option<Lang>) -> (Lang, bool) {
    match flag.or(config) {
        Some(l) => (l, true),
        None => (system(), false),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn env(vars: &[(&str, &str)]) -> Option<Lang> {
        let vars: Vec<(String, String)> = vars
            .iter()
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .collect();
        from_env(move |k| vars.iter().find(|(n, _)| n == k).map(|(_, v)| v.clone()))
    }

    #[test]
    fn posix_locale_names() {
        for (v, want) in [
            ("cs_CZ.UTF-8", Some(Lang::Cs)),
            ("de_AT@euro", Some(Lang::De)),
            ("de_DE.ISO-8859-15@euro", Some(Lang::De)),
            ("es_MX.utf8", Some(Lang::Es)),
            ("ja_JP.eucJP", Some(Lang::Ja)),
            ("en_GB.UTF-8", Some(Lang::En)),
            ("zh_CN.GB2312", Some(Lang::ZhCn)),
            ("zh_SG.UTF-8", Some(Lang::ZhCn)),
            ("zh", Some(Lang::ZhCn)),
            ("zh_TW.UTF-8", None),
            ("zh_HK.UTF-8", None),
            ("fr_FR.UTF-8", None),
            ("C", None),
            ("C.UTF-8", None),
            ("POSIX", None),
            ("", None),
        ] {
            assert_eq!(from_posix(v), want, "{v}");
        }
    }

    #[test]
    fn environment_precedence_and_fallback() {
        assert_eq!(env(&[]), None);
        assert_eq!(env(&[("LANG", "cs_CZ.UTF-8")]), Some(Lang::Cs));
        // LC_ALL over LC_MESSAGES over LANG; empty ones do not count.
        assert_eq!(
            env(&[
                ("LANG", "cs_CZ.UTF-8"),
                ("LC_MESSAGES", "ja_JP.UTF-8"),
                ("LC_ALL", "de_DE.UTF-8")
            ]),
            Some(Lang::De)
        );
        assert_eq!(
            env(&[("LANG", "cs_CZ.UTF-8"), ("LC_MESSAGES", "es_ES.UTF-8")]),
            Some(Lang::Es)
        );
        assert_eq!(
            env(&[("LANG", "zh_CN.UTF-8"), ("LC_ALL", "")]),
            Some(Lang::ZhCn)
        );
        // A language without a translation (or "C") is English, not the
        // next variable.
        assert_eq!(
            env(&[("LANG", "cs_CZ.UTF-8"), ("LC_ALL", "fr_FR.UTF-8")]),
            Some(Lang::En)
        );
        assert_eq!(env(&[("LANG", "C.UTF-8")]), Some(Lang::En));
    }

    #[test]
    fn windows_language_ids() {
        assert_eq!(from_langid(0x0405), Lang::Cs);
        assert_eq!(from_langid(0x0407), Lang::De);
        assert_eq!(from_langid(0x0c07), Lang::De); // Austria
        assert_eq!(from_langid(0x0c0a), Lang::Es);
        assert_eq!(from_langid(0x080a), Lang::Es); // Mexico
        assert_eq!(from_langid(0x0411), Lang::Ja);
        assert_eq!(from_langid(0x0804), Lang::ZhCn);
        assert_eq!(from_langid(0x1004), Lang::ZhCn); // Singapore
        assert_eq!(from_langid(0x0404), Lang::En); // Taiwan: Traditional
        assert_eq!(from_langid(0x0409), Lang::En);
        assert_eq!(from_langid(0x040c), Lang::En); // French
    }

    #[test]
    fn a_chosen_language_wins_over_the_system() {
        assert_eq!(resolve(Some(Lang::Ja), Some(Lang::Cs)), (Lang::Ja, true));
        assert_eq!(resolve(None, Some(Lang::Cs)), (Lang::Cs, true));
        let (_, chosen) = resolve(None, None);
        assert!(!chosen);
    }
}
