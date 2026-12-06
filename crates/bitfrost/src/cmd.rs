//! Non-graphical subcommands and the capture setup for `run`.

use std::path::Path;
use std::time::Instant;

use anyhow::{Context, Result, bail};
use bitfrost_probe::Feed;
use bitfrost_probe::{bench as pbench, fixtures};

pub fn check_speed(s: f64) -> Result<f64> {
    if !(s.is_finite() && (0.01..=1000.0).contains(&s)) {
        bail!("--speed must be between 0.01 and 1000 (got {s})");
    }
    Ok(s)
}

#[cfg(target_os = "linux")]
fn running_as_root() -> bool {
    // SAFETY: trivial syscall without arguments.
    unsafe { libc::geteuid() == 0 }
}

#[cfg(target_os = "linux")]
pub fn start_capture(
    ifaces: &[String],
    snaplen: u32,
    promisc: bool,
    watch: bitfrost_core::watch::WatchConfig,
) -> Result<Feed> {
    use bitfrost_probe::{afpacket, sysinfo};
    if running_as_root() {
        bail!(
            "bitfrost must not run as root (SPEC 7: the GUI never runs as root).\n\
             Run it as a regular user and grant the binary the capabilities once:\n\n    {}\n",
            afpacket::setcap_command()
        );
    }
    let ifaces: Vec<String> = if ifaces.is_empty() {
        match sysinfo::default_route_iface() {
            Some(i) => {
                log::info!("no interface given, using {i} (default route)");
                vec![i]
            }
            None => bail!(
                "no --iface given and no interface with a default route found; see `bitfrost list`"
            ),
        }
    } else {
        ifaces.to_vec()
    };
    // Known devices persist across live runs (never demo or replay).
    let state_dir = if watch.remember_devices {
        let d = bitfrost_probe::known::default_state_dir();
        match &d {
            Some(d) => log::info!("known devices: {}", d.display()),
            None => log::warn!("no HOME: known devices are not remembered"),
        }
        d
    } else {
        None
    };
    afpacket::spawn_capture(&afpacket::CaptureOptions {
        ifaces,
        snaplen,
        promisc,
        watch,
        state_dir,
    })
}

#[cfg(not(target_os = "linux"))]
pub fn start_capture(
    _ifaces: &[String],
    _snaplen: u32,
    _promisc: bool,
    _watch: bitfrost_core::watch::WatchConfig,
) -> Result<Feed> {
    bail!("live capture is Linux-only for now (Windows/Npcap comes in M8); use `bitfrost replay`")
}

/// Prints a friendly explanation for known errors. Returns false when the
/// generic error message should be printed instead.
pub fn explain_error(e: &anyhow::Error) -> bool {
    #[cfg(target_os = "linux")]
    if let Some(np) = e.downcast_ref::<bitfrost_probe::afpacket::NoPermission>() {
        let cmd = bitfrost_probe::afpacket::setcap_command();
        eprintln!(
            "error: missing permission to capture packets on interface {} ({}).\n\n\
             Bitfrost does not run as root. Grant the binary the capabilities once:\n\n    \
             {cmd}\n\n\
             and then run it normally without sudo, e.g.:\n\n    \
             bitfrost run --iface {}\n\n\
             Note: setcap must be repeated after every new build or download of the binary\n\
             and does not work on filesystems mounted with nosuid (move the binary e.g. to ~/.local/bin).",
            np.iface, np.what, np.iface
        );
        return true;
    }
    let _ = e;
    false
}

pub fn bench(file: &Path, passes: u32) -> Result<()> {
    let t = Instant::now();
    let l = pbench::load(file)?;
    let load_s = t.elapsed().as_secs_f64();
    println!(
        "bench: {} – {} packets, {:.1} MB of captured data (loaded in {:.2} s)",
        file.display(),
        l.recs.len(),
        l.data.len() as f64 / 1e6,
        load_s
    );
    let r = pbench::run(&l, passes);
    println!(
        "flows {}   parser errors {}   entropy samples {}",
        r.flows, r.parse_errors, r.entropy_samples
    );
    println!();
    println!("classifier (parse + flow + L7 signatures + entropy + Event), 1 core:");
    println!(
        "  throughput    {:>12.0} pps  ({:.1} ns/packet mean, best of {} passes)",
        r.pps, r.mean_ns, r.passes
    );
    println!(
        "  per packet    median {:.0} ns   p90 {:.0} ns   p99 {:.0} ns   p99.9 {:.0} ns   max {:.0} ns",
        r.median_ns, r.p90_ns, r.p99_ns, r.p999_ns, r.max_ns
    );
    println!(
        "                (measured per packet, clock overhead of {:.0} ns subtracted)",
        r.timer_overhead_ns
    );
    println!("  parse L2-L4 only  {:.1} ns/packet", r.parse_only_ns);
    println!();
    println!(
        "SPEC 6 targets: median < 150 ns {}, >= 1 Mpps {}",
        ok(r.median_ns < 150.0),
        ok(r.pps >= 1e6)
    );
    println!();
    println!("classes:");
    let total: u64 = r.classes.iter().map(|c| c.1).sum();
    for (vc, n) in &r.classes {
        println!(
            "  {:<12} {:>9}  {:>5.1} %",
            vc.label(),
            n,
            *n as f64 * 100.0 / total.max(1) as f64
        );
    }
    Ok(())
}

fn ok(b: bool) -> &'static str {
    if b { "MET" } else { "NOT MET" }
}

pub fn gen_pcap(out: &Path, seconds: f64, rate: f64, seed: u64) -> Result<()> {
    if !(seconds.is_finite() && seconds > 0.0 && seconds <= 3600.0) {
        bail!("--seconds must be 0–3600");
    }
    if !(rate.is_finite() && rate > 0.0 && rate <= 1000.0) {
        bail!("--rate must be 0–1000");
    }
    let frames = fixtures::office(seed, seconds, rate);
    fixtures::write_pcap(out, &frames)?;
    let size = std::fs::metadata(out).map(|m| m.len()).unwrap_or(0);
    println!(
        "{}: {} packets, {:.1} s, {:.1} MB (synthetic data, snaplen {})",
        out.display(),
        frames.len(),
        seconds,
        size as f64 / 1e6,
        fixtures::SNAPLEN
    );
    Ok(())
}

#[cfg(target_os = "linux")]
pub fn list() -> Result<()> {
    use bitfrost_probe::sysinfo;
    let def = sysinfo::default_route_iface();
    println!("Network interfaces:");
    println!(
        "  {:<16} {:<20} {:<6} {:<18} {:>9}  addresses",
        "name", "type", "state", "MAC", "speed"
    );
    for i in sysinfo::interfaces() {
        let state = match (i.up, i.carrier) {
            (false, _) => "down",
            (true, Some(false)) => "nolink",
            _ => "up",
        };
        let speed = i
            .speed_mbps
            .map(|s| format!("{s} Mb/s"))
            .unwrap_or_else(|| "-".into());
        let addrs: Vec<String> = i.addrs.iter().map(|a| a.to_string()).collect();
        let mark = if def.as_deref() == Some(i.name.as_str()) {
            " *default route"
        } else {
            ""
        };
        println!(
            "  {:<16} {:<20} {:<6} {:<18} {:>9}  {}{}",
            i.name,
            i.kind_label(),
            state,
            i.mac.as_deref().unwrap_or("-"),
            speed,
            addrs.join(" "),
            mark
        );
    }
    println!();
    println!("Disks:");
    let disks = sysinfo::block_devices();
    if disks.is_empty() {
        println!("  (none)");
    }
    for d in disks {
        let kind = if d.name.starts_with("loop") {
            "loop"
        } else if d.rotational {
            "HDD"
        } else {
            "SSD/NVMe"
        };
        println!(
            "  {:<16} {:>10}  {:<9}{}{}",
            d.name,
            sysinfo::human_bytes(d.size_bytes),
            kind,
            if d.removable { " removable" } else { "" },
            d.model.map(|m| format!("  {m}")).unwrap_or_default()
        );
    }
    println!("  (disk monitoring comes in M4)");
    println!();
    println!("WiFi adapters:");
    let phys = sysinfo::wifi_phys();
    if phys.is_empty() {
        println!("  (none)");
    } else {
        println!(
            "  {}  (monitor mode support will be detected via nl80211 in M6)",
            phys.join(", ")
        );
    }
    println!();
    let raw = sysinfo::has_cap(sysinfo::CAP_NET_RAW);
    if raw {
        println!("Permissions: CAP_NET_RAW is available, `bitfrost run --iface <name>` will work.");
    } else {
        println!("Permissions: CAP_NET_RAW is missing. For `bitfrost run`, run once:");
        println!("    {}", bitfrost_probe::afpacket::setcap_command());
    }
    Ok(())
}

#[cfg(not(target_os = "linux"))]
pub fn list() -> Result<()> {
    bail!("`bitfrost list` is Linux-only for now (Windows comes in M8)")
}

/// `bitfrost audio-render`: offline sonification to WAV plus a quick check
/// of the result (silence, NaN, peak).
pub fn audio_render(
    source: bitfrost_audio::offline::Source,
    seconds: f32,
    settings: bitfrost_audio::AudioSettings,
    out: &std::path::Path,
) -> Result<()> {
    use bitfrost_audio::{offline, wav};
    let t = std::time::Instant::now();
    let empty = matches!(source, offline::Source::Empty);
    let r = offline::render(&offline::RenderOptions {
        source,
        seconds,
        settings,
    })?;
    let a = wav::analyze(&r.samples, r.sample_rate);
    wav::write_wav(out, r.sample_rate, &r.samples)
        .with_context(|| format!("cannot write {}", out.display()))?;
    let st = r.stats;
    println!(
        "audio-render: {} ({:.1} s, {} Hz, 16 bit stereo, render {:.1} s)",
        out.display(),
        a.seconds,
        r.sample_rate,
        t.elapsed().as_secs_f64()
    );
    println!(
        "settings:     scheme {}, scale {}, {} BPM, volume {:.0} %",
        settings.scheme.id(),
        settings.scale.name(),
        settings.bpm,
        settings.volume * 100.0
    );
    println!(
        "input:        {} events, {} strings -> {} messages to the synth",
        r.events, r.strings, r.messages
    );
    println!(
        "synth:        {} hits, coalesced {}, sampled out {}, played {} notes, stolen voices {}, max {} voices",
        st.hits_in, st.coalesced, st.sampled_out, st.played, st.stolen, st.max_active
    );
    let per: Vec<String> = bitfrost_audio::Sound::ALL
        .iter()
        .filter(|s| st.by_sound[**s as usize] > 0)
        .map(|s| format!("{} {}", s.name(), st.by_sound[*s as usize]))
        .collect();
    println!("notes:        {}", per.join(", "));
    println!(
        "chords:       {} changes (only when the traffic mix or phase changes)",
        st.chord_changes
    );
    println!(
        "signal:       peak {:.1} dBFS, RMS {:.1} dBFS, L/R RMS {:.3}/{:.3}, silent 100ms windows {:.0} %, NaN {}",
        a.peak_dbfs,
        a.rms_dbfs,
        a.left_rms,
        a.right_rms,
        a.silent_windows * 100.0,
        a.nan + st.nan_samples as usize
    );
    println!(
        "clicks:       max envelope step {:.4}/sample (limit {:.4}), file edges {:.5}",
        st.max_env_step,
        1.0 / (bitfrost_audio::dsp::MIN_EDGE * r.sample_rate as f32),
        a.edge_step
    );
    if a.nan > 0 || st.nan_samples > 0 {
        bail!("output contains NaN");
    }
    if a.peak >= 1.0 {
        bail!("output clips");
    }
    if empty {
        // Silence test: without input only the cricket may sound.
        let other: u32 = bitfrost_audio::Sound::ALL
            .iter()
            .filter(|s| **s != bitfrost_audio::Sound::Cricket)
            .map(|s| st.by_sound[*s as usize])
            .sum();
        println!(
            "silence:      {}",
            if other == 0 {
                "cricket only – OK"
            } else {
                "SOMETHING ELSE IS SOUNDING"
            }
        );
        if other > 0 {
            bail!("silence test failed: without input {other} notes besides the cricket sound");
        }
    } else if a.silent_windows > 0.98 {
        bail!("output is almost entirely silent");
    }
    Ok(())
}
