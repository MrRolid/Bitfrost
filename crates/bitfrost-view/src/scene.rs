//! Scenes and their legends (key L). Every scene explains every object and
//! effect it can show, for someone who knows nothing about networks: a small
//! sample drawn by the same renderer (shape, glyphs, colour), what it is,
//! what drives its speed, size, brightness and colour, and when it appears.
//! A test per scene checks that every object and effect type in the scene
//! code has an entry.

use bitfrost_core::VisualClass;

use crate::types::ShapeKind;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Section {
    Rain,
    Shapes,
    Waterfall,
    Trigram,
    Planetarium,
    Collider,
    Yggdrasil,
    Flocks,
    Topology,
    Colors,
    Hud,
    Panels,
}

impl Section {
    pub const ALL: [Section; 12] = [
        Section::Rain,
        Section::Shapes,
        Section::Waterfall,
        Section::Trigram,
        Section::Planetarium,
        Section::Collider,
        Section::Yggdrasil,
        Section::Flocks,
        Section::Topology,
        Section::Colors,
        Section::Hud,
        Section::Panels,
    ];

    pub fn key(self) -> &'static str {
        match self {
            Section::Rain => "legend-section-rain",
            Section::Shapes => "legend-section-shapes",
            Section::Waterfall => "legend-section-waterfall",
            Section::Trigram => "legend-section-trigram",
            Section::Planetarium => "legend-section-planetarium",
            Section::Collider => "legend-section-collider",
            Section::Yggdrasil => "legend-section-yggdrasil",
            Section::Flocks => "legend-section-flocks",
            Section::Topology => "legend-section-topology",
            Section::Colors => "legend-section-colors",
            Section::Hud => "legend-section-hud",
            Section::Panels => "legend-section-panels",
        }
    }
}

/// Sample of rain glyphs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GlyphSample {
    Text,
    Hex,
    Kana,
    Word,
    WhiteHead,
}

/// The small picture next to a legend entry.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Icon {
    /// Drawn by the shape pipeline (kind, class, scale mode, flash).
    Shape(ShapeKind, VisualClass, f32, bool),
    /// Drawn by the spark pipeline.
    Sparks(VisualClass),
    Glyphs(GlyphSample, VisualClass),
    Swatch(VisualClass),
    Column,
    Wave,
    Glitch,
    Labels,
    Ticker,
    Bars,
    /// A badge with literal text ("DEMO", "1:N").
    Badge(&'static str),
    /// Waterfall ridge line in a class colour.
    Ridge(VisualClass),
    /// Waterfall: fixed service lanes then a log scale.
    Lanes,
    /// Waterfall: a diagonal ridge (scan) / a row of dots (beacon).
    Diagonal,
    Dots,
    /// Trigram cube: points in a class colour; `true` = clustered (text).
    Points(VisualClass, bool),
    /// Trigram cube: wire cube with the printable sub-cube.
    Cube,
    /// Panels: active panel frame, info card, bullet time.
    Frame,
    Card,
    Orbit,
    /// Planetarium: a body (`true` = the star).
    Sphere(VisualClass, bool),
    /// An orbit with a planet (`true` = the dashed "not measured" ring).
    OrbitRing(bool),
    /// Icy ring around an encrypted host / muon chamber hit.
    Ice,
    /// A comet / collision flash in a class colour.
    Comet(VisualClass),
    /// Collision detector track (`true` = small packet curling into a loop).
    Track(VisualClass, bool),
    /// Yggdrasil: a branch from thin to thick.
    Branch,
    /// Yggdrasil: a leaf in one of its states.
    Leaf(LeafIcon),
    /// Yggdrasil: a dashed CNAME graft between two leaves.
    Graft,
    /// Flocks: a bird in a class colour (`true` = the predator).
    Bird(VisualClass, bool),
    /// Flocks: birds circling a nest.
    Nest,
}

/// Leaf states shown in the Yggdrasil legend.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LeafIcon {
    Answered,
    Yellow,
    Pending,
    NxDomain,
    Empty,
}

/// What a legend entry explains (used by the coverage tests).
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Element {
    Shape(ShapeKind),
    Class(VisualClass),
    /// Scene-specific glyph mode index.
    Glyph(u8),
    ScaleMode(f32),
    ShapeFlag(u32),
    DropFlag(u32),
    /// Scene-specific effect index.
    Effect(u8),
    /// Shared by all scenes (panels, HUD), see [`Common`].
    Common(u8),
}

/// Objects and effects every scene shows (HUD and panels).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Common {
    Ticker,
    ClassBars,
    AnomalyPanel,
    Demo,
    Promo,
    PanelTitle,
    ActiveFrame,
    InfoCard,
    BulletTime,
    Sound,
    Labels,
    /// The orange notice level (a device came back).
    Notice,
    /// Automatic framing of the 3D camera (rc5).
    Camera,
    /// Quality preset badge (rc5).
    Quality,
    /// Kiosk badge: the scene on screen and why (v0.11).
    Kiosk,
    /// Kiosk director camera: what it follows (v0.11).
    KioskCamera,
    /// Kiosk quiet hours: dimmed, muted (screen care, v0.11).
    QuietHours,
    /// Burn-in protection: the HUD shifts, unchanged boxes dim (screen
    /// care, v0.11).
    BurnIn,
}

impl Common {
    pub const ALL: [Common; 18] = [
        Common::Ticker,
        Common::ClassBars,
        Common::AnomalyPanel,
        Common::Demo,
        Common::Promo,
        Common::PanelTitle,
        Common::ActiveFrame,
        Common::InfoCard,
        Common::BulletTime,
        Common::Sound,
        Common::Labels,
        Common::Notice,
        Common::Camera,
        Common::Quality,
        Common::Kiosk,
        Common::KioskCamera,
        Common::QuietHours,
        Common::BurnIn,
    ];
}

pub fn common_item(section: Section, id: &str, icon: Icon, c: Common) -> LegendItem {
    LegendItem {
        section,
        title_key: format!("legend-{id}-title"),
        body_key: format!("legend-{id}-body"),
        icon,
        covers: vec![Element::Common(c as u8)],
    }
}

/// HUD entries shared by all scenes (the rain has its own wording for
/// some of them and calls [`panel_items`] only).
pub fn hud_items() -> Vec<LegendItem> {
    vec![
        common_item(Section::Hud, "rain-ticker", Icon::Ticker, Common::Ticker),
        common_item(Section::Hud, "rain-bars", Icon::Bars, Common::ClassBars),
        common_item(
            Section::Hud,
            "rain-anomaly-panel",
            Icon::Badge("!!"),
            Common::AnomalyPanel,
        ),
        common_item(
            Section::Hud,
            "rain-notice",
            Icon::Badge(crate::hud::NOTICE_MARK),
            Common::Notice,
        ),
        common_item(Section::Hud, "rain-demo", Icon::Badge("DEMO"), Common::Demo),
        common_item(Section::Hud, "quality", Icon::Badge("Q"), Common::Quality),
        common_item(
            Section::Hud,
            "rain-promo",
            Icon::Badge("PROMO"),
            Common::Promo,
        ),
    ]
}

/// Panels, info card and bullet time (M3), shared by all scenes.
pub fn panel_items() -> Vec<LegendItem> {
    vec![
        common_item(
            Section::Panels,
            "panel-title",
            Icon::Badge("1 ·"),
            Common::PanelTitle,
        ),
        common_item(
            Section::Panels,
            "panel-active",
            Icon::Frame,
            Common::ActiveFrame,
        ),
        common_item(Section::Panels, "info-card", Icon::Card, Common::InfoCard),
        common_item(
            Section::Panels,
            "bullet-time",
            Icon::Orbit,
            Common::BulletTime,
        ),
        common_item(Section::Hud, "sound", Icon::Badge("M"), Common::Sound),
        common_item(Section::Panels, "labels", Icon::Badge("Aa"), Common::Labels),
        common_item(Section::Panels, "camera", Icon::Orbit, Common::Camera),
        common_item(Section::Hud, "kiosk", Icon::Badge("KIOSK"), Common::Kiosk),
        common_item(
            Section::Panels,
            "kiosk-camera",
            Icon::Orbit,
            Common::KioskCamera,
        ),
        common_item(
            Section::Hud,
            "quiet",
            Icon::Badge("30 %"),
            Common::QuietHours,
        ),
        common_item(Section::Hud, "burnin", Icon::Frame, Common::BurnIn),
    ]
}

#[derive(Clone, Debug)]
pub struct LegendItem {
    pub section: Section,
    pub title_key: String,
    pub body_key: String,
    pub icon: Icon,
    pub covers: Vec<Element>,
}

/// Default camera pose of a 3D scene (SCENES 0: `camera_hint`). The
/// camera never moves on its own (SCENES 0.1/9); the camera director with
/// event-driven moves (SCENES 7.2) will start from this pose.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CameraHint {
    pub yaw: f32,
    pub pitch: f32,
    pub dist: f32,
    pub target: glam::Vec3,
}

impl CameraHint {
    pub fn cam(&self) -> crate::camera::OrbitCam {
        crate::camera::OrbitCam::new(self.yaw, self.pitch, self.dist, self.target)
    }
}

pub trait Scene {
    /// Message id of the scene name.
    fn name_key(&self) -> &'static str;
    /// Every object and effect the scene can show.
    fn legend(&self) -> Vec<LegendItem>;
    /// Default camera of a 3D scene (None: 2D scene).
    fn camera_hint(&self) -> Option<CameraHint> {
        None
    }
}

/// Check used by every scene's legend test: each element is covered and
/// every entry has its texts in every language.
#[cfg(test)]
pub fn assert_legend(items: &[LegendItem], all: &[Element]) {
    for e in all {
        assert!(covered(items, *e), "no legend entry for {e:?}");
    }
    for c in Common::ALL {
        assert!(
            covered(items, Element::Common(c as u8)),
            "no legend entry for {c:?}"
        );
    }
    for lang in crate::i18n::Lang::ALL {
        let ids = crate::i18n::ids(lang.source());
        for it in items {
            for k in [&it.title_key, &it.body_key] {
                assert!(ids.contains(k), "{} misses {k}", lang.code());
            }
        }
        for sec in Section::ALL {
            assert!(
                ids.contains(&sec.key().to_string()),
                "{} misses {}",
                lang.code(),
                sec.key()
            );
        }
    }
}

/// Entries for every traffic class colour (shared by scenes).
pub fn class_items() -> Vec<LegendItem> {
    VisualClass::ALL
        .iter()
        .map(|&vc| LegendItem {
            section: Section::Colors,
            title_key: format!("class-{}", vc.id()),
            body_key: format!("class-desc-{}", vc.id()),
            icon: Icon::Swatch(vc),
            covers: vec![Element::Class(vc)],
        })
        .collect()
}

pub fn covered(items: &[LegendItem], e: Element) -> bool {
    items.iter().any(|i| i.covers.contains(&e))
}
