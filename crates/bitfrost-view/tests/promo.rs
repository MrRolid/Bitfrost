//! Promo mode (SPEC 8.1): replaying the fixture capture, no real IP address,
//! MAC address or local name may appear in any text the viewer draws –
//! ticker, anomaly panel, falling words, flow labels, badges, legend, help.

use std::collections::BTreeSet;
use std::net::IpAddr;
use std::path::PathBuf;

use bitfrost_core::classifier::{Classifier, Config, RawPacket};
use bitfrost_core::markup::{self, Piece, SpanKind};
use bitfrost_core::parse::LinkDir;
use bitfrost_core::promo::{self, PromoConfig, PromoDomains, PromoIp};
use bitfrost_core::{Collect, FlowRecord, NameKind, StringEvent};
use bitfrost_probe::pcap::PcapReader;
use bitfrost_view::font::Atlas;
use bitfrost_view::hud::{CardHud, Hud, HudInfo, IconBatch, PanelHud, Stats, TextBatch};
use bitfrost_view::i18n::Lang;
use bitfrost_view::rain::rain_legend;
use bitfrost_view::ui::{Privacy, Ui};
use bitfrost_view::{infocard, labels};

fn replay(name: &str) -> (Vec<StringEvent>, Vec<FlowRecord>) {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../tests/pcap")
        .join(name);
    let mut r = PcapReader::open(&path).unwrap();
    let mut c = Classifier::new(Config::default());
    let mut out = Collect::default();
    while let Some(rec) = r.next_record().unwrap() {
        c.process_with(
            &RawPacket {
                ts_ns: rec.ts_ns,
                linktype: rec.linktype,
                data: rec.data,
                wire_len: rec.wire_len,
                dir: LinkDir::Unknown,
                source_id: rec.iface as u8,
            },
            &mut out,
        );
    }
    (out.strings, out.flows)
}

fn identifying(a: IpAddr) -> bool {
    match a {
        IpAddr::V4(v) => {
            !(v.is_loopback() || v.is_multicast() || v.is_broadcast() || v.is_unspecified())
        }
        IpAddr::V6(v) => !(v.is_loopback() || v.is_multicast() || v.is_unspecified()),
    }
}

/// Real identifiers found in the capture.
fn real_values(strings: &[StringEvent], records: &[FlowRecord]) -> BTreeSet<String> {
    let mut real = BTreeSet::new();
    let ip = |real: &mut BTreeSet<String>, a: IpAddr| {
        if identifying(a) {
            real.insert(a.to_string());
        }
    };
    for r in records {
        ip(&mut real, r.remote_addr());
        let local = if r.v6 {
            IpAddr::from(r.local_ip)
        } else {
            let l = r.local_ip;
            IpAddr::from([l[0], l[1], l[2], l[3]])
        };
        ip(&mut real, local);
    }
    for s in strings {
        for p in markup::pieces(&s.text) {
            if let Piece::Span(kind, v) = p {
                match kind {
                    SpanKind::Ip => {
                        if let Ok(a) = v.parse::<IpAddr>() {
                            ip(&mut real, a);
                        }
                    }
                    SpanKind::Mac => {
                        real.insert(v.to_ascii_lowercase());
                    }
                    SpanKind::Host => {
                        real.insert(v.to_string());
                    }
                    SpanKind::Path => {
                        for part in v.split(['/', '\\']).filter(|p| p.len() >= 3 && *p != "..") {
                            real.insert(part.to_string());
                        }
                    }
                    SpanKind::Domain | SpanKind::Url | SpanKind::Word | SpanKind::Meta => {}
                }
            }
        }
    }
    for r in records {
        match r.name_kind {
            NameKind::Host => {
                real.insert(r.name().to_string());
            }
            NameKind::Dns | NameKind::Sni if markup::is_local_name(r.name()) => {
                real.insert(r.name().to_string());
            }
            NameKind::File => {
                if let Some(f) = r.name().rsplit(['/', '\\']).next() {
                    real.insert(f.to_string());
                }
            }
            _ => {}
        }
    }
    // Generic words the fakes are made of are not identifying.
    real.retain(|v| {
        let v = v.as_str();
        v.len() >= 4
            && !promo::DIRS.contains(&v)
            && !promo::HOSTS.contains(&v)
            && !promo::Promo::FILE_KINDS.contains(&v)
    });
    real
}

/// `needle` occurs in `hay` as a whole token. A plain word (no `.` or `:`)
/// is not found as one group of an IPv6 address: the promo key is random
/// per run, and a fake address's group may spell a real short value (the
/// capture's path part "2026" as in `2001:db8:…:2026:6`).
fn has_token(hay: &str, needle: &str) -> bool {
    let hay_l = hay.to_ascii_lowercase();
    let needle = needle.to_ascii_lowercase();
    let word = !needle.contains(['.', ':']);
    let b = hay_l.as_bytes();
    let mut from = 0;
    while let Some(i) = hay_l[from..].find(&needle) {
        let s = from + i;
        let e = s + needle.len();
        let sep = |c: u8| c.is_ascii_alphanumeric() || c == b'.' || (word && c == b':');
        let before_ok = s == 0 || !sep(b[s - 1]);
        let after_ok = e >= b.len()
            || !(b[e].is_ascii_alphanumeric()
                || (word && b[e] == b':')
                || (b[e] == b'.' && b.get(e + 1).is_some_and(|c| c.is_ascii_digit())));
        if before_ok && after_ok {
            return true;
        }
        from = s + 1;
    }
    false
}

/// Everything the viewer would draw for this capture.
fn rendered(ui: &Ui, strings: &[StringEvent], records: &[FlowRecord]) -> Vec<String> {
    let atlas = Atlas::build();
    atlas.set_sync(true);
    let mut out = Vec::new();
    // Falling words (rain) use the same rendering as the ticker.
    out.extend(strings.iter().map(|s| ui.render(&s.text)));
    // Flow labels; IPv4 octets are stacked, so join them back.
    for r in records {
        let l = labels::lines(r, ui);
        if !r.v6 && l.len() >= 4 {
            out.push(l[..4].join("."));
        }
        out.extend(l);
    }
    // Info card of every flow (click), as text and through the HUD.
    let cards: Vec<Vec<(String, String)>> = records
        .iter()
        .map(|r| infocard::lines((0, r.flow_id), None, Some(r), "replay office.pcap", 5.0, ui))
        .collect();
    for c in &cards {
        out.extend(c.iter().map(|(_, v)| v.clone()));
    }
    let panels = vec![
        PanelHud {
            rect: [0.0, 0.0, 960.0, 1080.0],
            title: format!(
                "1 · {} · {}",
                ui.t("scene-rain"),
                ui.plain("replay office.pcap")
            ),
            status: String::new(),
            active: true,
            frozen: false,
        },
        PanelHud {
            rect: [962.0, 0.0, 958.0, 1080.0],
            title: format!("2 · {}", ui.t("scene-waterfall")),
            status: String::new(),
            active: false,
            frozen: false,
        },
    ];
    // HUD after every string (ticker and anomaly panel), legend and help.
    let mut hud = Hud::new();
    let mut batch = TextBatch::new();
    batch.record = Some(Vec::new());
    let mut icons = IconBatch::default();
    let legend = rain_legend();
    let sources = vec!["replay office.pcap".to_string()];
    for (i, s) in strings.iter().enumerate() {
        hud.push_string(s, i as f64, ui);
        hud.tick(30.0);
        batch.clear();
        let info = HudInfo {
            vram: "",
            gpu_warn: "",
            quality: "",
            mode: "",
            kiosk: "",
            burn: None,
            brightness: 1.0,
            source: "replay",
            sources: &sources,
            frozen: false,
            flows: 3,
            show_hud: true,
            show_overlay: true,
            show_help: i % 3 == 1,
            show_legend: i % 3 == 2,
            adapter: "test",
            resolution: (1920, 1080),
            present: "offscreen",
            gpu_ms: None,
            particles: (1, 2, 3),
            dropped_spawns: 0,
            post: Default::default(),
            clock: i as f64,
            time: i as f32,
            audio: "",
            demo: false,
            demo_phase: "",
            sound_sampling: 1,
            sampling: (2, 1),
            scene_key: "scene-rain",
            legend: &legend,
            lang_switched: 99.0,
            panels: &panels,
            multi: true,
            card: cards.get(i % cards.len().max(1)).map(|l| CardHud {
                at: (400.0, 300.0),
                lines: l,
                trigram_hint: true,
                anomaly: false,
                device: true,
                naming: false,
            }),
            toast: None,
        };
        hud.build(&mut batch, &mut icons, &atlas, &Stats::default(), &info, ui);
    }
    out.extend(batch.record.take().unwrap());
    out
}

fn check(cfg: PromoConfig, lang: Lang) {
    let (strings, records) = replay("office.pcap");
    assert!(strings.len() > 10 && records.len() > 10);
    let real = real_values(&strings, &records);
    assert!(real.iter().any(|v| v.parse::<IpAddr>().is_ok()), "{real:?}");
    assert!(
        real.iter().any(|v| v.contains(':') && v.len() == 17),
        "no MAC in {real:?}"
    );
    assert!(
        real.iter()
            .any(|v| v.contains('.') && v.parse::<IpAddr>().is_err()),
        "{real:?}"
    );

    // Without promo the real values are drawn (the test sees them) ...
    let office = Ui::new(lang, Privacy::Office, cfg);
    let shown = rendered(&office, &strings, &records);
    let visible = real
        .iter()
        .filter(|v| shown.iter().any(|t| has_token(t, v)))
        .count();
    assert!(visible * 2 > real.len(), "{visible} of {}", real.len());

    // ... with promo none of them.
    let promo = Ui::new(lang, Privacy::Promo, cfg);
    let shown = rendered(&promo, &strings, &records);
    for v in &real {
        if let Some(t) = shown.iter().find(|t| has_token(t, v)) {
            panic!("real value {v:?} drawn in promo mode: {t:?}");
        }
    }
    assert!(
        shown.iter().any(|t| t == &promo.t("hud-promo")),
        "PROMO badge missing"
    );
}

#[test]
fn promo_partial_hides_every_real_identifier() {
    check(PromoConfig::default(), Lang::En);
}

#[test]
fn promo_full_fake_domains_hides_every_real_identifier() {
    check(
        PromoConfig {
            ip: PromoIp::Full,
            domains: PromoDomains::Fake,
        },
        Lang::Cs,
    );
}

#[test]
fn promo_mapping_is_stable_within_a_run() {
    let (strings, _) = replay("office.pcap");
    let ui = Ui::new(Lang::En, Privacy::Promo, PromoConfig::default());
    for s in &strings {
        assert_eq!(ui.render(&s.text), ui.render(&s.text));
    }
}

/// Every string the viewer draws while replaying `name` with `scene` in the
/// single panel (HUD, ticker, scene labels), None without a GPU adapter.
fn drawn_by_viewer(name: &str, scene: u8, privacy: Privacy) -> Option<Vec<String>> {
    use bitfrost_probe::replay::{ReplayOptions, SyncReplay};
    use bitfrost_view::capture::{OFFSCREEN_FORMAT, offscreen_target};
    use bitfrost_view::gpu::GpuCtx;
    use bitfrost_view::{Action, ViewOptions, Viewer};

    let ctx = match GpuCtx::headless() {
        Ok(c) => c,
        Err(e) => {
            eprintln!("skipped: {e:#}");
            return None;
        }
    };
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../tests/pcap")
        .join(name);
    let (mut rep, mut feed) = SyncReplay::open(&path, ReplayOptions::default()).unwrap();
    let opts = ViewOptions {
        privacy,
        labels: true,
        ..ViewOptions::default()
    };
    let mut viewer = Viewer::new(ctx, OFFSCREEN_FORMAT, 1280, 720, opts);
    viewer.set_sync_glyphs();
    viewer.apply(Action::Scene(scene));
    viewer.batch.record = Some(Vec::new());
    let tex = offscreen_target(&viewer.ctx, 1280, 720, OFFSCREEN_FORMAT);
    let view = tex.create_view(&wgpu::TextureViewDescriptor::default());
    let mut all = Vec::new();
    let mut t = 0.0f64;
    for _ in 0..240 {
        t += 1.0 / 30.0;
        rep.advance_to((t * 1e9) as u64);
        viewer.frame(&mut feed, 1.0 / 30.0, t, &view);
        if let Some(r) = &mut viewer.batch.record {
            all.append(r);
        }
    }
    Some(all)
}

/// Planetarium, collision detector, Yggdrasil, flocks and topology map
/// labels (planet addresses and names, TRIGGER texts, protocol hits, DNS
/// names in the tree, bird and predator addresses, hosts and subnets on
/// the map) are anonymised like everything else.
#[test]
fn promo_hides_real_identifiers_in_the_3d_scenes() {
    let _g = GPU.lock().unwrap_or_else(|e| e.into_inner());
    let (strings, records) = replay("office.pcap");
    let real = real_values(&strings, &records);
    for scene in [4u8, 5, 6, 7, 8] {
        let Some(office) = drawn_by_viewer("office.pcap", scene, Privacy::Office) else {
            return;
        };
        let visible: Vec<&String> = real
            .iter()
            .filter(|v| office.iter().any(|t| has_token(t, v)))
            .collect();
        assert!(
            !visible.is_empty(),
            "scene {scene}: the test sees no real value"
        );
        let promo = drawn_by_viewer("office.pcap", scene, Privacy::Promo).unwrap();
        for v in &real {
            if let Some(t) = promo.iter().find(|t| has_token(t, v)) {
                panic!("scene {scene}: real value {v:?} drawn in promo mode: {t:?}");
            }
        }
    }
}

/// One GPU device at a time (llvmpipe crashes with parallel devices).
static GPU: std::sync::Mutex<()> = std::sync::Mutex::new(());

#[test]
fn token_matching() {
    // A short real word inside a fake IPv6 address is not a leak.
    assert!(!has_token(
        "cdn.example.net › 2001:db8:7a7e:6e1d:fd44:641f:2026:6",
        "2026"
    ));
    assert!(has_token("CWD /backups/2026", "2026"));
    // Addresses are still found next to a port or in a sentence.
    assert!(has_token("192.0.2.7:443 · TLS", "192.0.2.7"));
    assert!(has_token("to 2001:db8::5 now", "2001:db8::5"));
    assert!(!has_token("192.0.2.71", "192.0.2.7"));
}
