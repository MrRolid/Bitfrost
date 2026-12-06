//! Regression guard for every scene (rc9): each of the eight scenes, in a
//! single panel and in a 2x2 grid (also at display scale 2), fed from a
//! populated source (the demo) and from a nearly empty one (a replay of a
//! handful of packets with no plain DNS at all). No panel may be completely
//! black and no panel camera may contain NaN or infinity.
//!
//! Yggdrasil was a black panel on live networks for several versions: the
//! tree started empty on every switch to it and drew nothing while empty.

use std::path::{Path, PathBuf};

use bitfrost_core::parse::{linktype, tcpflag};
use bitfrost_core::pktgen::{self, Eth, Ip, Proto};
use bitfrost_probe::feed::Feed;
use bitfrost_probe::fixtures::{Frame, T0_NS, write_pcap};
use bitfrost_probe::replay::{ReplayOptions, SyncReplay};
use bitfrost_probe::synth::SyncDemo;
use bitfrost_view::capture::{OFFSCREEN_FORMAT, offscreen_target, read_rgba};
use bitfrost_view::gpu::GpuCtx;
use bitfrost_view::panel::{LayoutConfig, PaneConfig, Preset, SceneKind};
use bitfrost_view::{Action, ViewOptions, Viewer};

const W: u32 = 480;
const H: u32 = 270;
const FPS: f64 = 30.0;

/// A nearly empty capture: an ARP exchange, one HTTPS flow and one DoT
/// flow (encrypted DNS) in two seconds, looped. No plain DNS.
fn sparse_pcap() -> PathBuf {
    let me = [192, 168, 7, 10];
    let gw = [192, 168, 7, 1];
    let me_mac = [0x02, 0, 0, 0, 7, 10];
    let gw_mac = [0x02, 0, 0, 0, 7, 1];
    let mut out = Vec::new();
    let mut t = 0u64;
    let mut push = |data: Vec<u8>, out: &mut Vec<Frame>| {
        t += 150_000_000;
        out.push(Frame {
            ts_ns: T0_NS + t,
            linktype: linktype::ETHERNET,
            iface: 0,
            data,
        });
    };
    push(pktgen::arp_request(me_mac, me, gw), &mut out);
    push(pktgen::arp_reply(gw_mac, gw, me_mac, me), &mut out);
    for (dst, port) in [([198, 51, 100, 7], 443u16), ([203, 0, 113, 53], 853)] {
        let eth = Eth::new(me_mac, gw_mac);
        let ip = Ip::v4(me, dst);
        for (i, (flags, len)) in [
            (tcpflag::SYN, 0usize),
            (tcpflag::SYN | tcpflag::ACK, 0),
            (tcpflag::ACK | tcpflag::PSH, 300),
            (tcpflag::ACK | tcpflag::PSH, 900),
        ]
        .into_iter()
        .enumerate()
        {
            let back = i % 2 == 1;
            let p = Proto::Tcp {
                sport: if back { port } else { 41000 },
                dport: if back { 41000 } else { port },
                flags,
                seq: 1 + i as u32 * 1000,
                ack: 1,
            };
            let payload = vec![0x17; len];
            let f = if back {
                pktgen::frame(&eth.reversed(), ip.reversed(), p, &payload)
            } else {
                pktgen::frame(&eth, ip, p, &payload)
            };
            push(f, &mut out);
        }
    }
    let path = std::env::temp_dir().join(format!("bitfrost-scenes-{}.pcap", std::process::id()));
    write_pcap(&path, &out).unwrap();
    path
}

enum Source {
    Demo(SyncDemo),
    Replay(Box<SyncReplay>),
}

impl Source {
    fn advance(&mut self, t: f64) {
        let ns = (t * 1e9) as u64;
        match self {
            Source::Demo(d) => d.advance_to(ns),
            Source::Replay(r) => r.advance_to(ns),
        }
    }
}

fn open(populated: bool, pcap: &Path) -> (Source, Feed) {
    if populated {
        let (d, f) = SyncDemo::with_options(11, 1.0, 2, false);
        (Source::Demo(d), f)
    } else {
        let (r, f) = SyncReplay::open(
            pcap,
            ReplayOptions {
                speed: 1.0,
                looped: true,
                ..Default::default()
            },
        )
        .unwrap();
        (Source::Replay(Box::new(r)), f)
    }
}

/// Lit pixels inside a panel (a few px in from its edges).
fn lit(rgba: &[u8], w: u32, r: [f32; 4]) -> usize {
    let (x0, y0) = (r[0] as u32 + 4, r[1] as u32 + 4);
    let (x1, y1) = ((r[0] + r[2]) as u32 - 4, (r[1] + r[3]) as u32 - 4);
    let mut n = 0;
    for y in y0..y1 {
        for x in x0..x1 {
            let i = ((y * w + x) * 4) as usize;
            if rgba[i].max(rgba[i + 1]).max(rgba[i + 2]) > 40 {
                n += 1;
            }
        }
    }
    n
}

#[test]
fn no_scene_is_ever_a_black_panel_or_has_a_nan_camera() {
    let ctx = match GpuCtx::headless() {
        Ok(c) => c,
        Err(e) => {
            eprintln!("skipped: {e:#}");
            return;
        }
    };
    let pcap = sparse_pcap();
    let mut viewer = Viewer::new(ctx, OFFSCREEN_FORMAT, W, H, ViewOptions::default());
    viewer.set_sync_glyphs();
    // The HUD would light every panel; only the scene counts.
    viewer.apply(Action::ToggleHud);
    let tex = offscreen_target(&viewer.ctx, W, H, OFFSCREEN_FORMAT);
    let view = tex.create_view(&wgpu::TextureViewDescriptor::default());
    let mut t = 0.0f64;
    let mut failures = Vec::new();
    for populated in [true, false] {
        for (preset, scale) in [
            (Preset::One, 1.0f32),
            (Preset::Grid2, 1.0),
            (Preset::Grid2, 2.0),
        ] {
            let (mut src, mut feed) = open(populated, &pcap);
            viewer.set_scale_factor(scale);
            viewer.apply_layout(LayoutConfig {
                preset,
                panes: vec![
                    PaneConfig {
                        source: None,
                        scene: SceneKind::Rain,
                    };
                    preset.count()
                ],
                ..Default::default()
            });
            viewer.reset_data();
            let base = t;
            let mut run = |viewer: &mut Viewer, src: &mut Source, feed: &mut Feed, n: u32| {
                for _ in 0..n {
                    t += 1.0 / FPS;
                    src.advance(t - base);
                    viewer.frame(feed, 1.0 / FPS, t, &view);
                }
                let _ = viewer.ctx.device.poll(wgpu::PollType::wait_indefinitely());
            };
            // Traffic first (the scenes are switched to later, as a user does).
            run(&mut viewer, &mut src, &mut feed, 60);
            for s in 1..=8u8 {
                for _ in 0..preset.count() {
                    viewer.apply(Action::Scene(s));
                    viewer.apply(Action::NextPanel);
                }
                // Past the scene toast (TOAST_S), which would light the panel.
                run(&mut viewer, &mut src, &mut feed, 90);
                let rgba = read_rgba(&viewer.ctx, &tex, W, H, OFFSCREEN_FORMAT).unwrap();
                for (i, (r, vp, scene)) in viewer.panel_frames().into_iter().enumerate() {
                    let case = format!(
                        "{} {:?} x{scale} panel {} {scene}",
                        if populated { "populated" } else { "sparse" },
                        preset,
                        i + 1
                    );
                    if !vp.to_cols_array().iter().all(|v| v.is_finite()) {
                        failures.push(format!("{case}: camera not finite {vp:?}"));
                    }
                    let n = lit(&rgba, W, r);
                    if n < 20 {
                        failures.push(format!("{case}: black panel ({n} lit pixels)"));
                    }
                }
            }
        }
    }
    let _ = std::fs::remove_file(&pcap);
    assert!(failures.is_empty(), "{failures:#?}");
}
