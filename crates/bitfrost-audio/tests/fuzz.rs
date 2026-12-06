//! Property tests: any message sequence (including NaN, infinities and
//! extreme values) and any event stream keep the output finite, below the
//! ceiling and within the voice limit.

use bitfrost_audio::synth::{CEILING, MAX_VOICES, Synth, SynthConfig};
use bitfrost_audio::{Hit, Mapper, Msg, Scale, Sound};
use bitfrost_core::{Event, StrKind, StringEvent, VisualClass};
use proptest::prelude::*;

fn weird() -> impl Strategy<Value = f32> {
    prop_oneof![
        -10.0f32..10.0,
        Just(f32::NAN),
        Just(f32::INFINITY),
        Just(f32::NEG_INFINITY),
        Just(1e30f32),
        Just(-0.0f32),
    ]
}

fn msg() -> impl Strategy<Value = Msg> {
    prop_oneof![
        8 => (0usize..Sound::ALL.len(), any::<u32>(), weird(), weird()).prop_map(|(s, key, pan, gain)| {
            Msg::Hit(Hit { sound: Sound::ALL[s], key, pan, gain })
        }),
        2 => (weird(), weird(), any::<u8>(), any::<u8>(), any::<u8>()).prop_map(|(e, p, dominant, second, phase)| Msg::Level { total_mbps: e * 1e3, plain_mbps: p, dominant, second, phase }),
        2 => (any::<u8>(), any::<u32>(), weird()).prop_map(|(slot, key, level)| Msg::Drone { slot, key, level }),
        1 => weird().prop_map(Msg::Volume),
        1 => any::<bool>().prop_map(Msg::Mute),
        1 => (0usize..4).prop_map(|i| Msg::Scheme(bitfrost_audio::Scheme::ALL[i])),
    ]
}

proptest! {
    #![proptest_config(ProptestConfig { cases: 300, ..ProptestConfig::default() })]

    #[test]
    fn synth_survives_any_messages(
        msgs in proptest::collection::vec(msg(), 0..400),
        scale in 0usize..3,
        bpm in 40.0f32..240.0,
        block in 1usize..700,
    ) {
        let scale = [Scale::MinorPentatonic, Scale::Dorian, Scale::Phrygian][scale];
        let mut s = Synth::new(SynthConfig { scale, bpm, volume: 1.0, sample_rate: 44_100.0, ..Default::default() });
        let mut buf = vec![0.0f32; block * 2];
        for chunk in msgs.chunks(7) {
            for m in chunk {
                s.handle(*m);
            }
            s.render(&mut buf);
            prop_assert!(buf.iter().all(|x| x.is_finite() && x.abs() <= CEILING + 1e-3));
        }
        prop_assert!(s.stats.max_active <= MAX_VOICES);
        prop_assert_eq!(s.stats.nan_samples, 0);
    }

    #[test]
    fn mapper_survives_any_events(
        evs in proptest::collection::vec(any::<[u8; 32]>(), 0..300),
        texts in proptest::collection::vec(".{0,40}", 0..20),
        times in proptest::collection::vec(-1.0f64..1e6, 1..20),
    ) {
        let mut m = Mapper::new();
        let mut out = Vec::new();
        for (i, raw) in evs.iter().enumerate() {
            let e: Event = bytemuck::cast(*raw);
            let now = times[i % times.len()];
            m.event(&e, now, bitfrost_audio::Side::Unknown, &mut |x| out.push(x));
            if i % 17 == 0 {
                m.tick(now, &mut |x| out.push(x));
            }
        }
        let kinds = [StrKind::Dns, StrKind::Device, StrKind::File, StrKind::Anomaly, StrKind::Sni];
        for (i, t) in texts.iter().enumerate() {
            let s = StringEvent { ts_ns: 0, flow_id: i as u32, source_id: 0, kind: kinds[i % kinds.len()], vclass: VisualClass::Plain, text: t.clone() };
            m.string(&s, times[i % times.len()], &mut |x| out.push(x));
        }
        for x in &out {
            match x {
                Msg::Hit(h) => prop_assert!(h.gain.is_finite() && h.pan.is_finite()),
                Msg::Level { total_mbps, plain_mbps, .. } => prop_assert!(total_mbps.is_finite() && plain_mbps.is_finite()),
                Msg::Drone { level, slot, .. } => prop_assert!(level.is_finite() && (*slot as usize) < bitfrost_audio::DRONES),
                _ => {}
            }
        }
    }
}
