//! The hard privacy rule of CleartextLogin on what the window draws: no
//! piece of a user name or password in any text of any scene, the HUD, the
//! ticker, the anomaly panel or a card (see
//! `crates/bitfrost-probe/tests/login_marker.rs`).

use bitfrost_core::parse::linktype;
use bitfrost_core::watchgen;
use bitfrost_probe::fixtures;
use bitfrost_probe::replay::{ReplayOptions, SyncReplay};
use bitfrost_view::capture::OFFSCREEN_FORMAT;
use bitfrost_view::gpu::GpuCtx;
use bitfrost_view::panel::SceneKind;
use bitfrost_view::ui::Privacy;
use bitfrost_view::{Action, ViewOptions, Viewer};

const USER: &str = "uHg4TtR8nYcP5";
const PASS: &str = "qXz7VbK9wJfM2";

#[test]
fn no_piece_of_a_login_is_drawn() {
    let ctx = match GpuCtx::headless() {
        Ok(c) => c,
        Err(e) => {
            eprintln!("skipped: {e:#}");
            return;
        }
    };
    let traces = watchgen::traces(USER, PASS);
    let frames = fixtures::cleartext_logins(USER, PASS);
    assert!(frames.iter().all(|f| f.linktype == linktype::ETHERNET));
    let path = std::env::temp_dir().join(format!("bitfrost-marker-{}.pcap", std::process::id()));
    std::fs::write(&path, fixtures::pcap_bytes(&frames)).unwrap();
    // Lab: names, addresses and texts unmasked.
    let mut viewer = Viewer::new(
        ctx,
        OFFSCREEN_FORMAT,
        1280,
        720,
        ViewOptions {
            privacy: Privacy::Lab,
            ..ViewOptions::default()
        },
    );
    viewer.set_sync_glyphs();
    viewer.record_text();
    let texture = viewer.ctx.device.create_texture(&wgpu::TextureDescriptor {
        label: Some("out"),
        size: wgpu::Extent3d {
            width: 1280,
            height: 720,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: OFFSCREEN_FORMAT,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
        view_formats: &[],
    });
    let out = texture.create_view(&Default::default());
    let mut drawn = 0;
    let mut alert = false;
    for (n, scene) in SceneKind::ALL.into_iter().enumerate() {
        let (mut replay, mut feed) = SyncReplay::open(&path, ReplayOptions::default()).unwrap();
        viewer.reset_data();
        viewer.apply(Action::Scene(n as u8 + 1));
        let end = replay.duration_ns() as f64 / 1e9;
        let step = 1.0;
        let mut t = 0.0;
        while t < end + 1.0 {
            t += step;
            replay.advance_to((t * 1e9) as u64);
            viewer.frame(&mut feed, step, t, &out);
            for s in viewer.take_text() {
                drawn += 1;
                alert |= s.contains("password sent unencrypted");
                if let Some(p) = watchgen::find_trace(s.as_bytes(), &traces) {
                    panic!("{scene:?}: {:?} drawn: {s:?}", String::from_utf8_lossy(p));
                }
            }
        }
    }
    let _ = std::fs::remove_file(&path);
    assert!(drawn > 1000, "{drawn} texts");
    assert!(alert, "the alert itself was never drawn");
}
