//! Checks over `audio-render` (the same offline path as the subcommand):
//! not silent, finite, below 0 dBFS, no clicks, both channels used, all
//! mapped sounds present.

use bitfrost_audio::offline::{RenderOptions, Source, render};
use bitfrost_audio::synth::CEILING;
use bitfrost_audio::{AudioSettings, Scale, Scheme, Sound, dsp, wav};
use bitfrost_probe::synth::{DemoOptions, DemoProfile};

fn demo(seconds: f32, settings: AudioSettings) -> bitfrost_audio::offline::Rendered {
    render(&RenderOptions {
        source: Source::Demo(DemoOptions {
            profile: DemoProfile::Office,
            seed: 1,
            intensity: 1.0,
            traffic: 2,
            scan: false,
        }),
        seconds,
        settings,
    })
    .unwrap()
}

fn check(r: &bitfrost_audio::offline::Rendered, what: &str) -> wav::Analysis {
    let a = wav::analyze(&r.samples, r.sample_rate);
    assert_eq!(a.nan, 0, "{what}: NaN");
    assert_eq!(r.stats.nan_samples, 0, "{what}: NaN in synth");
    assert!(a.peak > 0.05, "{what}: too quiet, peak {}", a.peak);
    assert!(
        a.peak <= CEILING + 1e-4,
        "{what}: peak {} dBFS",
        a.peak_dbfs
    );
    assert!(a.peak_dbfs < 0.0);
    assert!(
        a.silent_windows < 0.2,
        "{what}: {:.0} % silent",
        a.silent_windows * 100.0
    );
    assert!(a.left_rms > 0.005 && a.right_rms > 0.005, "{what}: {a:?}");
    // Clicks: no voice envelope ever moves faster than the shortest edge,
    // and the file starts and ends at silence.
    let edge = 1.0 / (dsp::MIN_EDGE * r.sample_rate as f32) + 1e-4;
    assert!(
        r.stats.max_env_step <= edge,
        "{what}: envelope step {}",
        r.stats.max_env_step
    );
    assert!(a.edge_step < 0.01, "{what}: file edge {}", a.edge_step);
    assert!(r.stats.max_active <= bitfrost_audio::synth::MAX_VOICES);
    a
}

#[test]
fn demo_render_is_clean_and_uses_every_mapping() {
    let r = demo(40.0, AudioSettings::default());
    let a = check(&r, "demo");
    assert!((a.seconds - 40.0).abs() < 0.02);
    for s in [
        Sound::Pluck,
        Sound::Fin,
        Sound::Rst,
        Sound::Bell,
        Sound::Trill,
        Sound::Splash,
        Sound::HiHat,
        Sound::Tom,
        Sound::Cymbal,
        Sound::Earcon,
        Sound::FileIn,
        Sound::Arp,
    ] {
        assert!(
            r.stats.by_sound[s as usize] > 0,
            "{s:?} never played: {:?}",
            r.stats.by_sound
        );
    }
    // Overload is sampled, not queued forever.
    assert!(r.stats.sampled_out > 0);
}

#[test]
fn every_scale_and_tempo_renders() {
    for (scale, bpm) in [(Scale::Dorian, 90.0), (Scale::Phrygian, 140.0)] {
        let r = demo(
            8.0,
            AudioSettings {
                scale,
                bpm,
                volume: 1.0,
                ..Default::default()
            },
        );
        check(&r, scale.name());
    }
}

#[test]
fn replay_render_and_wav_round_trip() {
    let path =
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/pcap/office.pcap");
    let r = render(&RenderOptions {
        source: Source::Replay { path, speed: 1.0 },
        seconds: 12.0,
        settings: AudioSettings::default(),
    })
    .unwrap();
    check(&r, "replay");
    let mut bytes = Vec::new();
    wav::write_wav_to(&mut bytes, r.sample_rate, &r.samples).unwrap();
    let (sr, back) = wav::read_wav16(&bytes).unwrap();
    assert_eq!(sr, 48_000);
    assert_eq!(back.len(), r.samples.len());
    let peak = back.iter().fold(0.0f32, |m, x| m.max(x.abs()));
    assert!(peak < 1.0 && peak > 0.05);
}

fn render_src(source: Source, seconds: f32) -> bitfrost_audio::offline::Rendered {
    let settings = AudioSettings {
        enabled: true,
        ..Default::default()
    };
    render(&RenderOptions {
        source,
        seconds,
        settings,
    })
    .unwrap()
}

/// Silence test (SPEC 3.0): no input, no sound, except the cricket that says
/// "nothing is happening".
#[test]
fn empty_input_is_silent_except_the_cricket() {
    let r = render_src(Source::Empty, 20.0);
    assert_eq!(r.events, 0);
    for s in Sound::ALL {
        let n = r.stats.by_sound[s as usize];
        if s == Sound::Cricket {
            assert!(n >= 2, "the cricket should chirp in 20 s of silence");
        } else {
            assert_eq!(n, 0, "{s:?} played without input");
        }
    }
    assert_eq!(r.stats.chord_changes, 0);
    // Before the first chirp (silence > 5 s) the output is digital zero.
    let first = (4.9 * r.sample_rate as f32) as usize * 2;
    let max = r.samples[..first]
        .iter()
        .fold(0.0f32, |m, x| m.max(x.abs()));
    assert_eq!(max, 0.0, "noise floor in silence");
    let a = wav::analyze(&r.samples, r.sample_rate);
    assert_eq!(a.nan, 0);
    assert!(a.peak > 0.01, "the cricket is audible");
}

/// Traffic 0: what was running ends; after that only the cricket sounds,
/// and the same input renders the same samples.
#[test]
fn traffic_zero_falls_silent() {
    let src = || {
        Source::Demo(DemoOptions {
            profile: DemoProfile::Office,
            seed: 3,
            intensity: 1.0,
            traffic: 0,
            scan: false,
        })
    };
    let early = render_src(src(), 10.0);
    let late = render_src(src(), 25.0);
    for s in Sound::ALL {
        let d = late.stats.by_sound[s as usize] - early.stats.by_sound[s as usize];
        if s != Sound::Cricket {
            assert_eq!(d, 0, "{s:?} after the traffic stopped");
        }
    }
    assert!(
        late.stats.by_sound[Sound::Cricket as usize]
            > early.stats.by_sound[Sound::Cricket as usize]
    );
    // Deterministic: the first 10 s are identical apart from the end fade.
    let n = (9.9 * early.sample_rate as f32) as usize * 2;
    assert!(
        early.samples[..n] == late.samples[..n],
        "same input, different sound"
    );
}

/// The pad chord follows the traffic mix and changes only with it.
#[test]
fn chord_changes_only_with_the_traffic_mix() {
    let r = demo(30.0, AudioSettings::default());
    let bars = 30.0 * 112.0 / 60.0 / 4.0;
    assert!(
        (r.stats.chord_changes as f32) < bars / 4.0,
        "{} chord changes in {bars:.0} bars",
        r.stats.chord_changes
    );
}

/// The home profile: the calm phase stays sparse (the sustained tones are
/// not notes), the staged port scan sounds the anomaly motif, the stream
/// sounds as a sustained tone, and the same seed renders the same samples.
#[test]
fn home_calm_is_sparse_and_the_attack_is_audible() {
    let home = || {
        Source::Demo(DemoOptions {
            profile: DemoProfile::Home,
            seed: 1,
            intensity: 1.0,
            traffic: 2,
            scan: false,
        })
    };
    let tl = bitfrost_probe::home::Timeline::new();
    let span = |p| {
        let &(_, a, b) = tl.slots().iter().find(|s| s.0 == p).unwrap();
        ((a / 1_000_000_000) as usize, (b / 1_000_000_000) as usize)
    };
    let (scan_a, scan_b) = span(bitfrost_probe::home::Phase::PortScan);
    let (ca, cb) = span(bitfrost_probe::home::Phase::Calm);
    let (sa, sb) = span(bitfrost_probe::home::Phase::Stream);
    // Render through the last of the phases checked below.
    let r = render_src(home(), scan_b.max(cb).max(sb) as f32);
    let notes = |a: usize, b: usize| -> Vec<u32> {
        r.per_second[a..b].iter().map(|x| x.iter().sum()).collect()
    };
    // Calm: skip the first seconds (the stream before it fades out).
    let calm = notes(ca + 5, cb);
    let avg = calm.iter().sum::<u32>() as f32 / calm.len() as f32;
    assert!(avg < CALM_NOTES_PER_S, "calm: {avg:.2} notes/s {calm:?}");
    assert!(calm.iter().all(|&n| n <= 8), "calm burst {calm:?}");
    // The earcon sounds in the scan phase and never before it.
    let earcon = |a: usize, b: usize| -> u32 {
        r.per_second[a..b]
            .iter()
            .map(|x| x[Sound::Earcon as usize])
            .sum()
    };
    assert_eq!(earcon(0, scan_a), 0, "an anomaly motif before any attack");
    assert!(earcon(scan_a, scan_b) > 0, "the port scan is not audible");
    // The stream is a sustained tone.
    assert!(
        r.drones_per_second[sa + 10..sb].iter().any(|&d| d > 0),
        "no sustained tone during the stream"
    );
    assert!(r.stats.max_active <= bitfrost_audio::synth::MAX_VOICES);
    check(&r, "home");
}

/// Upper limit of the calm phase's notes per second (all sounds).
const CALM_NOTES_PER_S: f32 = 3.0;

fn with_scheme(scheme: Scheme) -> AudioSettings {
    AudioSettings {
        scheme,
        volume: 1.0,
        ..Default::default()
    }
}

/// Every scheme renders the demo cleanly (finite, below the ceiling, no
/// clicks) and plays only what it promises.
#[test]
fn every_scheme_renders_cleanly() {
    for scheme in [Scheme::Ambient, Scheme::Retro] {
        let r = demo(30.0, with_scheme(scheme));
        check(&r, scheme.id());
        for s in Sound::ALL {
            if !scheme.plays(s) {
                assert_eq!(r.stats.by_sound[s as usize], 0, "{scheme:?} played {s:?}");
            }
        }
    }
    // Ambient: the harmony moves with the traffic (more than one chord in
    // the office demo) and many kinds of notes sound.
    let r = demo(40.0, with_scheme(Scheme::Ambient));
    assert!(r.stats.chord_changes >= 1, "{}", r.stats.chord_changes);
    let kinds = r.stats.by_sound.iter().filter(|&&n| n > 0).count();
    assert!(kinds >= 10, "{:?}", r.stats.by_sound);
    // Minimal: only the alarm motif and the chime (the office demo has
    // anomalies); everything else stays silent.
    let r = demo(40.0, with_scheme(Scheme::Minimal));
    for s in Sound::ALL {
        let n = r.stats.by_sound[s as usize];
        match s {
            Sound::Earcon => assert!(n > 0, "minimal: no alarm"),
            Sound::Chime => {}
            _ => assert_eq!(n, 0, "minimal played {s:?}"),
        }
    }
    let a = wav::analyze(&r.samples, r.sample_rate);
    assert_eq!(a.nan, 0);
    assert!(a.peak <= CEILING + 1e-4 && a.peak > 0.01, "{a:?}");
    // Off: digital silence.
    let r = demo(10.0, with_scheme(Scheme::Off));
    assert!(r.samples.iter().all(|&x| x == 0.0), "off is not silent");
    assert_eq!(r.stats.played, 0);
}

/// Silence test per scheme: without input Ambient and Retro only let the
/// cricket say "nothing is happening"; Minimal and Off stay digital zero.
#[test]
fn every_scheme_is_silent_without_input() {
    for scheme in Scheme::ALL {
        let r = render(&RenderOptions {
            source: Source::Empty,
            seconds: 12.0,
            settings: with_scheme(scheme),
        })
        .unwrap();
        for s in Sound::ALL {
            let n = r.stats.by_sound[s as usize];
            if s == Sound::Cricket && matches!(scheme, Scheme::Ambient | Scheme::Retro) {
                assert!(n >= 1, "{scheme:?}: no cricket");
            } else {
                assert_eq!(n, 0, "{scheme:?}: {s:?} without input");
            }
        }
        assert_eq!(r.stats.chord_changes, 0, "{scheme:?}");
        let first = (4.9 * r.sample_rate as f32) as usize * 2;
        assert!(
            r.samples[..first].iter().all(|&x| x == 0.0),
            "{scheme:?}: sound before the first cricket"
        );
        if matches!(scheme, Scheme::Minimal | Scheme::Off) {
            assert!(r.samples.iter().all(|&x| x == 0.0), "{scheme:?} not silent");
        }
    }
}
