//! `bitfrost watch` on the committed captures: the real program, its
//! JSON lines and text, its log at the most talkative level and the files
//! it writes.

use std::path::{Path, PathBuf};
use std::process::Command;

use bitfrost_core::watchgen;
use bitfrost_probe::fixtures;

const USER: &str = "uHg4TtR8nYcP5";
const PASS: &str = "qXz7VbK9wJfM2";

struct Tmp(PathBuf);
impl Tmp {
    fn new(name: &str) -> Tmp {
        let d = std::env::temp_dir().join(format!("bitfrost-{name}-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        Tmp(d)
    }
}
impl Drop for Tmp {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn capture(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../tests/pcap")
        .join(name)
}

/// (stdout, stderr) of `bitfrost watch --replay`; `home` gets every file.
fn watch(home: &Path, pcap: &Path, json: bool) -> (String, String) {
    let mut c = Command::new(env!("CARGO_BIN_EXE_bitfrost"));
    c.args(["watch", "--lang", "en", "--replay"])
        .arg(pcap)
        .env("RUST_LOG", "trace")
        .env("HOME", home)
        .env("APPDATA", home)
        .env("LOCALAPPDATA", home)
        .env("XDG_CONFIG_HOME", home.join("config"))
        .env("XDG_STATE_HOME", home.join("state"));
    if json {
        c.arg("--json");
    }
    let o = c.output().unwrap();
    let (out, err) = (
        String::from_utf8(o.stdout).unwrap(),
        String::from_utf8_lossy(&o.stderr).into_owned(),
    );
    assert!(o.status.success(), "{err}");
    (out, err)
}

/// New alerts of a detector, as their JSON lines.
fn alerts<'a>(json: &'a str, det: &str) -> Vec<&'a str> {
    json.lines()
        .filter(|l| {
            l.starts_with("{\"type\":\"anomaly\"") && l.contains(&format!("\"detector\":\"{det}\""))
        })
        .collect()
}

#[test]
fn json_on_the_fixtures() {
    let home = Tmp::new("watch-json");
    let (logins, _) = watch(&home.0, &capture("cleartext-logins.pcap"), true);
    let want = watchgen::logins(fixtures::LOGIN_USER, fixtures::LOGIN_PASS)
        .iter()
        .filter(|c| c.want.is_some())
        .count();
    let got = alerts(&logins, "cleartext-login");
    assert_eq!(got.len(), want, "{logins}");
    for l in &got {
        assert!(l.contains("password sent unencrypted"), "{l}");
        assert!(l.contains("\"evidence\":{\"protocol\":"), "{l}");
    }
    assert!(alerts(&logins, "dns-tunnel").is_empty());
    // The first case logs in three times: one alert, and the counter, also
    // when the capture ends right after them.
    let of_first = |l: &&str| l.contains("\"id\":1,");
    let last = logins.lines().rfind(of_first).unwrap();
    assert!(last.contains("\"occurrences\":3"), "{last}");

    let (tunnels, _) = watch(&home.0, &capture("dns-tunnel.pcap"), true);
    let want = watchgen::dns().iter().filter(|c| c.want.is_some()).count();
    let got = alerts(&tunnels, "dns-tunnel");
    assert_eq!(got.len(), want, "{tunnels}");
    for l in &got {
        assert!(l.contains("looks like a DNS tunnel"), "{l}");
        assert!(!l.contains("is a DNS tunnel"), "{l}");
    }
    assert!(alerts(&tunnels, "cleartext-login").is_empty());

    let (quiet, _) = watch(&home.0, &capture("dns-lookalikes.pcap"), true);
    assert!(alerts(&quiet, "dns-tunnel").is_empty(), "{quiet}");
    assert!(alerts(&quiet, "cleartext-login").is_empty(), "{quiet}");
}

fn files(dir: &Path, out: &mut Vec<PathBuf>) {
    for e in std::fs::read_dir(dir).unwrap() {
        let p = e.unwrap().path();
        if p.is_dir() {
            files(&p, out);
        } else {
            out.push(p);
        }
    }
}

/// The hard privacy rule on the whole program (see
/// `crates/bitfrost-probe/tests/login_marker.rs`).
#[test]
fn no_piece_of_a_login_in_output_log_or_files() {
    let home = Tmp::new("watch-marker");
    let pcap = home.0.join("marker.pcap");
    std::fs::write(
        &pcap,
        fixtures::pcap_bytes(&fixtures::cleartext_logins(USER, PASS)),
    )
    .unwrap();
    let traces = watchgen::traces(USER, PASS);
    assert!(watchgen::find_trace(&std::fs::read(&pcap).unwrap(), &traces).is_some());
    for json in [true, false] {
        let (out, err) = watch(&home.0, &pcap, json);
        assert!(out.contains("password sent unencrypted"), "{out}");
        for (what, text) in [("output", &out), ("log", &err)] {
            if let Some(t) = watchgen::find_trace(text.as_bytes(), &traces) {
                panic!(
                    "{:?} in the {what} (json: {json})",
                    String::from_utf8_lossy(t)
                );
            }
        }
    }
    let mut written = Vec::new();
    files(&home.0, &mut written);
    for f in written.iter().filter(|f| **f != pcap) {
        let b = std::fs::read(f).unwrap();
        assert!(watchgen::find_trace(&b, &traces).is_none(), "{f:?}");
    }
}
