//! Real-time output (SPEC 4): the render thread owns [`Audio`], maps events
//! and pushes messages into an rtrb ring; the cpal callback owns the
//! [`Synth`](crate::Synth) and drains the ring. Nothing in the callback
//! allocates or locks.
//!
//! The output stream is opened at start (sound is on by default; when the
//! settings say muted it plays silence until M). A machine without a sound
//! device never fails: one warning in the log, the HUD says "no device" and
//! the mapper stays idle.

use bitfrost_core::{Event, StringEvent};

use crate::{AudioSettings, Mapper, Msg, Scheme, Side};

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum AudioStatus {
    /// Device found (or not yet probed), output muted.
    Muted,
    Playing,
    /// No output device / the device could not be opened.
    NoDevice(String),
    /// The stream reported an error after it started.
    Error(String),
    /// Built without the `device` feature.
    Unsupported,
}

/// Sound state shown in the HUD.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AudioHud {
    Muted,
    /// On, but muted by the kiosk's quiet hours.
    Quiet,
    Volume(u8),
    NoDevice,
    Error,
    Unsupported,
}

pub struct Audio {
    pub settings: AudioSettings,
    mapper: Mapper,
    enabled: bool,
    /// Kiosk quiet hours: muted without touching the user's on / off.
    quiet: bool,
    volume: f32,
    status: AudioStatus,
    dev: Option<imp::Device>,
    /// Messages dropped because the ring was full.
    pub dropped: u64,
}

impl Audio {
    /// Open the default output device right away (muted or not as the
    /// settings say); never fails.
    pub fn new(settings: AudioSettings) -> Audio {
        let (dev, status) = imp::probe();
        let mut mapper = Mapper::new();
        mapper.set_scheme(settings.scheme);
        let mut a = Audio {
            settings,
            mapper,
            enabled: false,
            quiet: false,
            volume: settings.volume.clamp(0.0, 1.0),
            status,
            dev,
            dropped: 0,
        };
        if let Some(dev) = a.dev.as_mut()
            && let Err(e) = dev.start(&a.settings, a.volume)
        {
            a.status = AudioStatus::NoDevice(e);
            a.dev = None;
        }
        match &a.status {
            AudioStatus::NoDevice(e) => {
                log::warn!("sound: {e} – continuing without sound");
            }
            _ if settings.enabled => a.set_enabled(true),
            _ => {}
        }
        a
    }

    /// The sound devices as `bitfrost diag` lists them.
    pub fn devices() -> Result<Vec<String>, String> {
        imp::devices()
    }

    /// An instance that never touches a device (snapshots, tests).
    pub fn disabled() -> Audio {
        Audio {
            settings: AudioSettings::default(),
            mapper: Mapper::new(),
            enabled: false,
            quiet: false,
            volume: 0.5,
            status: AudioStatus::Unsupported,
            dev: None,
            dropped: 0,
        }
    }

    pub fn status(&self) -> &AudioStatus {
        &self.status
    }

    pub fn enabled(&self) -> bool {
        self.enabled
    }

    pub fn volume(&self) -> f32 {
        self.volume
    }

    /// Key M.
    pub fn toggle(&mut self) {
        let on = !self.enabled;
        self.set_enabled(on);
    }

    pub fn set_enabled(&mut self, on: bool) {
        if on {
            let Some(dev) = self.dev.as_mut() else {
                return;
            };
            match dev.start(&self.settings, self.volume) {
                Ok(()) => {
                    self.enabled = true;
                    self.status = AudioStatus::Playing;
                    self.mapper = Mapper::new();
                    self.mapper.set_scheme(self.settings.scheme);
                    self.send(Msg::Scheme(self.settings.scheme));
                    self.send(Msg::Mute(self.quiet));
                }
                Err(e) => {
                    log::warn!("sound: {e} – continuing without sound");
                    self.status = AudioStatus::NoDevice(e);
                    self.dev = None;
                }
            }
        } else {
            if self.enabled {
                self.send(Msg::Mute(true));
            }
            self.enabled = false;
            if self.dev.is_some() {
                self.status = AudioStatus::Muted;
            }
        }
    }

    /// Kiosk quiet hours: mute (or unmute) without changing whether sound
    /// is on; M still toggles it and the change shows after quiet hours.
    pub fn set_quiet(&mut self, on: bool) {
        if on == self.quiet {
            return;
        }
        self.quiet = on;
        if self.enabled {
            self.send(Msg::Mute(on));
        }
    }

    pub fn quiet(&self) -> bool {
        self.quiet
    }

    /// Sound scheme (Settings): takes effect at once.
    pub fn set_scheme(&mut self, s: Scheme) {
        self.settings.scheme = s;
        self.mapper.set_scheme(s);
        self.send(Msg::Scheme(s));
    }

    pub fn scheme(&self) -> Scheme {
        self.settings.scheme
    }

    /// Volume 0..1 (Settings).
    pub fn set_volume(&mut self, v: f32) {
        self.volume = (v * 10.0).round().clamp(0.0, 10.0) / 10.0;
        self.send(Msg::Volume(self.volume));
    }

    /// Keys + and -: one step is 10 %.
    pub fn step_volume(&mut self, delta: f32) {
        self.volume = ((self.volume + delta) * 10.0).round().clamp(0.0, 10.0) / 10.0;
        self.send(Msg::Volume(self.volume));
    }

    fn send(&mut self, m: Msg) {
        if let Some(d) = self.dev.as_mut()
            && !d.push(m)
        {
            self.dropped += 1;
        }
    }

    fn live(&mut self) -> bool {
        if let Some(d) = self.dev.as_ref()
            && let Some(e) = d.error()
        {
            self.status = AudioStatus::Error(e);
        }
        self.enabled && !self.quiet && self.dev.is_some()
    }

    /// One event; `side` is the far side of its flow (stereo position).
    pub fn event(&mut self, e: &Event, side: Side, now: f64) {
        if !self.live() {
            return;
        }
        let Audio {
            mapper,
            dev,
            dropped,
            ..
        } = self;
        let Some(d) = dev.as_mut() else { return };
        mapper.event(e, now, side, &mut |m| {
            if !d.push(m) {
                *dropped += 1;
            }
        });
    }

    pub fn string(&mut self, s: &StringEvent, now: f64) {
        if !self.live() {
            return;
        }
        let Audio {
            mapper,
            dev,
            dropped,
            ..
        } = self;
        let Some(d) = dev.as_mut() else { return };
        mapper.string(s, now, &mut |m| {
            if !d.push(m) {
                *dropped += 1;
            }
        });
    }

    /// Once per frame.
    pub fn tick(&mut self, now: f64) {
        if !self.live() {
            return;
        }
        let Audio {
            mapper,
            dev,
            dropped,
            ..
        } = self;
        let Some(d) = dev.as_mut() else { return };
        mapper.tick(now, &mut |m| {
            if !d.push(m) {
                *dropped += 1;
            }
        });
    }

    /// Sound sampling 1:N for the HUD (1 = every note plays, or no sound).
    pub fn sampling(&self) -> u32 {
        if self.enabled && !self.quiet && self.dev.is_some() {
            self.mapper.sampling()
        } else {
            1
        }
    }

    /// State for the HUD (the viewer translates it).
    pub fn hud_state(&self) -> AudioHud {
        match &self.status {
            AudioStatus::NoDevice(_) => AudioHud::NoDevice,
            AudioStatus::Error(_) => AudioHud::Error,
            AudioStatus::Unsupported => AudioHud::Unsupported,
            _ if !self.enabled => AudioHud::Muted,
            _ if self.quiet => AudioHud::Quiet,
            _ => AudioHud::Volume((self.volume * 100.0).round() as u8),
        }
    }

    /// English status line (logs).
    pub fn hud(&self) -> String {
        match self.hud_state() {
            AudioHud::NoDevice => "sound: no device".into(),
            AudioHud::Error => "sound: device error".into(),
            AudioHud::Unsupported => "sound: not supported".into(),
            AudioHud::Muted => "sound: muted".into(),
            AudioHud::Quiet => "sound: muted (quiet hours)".into(),
            AudioHud::Volume(v) => format!("sound {v} %"),
        }
    }
}

#[cfg(feature = "device")]
mod imp {
    use std::sync::Arc;
    use std::sync::atomic::{AtomicBool, Ordering};

    use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
    use cpal::{FromSample, SampleFormat, SizedSample, StreamConfig};
    use rtrb::{Consumer, Producer, RingBuffer};

    use super::AudioStatus;
    use crate::synth::{Synth, SynthConfig};
    use crate::{AudioSettings, Msg, RING};

    /// Frames rendered per inner loop of the callback (scratch size).
    const CHUNK: usize = 512;
    /// Messages applied per callback at most (the rest waits for the next).
    const MSGS_PER_CALLBACK: usize = 512;

    pub struct Device {
        device: cpal::Device,
        config: cpal::SupportedStreamConfig,
        stream: Option<cpal::Stream>,
        prod: Option<Producer<Msg>>,
        failed: Arc<AtomicBool>,
    }

    /// Host API and output devices, the default first (`bitfrost diag`).
    pub fn devices() -> Result<Vec<String>, String> {
        let host = cpal::default_host();
        let mut out = vec![format!("host API: {}", host.id().name())];
        let default = host
            .default_output_device()
            .and_then(|d| d.description().ok())
            .map(|d| d.name().to_string());
        match &default {
            Some(d) => out.push(format!("default output: {d}")),
            None => out.push("default output: none".into()),
        }
        let devs = host.output_devices().map_err(|e| e.to_string())?;
        for d in devs {
            let name = d
                .description()
                .map(|x| x.name().to_string())
                .unwrap_or_else(|e| format!("(unnamed: {e})"));
            let cfg = d
                .default_output_config()
                .map(|c| {
                    format!(
                        "{} Hz, {} ch, {}",
                        c.sample_rate(),
                        c.channels(),
                        c.sample_format()
                    )
                })
                .unwrap_or_else(|e| format!("no usable config: {e}"));
            out.push(format!("output device: {name} ({cfg})"));
        }
        Ok(out)
    }

    pub fn probe() -> (Option<Device>, AudioStatus) {
        let host = cpal::default_host();
        let Some(device) = host.default_output_device() else {
            return (None, AudioStatus::NoDevice("no output device".into()));
        };
        match device.default_output_config() {
            Ok(config) => (
                Some(Device {
                    device,
                    config,
                    stream: None,
                    prod: None,
                    failed: Arc::new(AtomicBool::new(false)),
                }),
                AudioStatus::Muted,
            ),
            Err(e) => (None, AudioStatus::NoDevice(e.to_string())),
        }
    }

    impl Device {
        /// Open the stream once; later calls only make sure it plays.
        pub fn start(&mut self, s: &AudioSettings, volume: f32) -> Result<(), String> {
            if let Some(st) = &self.stream {
                return st.play().map_err(|e| e.to_string());
            }
            let (prod, cons) = RingBuffer::<Msg>::new(RING);
            let sc: StreamConfig = self.config.config();
            let synth = Synth::new(SynthConfig {
                sample_rate: sc.sample_rate as f32,
                scale: s.scale,
                bpm: s.bpm,
                volume,
                muted: true,
                seed: 0x5eed,
                scheme: s.scheme,
            });
            let failed = self.failed.clone();
            let stream = match self.config.sample_format() {
                SampleFormat::F32 => build::<f32>(&self.device, sc, synth, cons, failed),
                SampleFormat::I16 => build::<i16>(&self.device, sc, synth, cons, failed),
                SampleFormat::U16 => build::<u16>(&self.device, sc, synth, cons, failed),
                SampleFormat::I32 => build::<i32>(&self.device, sc, synth, cons, failed),
                SampleFormat::F64 => build::<f64>(&self.device, sc, synth, cons, failed),
                SampleFormat::U8 => build::<u8>(&self.device, sc, synth, cons, failed),
                f => return Err(format!("unsupported sample format {f}")),
            }
            .map_err(|e| e.to_string())?;
            stream.play().map_err(|e| e.to_string())?;
            log::info!(
                "sound: {} Hz, {} channels, {:?}",
                sc.sample_rate,
                sc.channels,
                self.config.sample_format()
            );
            self.stream = Some(stream);
            self.prod = Some(prod);
            Ok(())
        }

        pub fn push(&mut self, m: Msg) -> bool {
            match self.prod.as_mut() {
                Some(p) => p.push(m).is_ok(),
                None => true,
            }
        }

        pub fn error(&self) -> Option<String> {
            self.failed
                .load(Ordering::Relaxed)
                .then(|| "stream error".to_string())
        }
    }

    fn build<T>(
        device: &cpal::Device,
        sc: StreamConfig,
        mut synth: Synth,
        mut cons: Consumer<Msg>,
        failed: Arc<AtomicBool>,
    ) -> Result<cpal::Stream, cpal::Error>
    where
        T: SizedSample + FromSample<f32>,
    {
        let channels = sc.channels.max(1) as usize;
        let mut scratch = [0.0f32; CHUNK * 2];
        device.build_output_stream(
            sc,
            move |data: &mut [T], _| {
                for _ in 0..MSGS_PER_CALLBACK {
                    match cons.pop() {
                        Ok(m) => synth.handle(m),
                        Err(_) => break,
                    }
                }
                for block in data.chunks_mut(CHUNK * channels) {
                    let frames = block.len() / channels;
                    let buf = &mut scratch[..frames * 2];
                    synth.render(buf);
                    for (f, out) in block.chunks_exact_mut(channels).enumerate() {
                        let (l, r) = (buf[f * 2], buf[f * 2 + 1]);
                        if channels == 1 {
                            out[0] = T::from_sample(0.5 * (l + r));
                        } else {
                            out[0] = T::from_sample(l);
                            out[1] = T::from_sample(r);
                            for o in out[2..].iter_mut() {
                                *o = T::from_sample(0.0);
                            }
                        }
                    }
                }
            },
            move |e| {
                log::warn!("sound: {e}");
                failed.store(true, Ordering::Relaxed);
            },
            None,
        )
    }
}

#[cfg(not(feature = "device"))]
mod imp {
    use super::AudioStatus;
    use crate::{AudioSettings, Msg};

    pub struct Device;

    pub fn devices() -> Result<Vec<String>, String> {
        Err("built without sound support".into())
    }

    pub fn probe() -> (Option<Device>, AudioStatus) {
        (None, AudioStatus::Unsupported)
    }

    impl Device {
        pub fn start(&mut self, _: &AudioSettings, _: f32) -> Result<(), String> {
            Err("no sound support".into())
        }
        pub fn push(&mut self, _: Msg) -> bool {
            true
        }
        pub fn error(&self) -> Option<String> {
            None
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn without_a_device_nothing_fails() {
        let mut a = Audio::disabled();
        assert!(!a.enabled());
        a.toggle();
        assert!(!a.enabled(), "cannot unmute without a device");
        for _ in 0..20 {
            a.step_volume(0.1);
        }
        assert_eq!(a.volume(), 1.0);
        for _ in 0..30 {
            a.step_volume(-0.1);
        }
        assert_eq!(a.volume(), 0.0);
        let e = Event::default();
        a.event(&e, Side::Unknown, 0.0);
        a.tick(1.0);
        assert_eq!(a.hud_state(), AudioHud::Unsupported);
        a.status = AudioStatus::NoDevice("x".into());
        assert_eq!(a.hud_state(), AudioHud::NoDevice);
        assert_eq!(a.hud(), "sound: no device");
        a.status = AudioStatus::Muted;
        assert_eq!(a.hud_state(), AudioHud::Muted);
        a.enabled = true;
        a.volume = 0.5;
        assert_eq!(a.hud_state(), AudioHud::Volume(50));
    }
}
