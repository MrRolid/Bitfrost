//! Offline rendering (`bitfrost audio-render`): the same mapper and the same
//! synthesizer as the live path, driven by simulated time at 60 frames per
//! second, written to WAV.

use std::path::PathBuf;

use anyhow::Result;
use bitfrost_probe::Feed;
use bitfrost_probe::replay::{ReplayOptions, SyncReplay};
use bitfrost_probe::synth::{DemoOptions, SyncDemo};

use crate::synth::{Synth, SynthConfig, SynthStats};
use crate::{AudioSettings, Mapper, Msg, Side};

pub const SAMPLE_RATE: u32 = 48_000;
const FPS: u32 = 60;
/// Fade at the very end of the file so that the cut does not click.
const END_FADE_S: f32 = 0.05;

#[derive(Clone, Debug)]
pub enum Source {
    Demo(DemoOptions),
    /// No events at all (silence test: only the cricket may sound).
    Empty,
    Replay {
        path: PathBuf,
        speed: f64,
    },
}

#[derive(Clone, Debug)]
pub struct RenderOptions {
    pub source: Source,
    pub seconds: f32,
    pub settings: AudioSettings,
}

pub struct Rendered {
    pub sample_rate: u32,
    /// Interleaved stereo.
    pub samples: Vec<f32>,
    pub stats: SynthStats,
    pub events: u64,
    pub strings: u64,
    pub messages: u64,
    /// Notes started in each second of the render, per sound
    /// (index `Sound as usize`).
    pub per_second: Vec<[u32; crate::SOUNDS]>,
    /// Sustained tones sounding at the end of each second.
    pub drones_per_second: Vec<u32>,
}

pub fn render(opts: &RenderOptions) -> Result<Rendered> {
    let (mut advance, mut feed): (Box<dyn FnMut(u64)>, Feed) = match &opts.source {
        Source::Demo(o) => {
            let (mut demo, feed) = SyncDemo::open(o);
            (Box::new(move |t| demo.advance_to(t)), feed)
        }
        Source::Empty => {
            let (_sink, feed) = bitfrost_probe::feed::channel(16, 16, "empty input", Vec::new());
            (Box::new(|_| {}), feed)
        }
        Source::Replay { path, speed } => {
            let ro = ReplayOptions {
                speed: *speed,
                looped: true,
                ..Default::default()
            };
            let (mut rep, feed) = SyncReplay::open(path, ro)?;
            (Box::new(move |t| rep.advance_to(t)), feed)
        }
    };
    let s = opts.settings;
    let mut synth = Synth::new(SynthConfig {
        sample_rate: SAMPLE_RATE as f32,
        scale: s.scale,
        bpm: s.bpm,
        volume: s.volume,
        muted: false,
        seed: 1,
        scheme: s.scheme,
    });
    let mut mapper = Mapper::new();
    mapper.set_scheme(s.scheme);
    // Far side of each flow from its records (stereo position).
    let mut sides: std::collections::HashMap<(u8, u32), Side> = std::collections::HashMap::new();
    let per_frame = (SAMPLE_RATE / FPS) as usize;
    let frames = (opts.seconds.max(0.1) * FPS as f32).round() as usize;
    let mut samples = vec![0.0f32; frames * per_frame * 2];
    let (mut events, mut strings) = (0u64, 0u64);
    let mut msgs: Vec<Msg> = Vec::with_capacity(4096);
    let mut per_second = Vec::new();
    let mut drones_per_second = Vec::new();
    let mut last = synth.stats.by_sound;
    for i in 0..frames {
        let now = (i + 1) as f64 / FPS as f64;
        advance((now * 1e9) as u64);
        let mut push = |m: Msg| msgs.push(m);
        while let Some(r) = feed.pop_flow() {
            sides.insert((r.source_id, r.flow_id), Side::of_ip(&r.remote_ip, r.v6));
        }
        feed.drain_events(usize::MAX, |e| {
            events += 1;
            let side = sides
                .get(&(e.source_id, e.flow_id))
                .copied()
                .unwrap_or_default();
            mapper.event(e, now, side, &mut push);
        });
        while let Some(st) = feed.pop_string() {
            strings += 1;
            mapper.string(&st, now, &mut push);
        }
        mapper.tick(now, &mut push);
        for m in msgs.drain(..) {
            synth.handle(m);
        }
        synth.render(&mut samples[i * per_frame * 2..(i + 1) * per_frame * 2]);
        if (i + 1) % FPS as usize == 0 {
            let now = synth.stats.by_sound;
            let mut d = [0u32; crate::SOUNDS];
            for k in 0..crate::SOUNDS {
                d[k] = now[k] - last[k];
            }
            last = now;
            per_second.push(d);
            drones_per_second.push(mapper.drones() as u32);
        }
    }
    let fade = ((END_FADE_S * SAMPLE_RATE as f32) as usize).min(samples.len() / 2);
    let n = samples.len() / 2;
    for k in 0..fade {
        let g = k as f32 / fade as f32;
        let j = n - 1 - k;
        samples[j * 2] *= g;
        samples[j * 2 + 1] *= g;
    }
    Ok(Rendered {
        sample_rate: SAMPLE_RATE,
        samples,
        stats: synth.stats,
        events,
        strings,
        messages: mapper.sent,
        per_second,
        drones_per_second,
    })
}
