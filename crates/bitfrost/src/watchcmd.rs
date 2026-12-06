//! `bitfrost watch`: the Watcher without a window (SPEC 2.7). Anomalies
//! with their evidence go to stdout as they happen (text or one JSON object
//! per line), a summary per detector every few minutes and on exit.

use std::collections::BTreeMap;
use std::io::Write;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use anyhow::Result;
use bitfrost_core::StrKind;
use bitfrost_core::markup;
use bitfrost_core::watch::{self, Detector, NoteView, Severity, WatchConfig};
use bitfrost_probe::Feed;
use bitfrost_view::ui::Ui;

static STOP: AtomicBool = AtomicBool::new(false);

#[cfg(unix)]
extern "C" fn on_signal(_: libc::c_int) {
    STOP.store(true, Ordering::Relaxed);
}

fn install_signals() {
    #[cfg(unix)]
    // SAFETY: the handler only stores to an atomic (async-signal-safe).
    unsafe {
        let h = on_signal as extern "C" fn(libc::c_int) as libc::sighandler_t;
        libc::signal(libc::SIGINT, h);
        libc::signal(libc::SIGTERM, h);
    }
}

pub struct Options {
    pub json: bool,
    pub summary_every: Duration,
    /// The detectors' settings (to list the switched-off ones).
    pub watch: WatchConfig,
}

/// Per incident: the latest note's counters.
#[derive(Clone, Copy)]
struct Seen {
    det: Detector,
    occurrences: u32,
    packets: u64,
}

pub fn run(mut feed: Feed, ui: &Ui, o: &Options) -> Result<()> {
    install_signals();
    let started = Instant::now();
    let mut next_summary = started + o.summary_every;
    let mut incidents: BTreeMap<u32, Seen> = BTreeMap::new();
    let out = std::io::stdout();
    loop {
        let done = feed.finished();
        feed.drain_events(usize::MAX, |_| {});
        while feed.pop_flow().is_some() || feed.pop_payload().is_some() || feed.pop_dns().is_some()
        {
        }
        while let Some(s) = feed.pop_string() {
            if s.kind != StrKind::Anomaly {
                continue;
            }
            let Some(n) = watch::decode(&s.text) else {
                continue;
            };
            incidents.insert(
                n.id,
                Seen {
                    det: n.det,
                    occurrences: n.occurrences,
                    packets: n.packets,
                },
            );
            let mut w = out.lock();
            let line = if o.json {
                Some(json_note(&n, ui))
            } else if n.new {
                Some(text_note(&n, ui))
            } else {
                None
            };
            if let Some(l) = line
                && writeln!(w, "{l}").and_then(|_| w.flush()).is_err()
            {
                return Ok(()); // stdout closed (a pipe ended)
            }
        }
        let now = Instant::now();
        let stop = STOP.load(Ordering::Relaxed) || done;
        if stop || now >= next_summary {
            let text = summary(&incidents, &o.watch, now - started, ui, o.json);
            let mut w = out.lock();
            if writeln!(w, "{text}").and_then(|_| w.flush()).is_err() {
                return Ok(());
            }
            next_summary = now + o.summary_every;
        }
        if stop {
            return Ok(());
        }
        std::thread::sleep(Duration::from_millis(50));
    }
}

/// Capture timestamps are Unix time (live, pcap); the synthetic demo counts
/// from zero.
fn time(ns: u64) -> String {
    const Y2000: u64 = 946_684_800_000_000_000;
    if ns < Y2000 {
        return format!("t+{:.1}s", ns as f64 * 1e-9);
    }
    utc(ns)
}

/// `2026-12-04T10:31:07.250Z`.
fn utc(ns: u64) -> String {
    let secs = ns / 1_000_000_000;
    let ms = (ns / 1_000_000) % 1000;
    let days = (secs / 86_400) as i64;
    let rem = secs % 86_400;
    // Civil date from days since 1970-01-01 (H. Hinnant's algorithm).
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + i64::from(m <= 2);
    format!(
        "{y:04}-{m:02}-{d:02}T{:02}:{:02}:{:02}.{ms:03}Z",
        rem / 3600,
        (rem / 60) % 60,
        rem % 60
    )
}

fn sev_word(s: Severity) -> &'static str {
    match s {
        Severity::Info => "INFO ",
        Severity::Notice => "NOTE ",
        Severity::Warn => "WARN ",
        Severity::Alert => "ALERT",
    }
}

fn text_note(n: &NoteView<'_>, ui: &Ui) -> String {
    let mut s = format!(
        "{}  {} {}  {}\n",
        time(n.first_ns),
        bitfrost_view::hud::severity_mark(n.sev),
        sev_word(n.sev),
        markup::display(&ui.render(n.summary)).trim()
    );
    for (k, v) in [
        ("card-detector", ui.t(&format!("watch-det-{}", n.det.key()))),
        ("card-rule", ui.t(&format!("watch-rule-{}", n.rule))),
    ] {
        s.push_str(&format!("    {}: {v}\n", ui.t(k)));
    }
    for (k, v) in &n.fields {
        s.push_str(&format!(
            "    {}: {}\n",
            ui.t(&format!("watch-field-{k}")),
            ui.render(v)
        ));
    }
    s.push_str(&format!(
        "    {}: {}, {} {} – {}  [#{}]",
        ui.t("card-anomaly-packets"),
        n.packets,
        ui.t("card-seen"),
        time(n.first_ns),
        time(n.last_ns),
        n.id
    ));
    s
}

fn esc(s: &str) -> String {
    let mut o = String::with_capacity(s.len() + 2);
    o.push('"');
    for c in s.chars() {
        match c {
            '"' => o.push_str("\\\""),
            '\\' => o.push_str("\\\\"),
            '\n' => o.push_str("\\n"),
            c if (c as u32) < 0x20 => o.push_str(&format!("\\u{:04x}", c as u32)),
            c => o.push(c),
        }
    }
    o.push('"');
    o
}

fn json_note(n: &NoteView<'_>, ui: &Ui) -> String {
    let fields: Vec<String> = n
        .fields
        .iter()
        .map(|(k, v)| format!("{}:{}", esc(k), esc(&ui.render(v))))
        .collect();
    format!(
        "{{\"type\":{},\"id\":{},\"detector\":{},\"severity\":{},\"rule\":{},\"rule_text\":{},\
         \"summary\":{},\"first\":{},\"last\":{},\"first_ns\":{},\"last_ns\":{},\
         \"packets\":{},\"occurrences\":{},\"evidence\":{{{}}}}}",
        esc(if n.new { "anomaly" } else { "update" }),
        n.id,
        esc(n.det.key()),
        esc(n.sev.key()),
        esc(n.rule),
        esc(&ui.t(&format!("watch-rule-{}", n.rule))),
        esc(markup::display(&ui.render(n.summary)).trim()),
        esc(&time(n.first_ns)),
        esc(&time(n.last_ns)),
        n.first_ns,
        n.last_ns,
        n.packets,
        n.occurrences,
        fields.join(",")
    )
}

fn summary(
    seen: &BTreeMap<u32, Seen>,
    cfg: &WatchConfig,
    elapsed: Duration,
    ui: &Ui,
    json: bool,
) -> String {
    let mut rows = Vec::new();
    for d in Detector::ALL.iter().filter(|d| d.enabled()) {
        let (mut inc, mut occ, mut pk) = (0u64, 0u64, 0u64);
        for s in seen.values().filter(|s| s.det == *d) {
            inc += 1;
            occ += u64::from(s.occurrences);
            pk += s.packets;
        }
        let off = cfg.disabled.contains(d) || (*d == Detector::Return && !cfg.ret.enabled);
        rows.push((*d, off, inc, occ, pk));
    }
    let secs = elapsed.as_secs();
    if json {
        let det: Vec<String> = rows
            .iter()
            .map(|(d, off, inc, occ, pk)| {
                format!(
                    "{}:{{\"enabled\":{},\"incidents\":{inc},\"occurrences\":{occ},\"packets\":{pk}}}",
                    esc(d.key()),
                    !off
                )
            })
            .collect();
        return format!(
            "{{\"type\":\"summary\",\"elapsed_s\":{secs},\"detectors\":{{{}}}}}",
            det.join(",")
        );
    }
    let mut s = format!(
        "-- summary after {}h{:02}m{:02}s --\n",
        secs / 3600,
        (secs / 60) % 60,
        secs % 60
    );
    let w = rows
        .iter()
        .map(|r| ui.t(&format!("watch-det-{}", r.0.key())).chars().count())
        .max()
        .unwrap_or(10);
    for (d, off, inc, occ, pk) in &rows {
        let name = ui.t(&format!("watch-det-{}", d.key()));
        let pad = w.saturating_sub(name.chars().count());
        if *off {
            s.push_str(&format!("  {name}{}  off\n", " ".repeat(pad)));
        } else {
            s.push_str(&format!(
                "  {name}{}  {inc} incidents, {occ} occurrences, {pk} packets\n",
                " ".repeat(pad)
            ));
        }
    }
    s.pop();
    s
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn utc_dates() {
        assert_eq!(utc(0), "1970-01-01T00:00:00.000Z");
        assert_eq!(utc(1_796_380_267_250_000_000), "2026-12-04T10:31:07.250Z");
        assert_eq!(utc(951_782_400_000_000_000), "2000-02-29T00:00:00.000Z");
        assert_eq!(time(1_500_000_000), "t+1.5s");
    }

    #[test]
    fn json_escapes() {
        assert_eq!(esc("a\"b\\c\nd\u{1}"), "\"a\\\"b\\\\c\\nd\\u0001\"");
    }
}
