//! Owner of a server name (Topology map, Internet side grouped by owner):
//! a curated table of DNS / TLS SNI suffixes to the organization that runs
//! them. A name matches a suffix at a label boundary
//! (`r3---sn.googlevideo.com` ends with `googlevideo.com`); a name matching
//! no entry has no owner – the scene shows it as "unknown", never a guess.
//! The table lists only domains the organization itself operates (its own
//! CDN and API domains), not customers hosted on a shared CDN.

/// (suffix, organization), longest suffixes are tried first by [`owner`].
pub const SUFFIXES: &[(&str, &str)] = &[
    // Google / Alphabet
    ("google.com", "Google"),
    ("googleapis.com", "Google"),
    ("googlevideo.com", "Google"),
    ("gstatic.com", "Google"),
    ("googleusercontent.com", "Google"),
    ("googlesyndication.com", "Google"),
    ("googleadservices.com", "Google"),
    ("doubleclick.net", "Google"),
    ("google-analytics.com", "Google"),
    ("googletagmanager.com", "Google"),
    ("youtube.com", "Google"),
    ("ytimg.com", "Google"),
    ("ggpht.com", "Google"),
    ("android.com", "Google"),
    ("gvt1.com", "Google"),
    ("gvt2.com", "Google"),
    ("1e100.net", "Google"),
    ("withgoogle.com", "Google"),
    // Microsoft
    ("microsoft.com", "Microsoft"),
    ("microsoftonline.com", "Microsoft"),
    ("windows.com", "Microsoft"),
    ("windows.net", "Microsoft"),
    ("windowsupdate.com", "Microsoft"),
    ("office.com", "Microsoft"),
    ("office.net", "Microsoft"),
    ("office365.com", "Microsoft"),
    ("live.com", "Microsoft"),
    ("live.net", "Microsoft"),
    ("outlook.com", "Microsoft"),
    ("bing.com", "Microsoft"),
    ("msn.com", "Microsoft"),
    ("skype.com", "Microsoft"),
    ("azure.com", "Microsoft"),
    ("azureedge.net", "Microsoft"),
    ("msedge.net", "Microsoft"),
    ("sharepoint.com", "Microsoft"),
    ("xboxlive.com", "Microsoft"),
    ("teams.microsoft.com", "Microsoft"),
    ("github.com", "Microsoft (GitHub)"),
    ("githubusercontent.com", "Microsoft (GitHub)"),
    ("linkedin.com", "Microsoft (LinkedIn)"),
    ("licdn.com", "Microsoft (LinkedIn)"),
    // Apple
    ("apple.com", "Apple"),
    ("icloud.com", "Apple"),
    ("icloud-content.com", "Apple"),
    ("mzstatic.com", "Apple"),
    ("apple-dns.net", "Apple"),
    ("cdn-apple.com", "Apple"),
    ("aaplimg.com", "Apple"),
    ("itunes.com", "Apple"),
    // Amazon
    ("amazon.com", "Amazon"),
    ("amazonaws.com", "Amazon (AWS)"),
    ("cloudfront.net", "Amazon (AWS)"),
    ("awsstatic.com", "Amazon (AWS)"),
    ("media-amazon.com", "Amazon"),
    ("ssl-images-amazon.com", "Amazon"),
    ("amazonvideo.com", "Amazon"),
    ("primevideo.com", "Amazon"),
    ("alexa.com", "Amazon"),
    // Meta
    ("facebook.com", "Meta"),
    ("facebook.net", "Meta"),
    ("fbcdn.net", "Meta"),
    ("fbsbx.com", "Meta"),
    ("instagram.com", "Meta"),
    ("cdninstagram.com", "Meta"),
    ("whatsapp.com", "Meta"),
    ("whatsapp.net", "Meta"),
    ("messenger.com", "Meta"),
    // Others with their own infrastructure
    ("netflix.com", "Netflix"),
    ("nflxvideo.net", "Netflix"),
    ("nflximg.net", "Netflix"),
    ("nflxso.net", "Netflix"),
    ("spotify.com", "Spotify"),
    ("scdn.co", "Spotify"),
    ("spotifycdn.com", "Spotify"),
    ("cloudflare.com", "Cloudflare"),
    ("cloudflare-dns.com", "Cloudflare"),
    ("one.one.one.one", "Cloudflare"),
    ("akamai.net", "Akamai"),
    ("akamaiedge.net", "Akamai"),
    ("akamaihd.net", "Akamai"),
    ("akamaized.net", "Akamai"),
    ("edgekey.net", "Akamai"),
    ("edgesuite.net", "Akamai"),
    ("fastly.net", "Fastly"),
    ("fastlylb.net", "Fastly"),
    ("mozilla.org", "Mozilla"),
    ("mozilla.com", "Mozilla"),
    ("mozilla.net", "Mozilla"),
    ("firefox.com", "Mozilla"),
    ("x.com", "X"),
    ("twitter.com", "X"),
    ("twimg.com", "X"),
    ("tiktok.com", "ByteDance"),
    ("tiktokcdn.com", "ByteDance"),
    ("byteoversea.com", "ByteDance"),
    ("zoom.us", "Zoom"),
    ("dropbox.com", "Dropbox"),
    ("dropboxapi.com", "Dropbox"),
    ("steampowered.com", "Valve"),
    ("steamcontent.com", "Valve"),
    ("steamstatic.com", "Valve"),
    ("discord.com", "Discord"),
    ("discord.gg", "Discord"),
    ("discordapp.com", "Discord"),
    ("discordapp.net", "Discord"),
    ("signal.org", "Signal"),
    ("telegram.org", "Telegram"),
    ("wikipedia.org", "Wikimedia"),
    ("wikimedia.org", "Wikimedia"),
    ("debian.org", "Debian"),
    ("ubuntu.com", "Canonical"),
    ("canonical.com", "Canonical"),
    ("snapcraft.io", "Canonical"),
    ("fedoraproject.org", "Fedora"),
    ("archlinux.org", "Arch Linux"),
    ("rust-lang.org", "Rust"),
    ("crates.io", "Rust"),
    ("pypi.org", "PSF"),
    ("pythonhosted.org", "PSF"),
    ("npmjs.org", "npm"),
    ("npmjs.com", "npm"),
    ("docker.io", "Docker"),
    ("docker.com", "Docker"),
    ("letsencrypt.org", "Let's Encrypt"),
    ("digicert.com", "DigiCert"),
    ("sectigo.com", "Sectigo"),
    ("ntp.org", "NTP Pool"),
    ("seznam.cz", "Seznam.cz"),
    ("szn.cz", "Seznam.cz"),
    ("o2.cz", "O2 Czech Republic"),
    ("tmobile.cz", "T-Mobile Czech Republic"),
    ("t-mobile.cz", "T-Mobile Czech Republic"),
    ("vodafone.cz", "Vodafone Czech Republic"),
    ("cesnet.cz", "CESNET"),
    ("nic.cz", "CZ.NIC"),
];

fn label_suffix(name: &str, suffix: &str) -> bool {
    name == suffix
        || (name.len() > suffix.len()
            && name.ends_with(suffix)
            && name.as_bytes()[name.len() - suffix.len() - 1] == b'.')
}

/// The organization running a server name (case-insensitive, trailing dot
/// ignored), the longest matching suffix wins.
pub fn owner(name: &str) -> Option<&'static str> {
    let n = name.trim_end_matches('.').to_ascii_lowercase();
    SUFFIXES
        .iter()
        .filter(|(s, _)| label_suffix(&n, s))
        .max_by_key(|(s, _)| s.len())
        .map(|(_, o)| *o)
}

/// The top-level domain of a name with a leading dot (".cz"), None for a
/// name without a dot or an address literal.
pub fn tld(name: &str) -> Option<String> {
    let n = name.trim_end_matches('.').to_ascii_lowercase();
    let (_, t) = n.rsplit_once('.')?;
    if t.is_empty() || t.chars().all(|c| c.is_ascii_digit()) || n.contains(':') {
        return None;
    }
    Some(format!(".{t}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn owners_and_tlds() {
        assert_eq!(owner("r3---sn-abc.googlevideo.com"), Some("Google"));
        assert_eq!(owner("WWW.YouTube.com."), Some("Google"));
        assert_eq!(owner("api.github.com"), Some("Microsoft (GitHub)"));
        assert_eq!(owner("teams.microsoft.com"), Some("Microsoft"));
        // Label boundary: not a suffix of another name.
        assert_eq!(owner("notgoogle.com"), None);
        assert_eq!(owner("photos.picshare.example"), None);
        assert_eq!(tld("www.seznam.cz"), Some(".cz".into()));
        assert_eq!(tld("eu.example.EU."), Some(".eu".into()));
        assert_eq!(tld("localhost"), None);
        assert_eq!(tld("192.0.2.1"), None);
        // Every entry is lower case, has a dot and appears once.
        let mut seen = std::collections::HashSet::new();
        for (s, o) in SUFFIXES {
            assert!(s.contains('.') && *s == s.to_ascii_lowercase(), "{s}");
            assert!(!o.is_empty());
            assert!(seen.insert(*s), "duplicate {s}");
        }
    }
}
