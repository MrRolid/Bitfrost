//! Panels and layouts (SPEC 3.3, 5.5, 9.1): the window is split into panels
//! by a preset (1, 2, 1+2, 2x2, 3x3); every panel is a source + a scene +
//! its own camera. Panels hidden by the layout or by the full-screen zoom
//! are paused (their own clock stops), events they miss are not replayed.

use bitfrost_core::SourceInfo;

use crate::camera::BulletTime;
use crate::collider::Collider;
use crate::flocks::Flocks;
use crate::gpu::GpuCtx;
use crate::hud::TextBatch;
use crate::planetarium::Planetarium;
use crate::rain::RainSim;
use crate::renderer::{CameraGpu, Draw3d, GpuShared, NoDraw, Renderer, Viewport};
use crate::scene::{LegendItem, Scene};
use crate::topology::Topology;
use crate::trigram::Trigram;
use crate::waterfall::Waterfall;
use crate::yggdrasil::Yggdrasil;

/// Layout presets (key G).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Preset {
    One,
    Two,
    /// One large panel and two small ones.
    OnePlusTwo,
    Grid2,
    Grid3,
}

impl Preset {
    pub const ALL: [Preset; 5] = [
        Preset::One,
        Preset::Two,
        Preset::OnePlusTwo,
        Preset::Grid2,
        Preset::Grid3,
    ];

    pub fn id(self) -> &'static str {
        match self {
            Preset::One => "1",
            Preset::Two => "2",
            Preset::OnePlusTwo => "1+2",
            Preset::Grid2 => "2x2",
            Preset::Grid3 => "3x3",
        }
    }

    pub fn parse(s: &str) -> Option<Preset> {
        let s = s.trim().to_ascii_lowercase().replace('×', "x");
        Preset::ALL
            .into_iter()
            .find(|p| p.id() == s)
            .or(match s.as_str() {
                "3" => Some(Preset::OnePlusTwo),
                _ => None,
            })
    }

    pub fn count(self) -> usize {
        match self {
            Preset::One => 1,
            Preset::Two => 2,
            Preset::OnePlusTwo => 3,
            Preset::Grid2 => 4,
            Preset::Grid3 => 9,
        }
    }

    pub fn next(self) -> Preset {
        let i = Preset::ALL.iter().position(|&p| p == self).unwrap_or(0);
        Preset::ALL[(i + 1) % Preset::ALL.len()]
    }

    /// Panel rectangles in a `w`×`h` window (px, integer edges, 2 px gaps).
    pub fn rects(self, w: u32, h: u32) -> Vec<Viewport> {
        let (w, h) = (w.max(1) as f32, h.max(1) as f32);
        let gap = if self == Preset::One { 0.0 } else { 2.0 };
        // Fractions (x0, y0, x1, y1).
        let f: Vec<[f32; 4]> = match self {
            Preset::One => vec![[0.0, 0.0, 1.0, 1.0]],
            Preset::Two => vec![[0.0, 0.0, 0.5, 1.0], [0.5, 0.0, 1.0, 1.0]],
            Preset::OnePlusTwo => vec![
                [0.0, 0.0, 2.0 / 3.0, 1.0],
                [2.0 / 3.0, 0.0, 1.0, 0.5],
                [2.0 / 3.0, 0.5, 1.0, 1.0],
            ],
            Preset::Grid2 | Preset::Grid3 => {
                let n = if self == Preset::Grid2 { 2 } else { 3 };
                let mut v = Vec::new();
                for r in 0..n {
                    for c in 0..n {
                        let (n, r, c) = (n as f32, r as f32, c as f32);
                        v.push([c / n, r / n, (c + 1.0) / n, (r + 1.0) / n]);
                    }
                }
                v
            }
        };
        f.into_iter()
            .map(|[x0, y0, x1, y1]| {
                let l = (x0 * w).round() + if x0 > 0.0 { gap * 0.5 } else { 0.0 };
                let t = (y0 * h).round() + if y0 > 0.0 { gap * 0.5 } else { 0.0 };
                let r = (x1 * w).round() - if x1 < 1.0 { gap * 0.5 } else { 0.0 };
                let b = (y1 * h).round() - if y1 < 1.0 { gap * 0.5 } else { 0.0 };
                Viewport {
                    x: l,
                    y: t,
                    w: (r - l).max(1.0),
                    h: (b - t).max(1.0),
                }
            })
            .collect()
    }
}

/// Scenes a panel can show (keys 1-7).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SceneKind {
    Rain,
    Waterfall,
    Trigram,
    Planetarium,
    Collider,
    Yggdrasil,
    Flocks,
    Topology,
}

/// Scene names from SPEC 3.3 / SCENES that are planned but not built yet.
pub const LATER_SCENES: [&str; 5] = ["skyline", "tunnel", "bytemap", "orbit", "air"];

impl SceneKind {
    pub const ALL: [SceneKind; 8] = [
        SceneKind::Rain,
        SceneKind::Waterfall,
        SceneKind::Trigram,
        SceneKind::Planetarium,
        SceneKind::Collider,
        SceneKind::Yggdrasil,
        SceneKind::Flocks,
        SceneKind::Topology,
    ];

    pub fn id(self) -> &'static str {
        match self {
            SceneKind::Rain => "rain",
            SceneKind::Waterfall => "waterfall",
            SceneKind::Trigram => "trigram",
            SceneKind::Planetarium => "planetarium",
            SceneKind::Collider => "collider",
            SceneKind::Yggdrasil => "yggdrasil",
            SceneKind::Flocks => "flocks",
            SceneKind::Topology => "topology",
        }
    }

    pub fn name_key(self) -> &'static str {
        match self {
            SceneKind::Rain => "scene-rain",
            SceneKind::Waterfall => "scene-waterfall",
            SceneKind::Trigram => "scene-trigram",
            SceneKind::Planetarium => "scene-planetarium",
            SceneKind::Collider => "scene-collider",
            SceneKind::Yggdrasil => "scene-yggdrasil",
            SceneKind::Flocks => "scene-flocks",
            SceneKind::Topology => "scene-topology",
        }
    }

    /// Number key (1-based).
    pub fn key(self) -> u8 {
        SceneKind::ALL.iter().position(|&k| k == self).unwrap_or(0) as u8 + 1
    }

    pub fn from_key(n: u8) -> Option<SceneKind> {
        SceneKind::ALL.get((n as usize).checked_sub(1)?).copied()
    }

    /// Ok(kind), or Err(true) for a planned scene, Err(false) for unknown.
    pub fn parse(s: &str) -> Result<SceneKind, bool> {
        let s = s.trim().to_ascii_lowercase();
        match s.as_str() {
            "rain" => Ok(SceneKind::Rain),
            "waterfall" | "spectrogram" => Ok(SceneKind::Waterfall),
            "trigram" | "cube" => Ok(SceneKind::Trigram),
            "planetarium" | "planets" => Ok(SceneKind::Planetarium),
            "collider" | "collision" | "detector" => Ok(SceneKind::Collider),
            "yggdrasil" | "dns-tree" | "tree" => Ok(SceneKind::Yggdrasil),
            "flocks" | "birds" => Ok(SceneKind::Flocks),
            "topology" | "map" | "topo" | "table" => Ok(SceneKind::Topology),
            _ => Err(LATER_SCENES.contains(&s.as_str())),
        }
    }

    /// Default scene of the n-th panel (no configuration).
    pub fn default_for(i: usize) -> SceneKind {
        SceneKind::ALL[i % SceneKind::ALL.len()]
    }
}

/// One `[layout] panes` entry.
#[derive(Clone, Debug, PartialEq)]
pub struct PaneConfig {
    /// Source id / name; None or "all" = every source.
    pub source: Option<String>,
    pub scene: SceneKind,
}

/// `[layout]` of the config file (hot reloaded).
#[derive(Clone, Debug, PartialEq)]
pub struct LayoutConfig {
    pub preset: Preset,
    pub panes: Vec<PaneConfig>,
    /// `[[source]]` id -> interface / device name, to match pane sources
    /// against the running sources.
    pub aliases: Vec<(String, String)>,
}

impl Default for LayoutConfig {
    fn default() -> Self {
        LayoutConfig {
            preset: Preset::One,
            panes: Vec::new(),
            aliases: Vec::new(),
        }
    }
}

/// Which events a panel shows.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SourceSel {
    All,
    Id(u8),
    /// Configured source that is not running: the panel stays empty.
    Missing(String),
}

impl SourceSel {
    pub fn accepts(&self, source_id: u8) -> bool {
        match self {
            SourceSel::All => true,
            SourceSel::Id(i) => *i == source_id,
            SourceSel::Missing(_) => false,
        }
    }

    /// Resolve a configured name against the running sources.
    pub fn resolve(
        name: Option<&str>,
        sources: &[SourceInfo],
        aliases: &[(String, String)],
    ) -> Self {
        let Some(n) = name.map(str::trim).filter(|n| !n.is_empty()) else {
            return SourceSel::All;
        };
        if n.eq_ignore_ascii_case("all") || n == "*" {
            return SourceSel::All;
        }
        let matches = |want: &str| {
            sources.iter().find(|s| {
                s.name == want
                    || s.name.ends_with(&format!(":{want}"))
                    || s.name.ends_with(&format!("-{want}"))
            })
        };
        if let Some(s) = matches(n) {
            return SourceSel::Id(s.id);
        }
        if let Some((_, dev)) = aliases.iter().find(|(id, _)| id == n)
            && let Some(s) = matches(dev)
        {
            return SourceSel::Id(s.id);
        }
        SourceSel::Missing(n.to_string())
    }

    /// Next selection for key S: all, then every source, then all again.
    pub fn next(&self, sources: &[SourceInfo]) -> SourceSel {
        match self {
            SourceSel::All | SourceSel::Missing(_) => sources
                .first()
                .map_or(SourceSel::All, |s| SourceSel::Id(s.id)),
            SourceSel::Id(i) => {
                let pos = sources.iter().position(|s| s.id == *i);
                match pos.and_then(|p| sources.get(p + 1)) {
                    Some(s) => SourceSel::Id(s.id),
                    None => SourceSel::All,
                }
            }
        }
    }
}

/// Parse the `[layout]` and `[[source]]` parts of a config file. Returns
/// None when there is no `[layout]`, plus warnings (planned scenes fall
/// back to the rain).
pub fn parse_layout(text: &str) -> Result<(Option<LayoutConfig>, Vec<String>), String> {
    let root: toml::Table = text.parse().map_err(|e| format!("invalid TOML: {e}"))?;
    let mut warnings = Vec::new();
    let mut aliases = Vec::new();
    if let Some(v) = root.get("source") {
        let arr = v
            .as_array()
            .ok_or("[[source]] must be an array of tables")?;
        for s in arr {
            let t = s.as_table().ok_or("[[source]] entries must be tables")?;
            let id = t.get("id").and_then(|v| v.as_str());
            let dev = ["iface", "device", "connect"]
                .iter()
                .find_map(|k| t.get(*k).and_then(|v| v.as_str()));
            if let (Some(id), Some(dev)) = (id, dev) {
                aliases.push((id.to_string(), dev.to_string()));
            }
        }
    }
    let Some(l) = root.get("layout") else {
        return Ok((None, warnings));
    };
    let l = l.as_table().ok_or("[layout] must be a table")?;
    let mut cfg = LayoutConfig {
        aliases,
        ..LayoutConfig::default()
    };
    if let Some(p) = l.get("preset") {
        let s = p.as_str().ok_or("layout.preset must be a string")?;
        cfg.preset = Preset::parse(s)
            .ok_or_else(|| format!("layout.preset '{s}': known are 1, 2, 1+2, 2x2, 3x3"))?;
    }
    if let Some(panes) = l.get("panes") {
        let arr = panes.as_array().ok_or("layout.panes must be an array")?;
        for (i, pane) in arr.iter().enumerate() {
            let t = pane
                .as_table()
                .ok_or_else(|| format!("layout.panes[{i}] must be a table"))?;
            let scene = match t.get("scene").map(|v| v.as_str()) {
                None => SceneKind::default_for(i),
                Some(None) => return Err(format!("layout.panes[{i}].scene must be a string")),
                Some(Some(s)) => match SceneKind::parse(s) {
                    Ok(k) => k,
                    Err(true) => {
                        warnings.push(format!(
                            "layout.panes[{i}]: scene '{s}' is not implemented yet, showing rain"
                        ));
                        SceneKind::Rain
                    }
                    Err(false) => {
                        return Err(format!(
                            "layout.panes[{i}].scene '{s}': known are rain, waterfall, trigram, planetarium, collider, yggdrasil, flocks"
                        ));
                    }
                },
            };
            let source = match t.get("source") {
                None => None,
                Some(v) => Some(
                    v.as_str()
                        .ok_or_else(|| format!("layout.panes[{i}].source must be a string"))?
                        .to_string(),
                ),
            };
            cfg.panes.push(PaneConfig { source, scene });
        }
        if cfg.panes.len() > cfg.preset.count() {
            warnings.push(format!(
                "layout: {} panes for preset {} ({} panels), the rest is ignored",
                cfg.panes.len(),
                cfg.preset.id(),
                cfg.preset.count()
            ));
        }
    }
    Ok((Some(cfg), warnings))
}

pub enum SceneImpl {
    Rain(Box<RainSim>),
    Waterfall(Box<Waterfall>),
    Trigram(Box<Trigram>),
    Planetarium(Box<Planetarium>),
    Collider(Box<Collider>),
    Yggdrasil(Box<Yggdrasil>),
    Flocks(Box<Flocks>),
    Topology(Box<Topology>),
}

impl SceneImpl {
    pub fn kind(&self) -> SceneKind {
        match self {
            SceneImpl::Rain(_) => SceneKind::Rain,
            SceneImpl::Waterfall(_) => SceneKind::Waterfall,
            SceneImpl::Trigram(_) => SceneKind::Trigram,
            SceneImpl::Planetarium(_) => SceneKind::Planetarium,
            SceneImpl::Collider(_) => SceneKind::Collider,
            SceneImpl::Yggdrasil(_) => SceneKind::Yggdrasil,
            SceneImpl::Flocks(_) => SceneKind::Flocks,
            SceneImpl::Topology(_) => SceneKind::Topology,
        }
    }

    pub fn legend(&self) -> Vec<LegendItem> {
        match self {
            SceneImpl::Rain(s) => s.legend(),
            SceneImpl::Waterfall(s) => s.legend(),
            SceneImpl::Trigram(s) => s.legend(),
            SceneImpl::Planetarium(s) => s.legend(),
            SceneImpl::Collider(s) => s.legend(),
            SceneImpl::Yggdrasil(s) => s.legend(),
            SceneImpl::Flocks(s) => s.legend(),
            SceneImpl::Topology(s) => s.legend(),
        }
    }

    pub fn draw3d(&self) -> &dyn Draw3d {
        match self {
            SceneImpl::Rain(_) => &NoDraw,
            SceneImpl::Waterfall(s) => s.as_ref(),
            SceneImpl::Trigram(s) => s.as_ref(),
            SceneImpl::Planetarium(s) => s.as_ref(),
            SceneImpl::Collider(s) => s.as_ref(),
            SceneImpl::Yggdrasil(s) => s.as_ref(),
            SceneImpl::Flocks(s) => s.as_ref(),
            SceneImpl::Topology(s) => s.as_ref(),
        }
    }
}

pub struct Panel {
    /// "panel 2" – used in GPU labels.
    pub name: String,
    pub scene: SceneImpl,
    pub source: SourceSel,
    pub renderer: Renderer,
    pub vp: Viewport,
    pub bt: BulletTime,
    /// The panel's own simulation clock (stops while hidden or frozen).
    pub sim_time: f64,
    pub text: TextBatch,
    /// Camera of the last frame (labels, picking).
    pub camera: CameraGpu,
    /// Waterfall history kept while another scene is shown (rc5): the
    /// waterfall opens with the real last 60 s. None while it is shown.
    pub wf_bg: Option<Box<crate::waterfall::WfData>>,
    /// DNS messages of the last [`crate::yggdrasil::HISTORY_S`] (panel
    /// time, pick id, message), kept whatever the scene (rc9): the tree
    /// opens with what was asked instead of an empty panel.
    pub dns_hist: std::collections::VecDeque<(f64, u32, bitfrost_core::DnsSample)>,
    /// DNS tunnels the Watcher reported, kept like the DNS messages: the
    /// tree opens with the branch marked.
    pub tunnels: Vec<crate::yggdrasil::Tunnel>,
    /// Kiosk crossfade: the previous scene's renderer (its last frame is
    /// composited under the new scene) and the wall clock of the switch.
    pub fade_from: Option<(Renderer, f64)>,
}

impl Panel {
    pub fn new(
        ctx: &GpuCtx,
        shared: &std::sync::Arc<GpuShared>,
        index: usize,
        vp: Viewport,
        kind: SceneKind,
    ) -> Panel {
        let name = format!("panel {}", index + 1);
        let renderer = Renderer::new(ctx, shared.clone(), &name, vp.w as u32, vp.h as u32);
        let mut p = Panel {
            name,
            scene: SceneImpl::Rain(Box::default()),
            source: SourceSel::All,
            renderer,
            vp,
            bt: BulletTime::default(),
            sim_time: 0.0,
            text: TextBatch::new(),
            camera: CameraGpu::default(),
            wf_bg: Some(Box::default()),
            dns_hist: std::collections::VecDeque::new(),
            tunnels: Vec::new(),
            fade_from: None,
        };
        p.set_scene(ctx, kind);
        p
    }

    /// Remember one DNS message for a later switch to the tree.
    pub fn remember_dns(&mut self, now: f64, pid: u32, d: &bitfrost_core::DnsSample) {
        let h = &mut self.dns_hist;
        while h
            .front()
            .is_some_and(|(t, _, _)| now - t > crate::yggdrasil::HISTORY_S || *t > now)
            || h.len() >= crate::yggdrasil::HISTORY_MAX
        {
            h.pop_front();
        }
        h.push_back((now, pid, d.clone()));
    }

    /// An anomaly note: a DNS tunnel is kept and shown in the tree.
    pub fn tunnel_note(&mut self, text: &str, now: f64) {
        let Some(t) = crate::yggdrasil::tunnel_of(text, now) else {
            return;
        };
        self.tunnels.retain(|o| {
            now - o.seen < crate::yggdrasil::TUNNEL_HOLD_S
                && (&o.domain, &o.client) != (&t.domain, &t.client)
        });
        self.tunnels.push(t);
        if let SceneImpl::Yggdrasil(y) = &mut self.scene {
            y.on_note(text, now);
        }
    }

    /// Switch the scene; a new scene starts empty (nothing is replayed),
    /// except the waterfall's 60 s and the tree's DNS history. Returns the
    /// previous scene's renderer (dropped by the caller, or kept for a
    /// crossfade).
    pub fn set_scene(&mut self, ctx: &GpuCtx, kind: SceneKind) -> Renderer {
        let shared = self.renderer.shared.clone();
        let privacy = match &self.scene {
            SceneImpl::Rain(r) => r.privacy,
            _ => crate::ui::Privacy::Office,
        };
        if let SceneImpl::Waterfall(w) = &mut self.scene {
            self.wf_bg = Some(w.take_data());
        }
        self.scene = match kind {
            SceneKind::Rain => {
                let mut r = RainSim::new();
                r.privacy = privacy;
                r.layout(&self.renderer);
                SceneImpl::Rain(Box::new(r))
            }
            SceneKind::Waterfall => {
                let mut w = Waterfall::new(ctx, &shared);
                if let Some(d) = self.wf_bg.take() {
                    w.set_data(d);
                }
                SceneImpl::Waterfall(Box::new(w))
            }
            SceneKind::Trigram => SceneImpl::Trigram(Box::new(Trigram::new(ctx, &shared))),
            SceneKind::Planetarium => {
                SceneImpl::Planetarium(Box::new(Planetarium::new(ctx, &shared)))
            }
            SceneKind::Collider => SceneImpl::Collider(Box::new(Collider::new(ctx, &shared))),
            SceneKind::Yggdrasil => {
                let mut y = Yggdrasil::new(ctx, &shared);
                for (t, pid, d) in &self.dns_hist {
                    y.ingest(d, *pid, *t);
                }
                for t in &self.tunnels {
                    y.add_tunnel(t.clone());
                }
                SceneImpl::Yggdrasil(Box::new(y))
            }
            SceneKind::Flocks => SceneImpl::Flocks(Box::new(Flocks::new(ctx, &shared))),
            SceneKind::Topology => SceneImpl::Topology(Box::new(Topology::new(ctx, &shared))),
        };
        // Particles of the previous scene end with it.
        let old = std::mem::replace(
            &mut self.renderer,
            Renderer::new(ctx, shared, &self.name, self.vp.w as u32, self.vp.h as u32),
        );
        if let SceneImpl::Rain(r) = &mut self.scene {
            r.layout(&self.renderer);
        }
        self.bt = BulletTime::default();
        old
    }

    /// A panel narrower or lower than one pixel is not rendered.
    pub fn collapsed(&self) -> bool {
        self.vp.w < 1.0 || self.vp.h < 1.0
    }

    pub fn set_viewport(&mut self, ctx: &GpuCtx, vp: Viewport) {
        // The old frame of a crossfade has the old size.
        self.fade_from = None;
        self.vp = vp;
        self.renderer.resize(ctx, vp.w as u32, vp.h as u32);
        if let SceneImpl::Rain(r) = &mut self.scene {
            r.layout(&self.renderer);
        }
    }

    /// 3D camera of the scene (None for 2D scenes).
    pub fn orbit(&mut self) -> Option<&mut crate::camera::OrbitCam> {
        match &mut self.scene {
            SceneImpl::Rain(_) => None,
            SceneImpl::Waterfall(s) => Some(&mut s.cam),
            SceneImpl::Trigram(s) => Some(&mut s.cam),
            SceneImpl::Planetarium(s) => Some(&mut s.cam),
            SceneImpl::Collider(s) => Some(&mut s.cam),
            SceneImpl::Yggdrasil(s) => Some(&mut s.cam),
            SceneImpl::Flocks(s) => Some(&mut s.cam),
            SceneImpl::Topology(s) => Some(&mut s.cam),
        }
    }

    /// Automatic framing (rc5): the camera of a 3D scene that reports its
    /// content box fits that box into the panel, gliding only when the
    /// content changes.
    pub fn autoframe(&mut self, dt: f32) {
        if !self.frames_content() {
            return;
        }
        let b = self.content_bounds();
        let aspect = self.vp.w / self.vp.h.max(1.0);
        if let Some(c) = self.orbit() {
            c.fit(b, aspect, dt);
        }
    }

    /// Where the scene draws a subject of the kiosk director camera now
    /// (None: not drawn here, the camera shows the overview). The trigram
    /// cube, the waterfall and the collider have no hosts or flows at a
    /// place: always the overview.
    pub fn locate(&self, s: &crate::kiosk_cam::Subject) -> Option<glam::Vec3> {
        match &self.scene {
            SceneImpl::Planetarium(x) => x.locate(s),
            SceneImpl::Topology(x) => x.locate(s),
            SceneImpl::Flocks(x) => x.locate(s),
            SceneImpl::Yggdrasil(x) => x.locate(s),
            _ => None,
        }
    }

    /// Kiosk director camera: glide slowly toward `goal` (a real object the
    /// scene draws), or to the calm overview without one. A scene with
    /// automatic framing fits a box around the object into the panel; its
    /// first fit is always the overview, the starting pose.
    pub fn director_frame(&mut self, goal: Option<glam::Vec3>, dt: f32) {
        use crate::kiosk_cam::{FOLLOW_SHARE, GLIDE_S};
        let aspect = self.vp.w / self.vp.h.max(1.0);
        if self.frames_content() {
            let overview = self.content_bounds();
            let target = match (goal, overview) {
                (Some(p), Some((lo, hi))) => {
                    let r = ((hi - lo).max_element() * 0.5 * FOLLOW_SHARE).max(1e-3);
                    Some((p - glam::Vec3::splat(r), p + glam::Vec3::splat(r)))
                }
                _ => overview,
            };
            if let Some(c) = self.orbit() {
                if !c.fitting() {
                    c.fit(overview, aspect, dt);
                }
                c.fit_glide(target, aspect, dt, GLIDE_S);
            }
        } else if let Some(c) = self.orbit() {
            c.follow(goal, dt, GLIDE_S);
        }
    }

    /// The scene reports a content box (automatic framing).
    pub fn frames_content(&self) -> bool {
        matches!(
            self.scene,
            SceneImpl::Trigram(_)
                | SceneImpl::Yggdrasil(_)
                | SceneImpl::Flocks(_)
                | SceneImpl::Topology(_)
        )
    }

    /// World-space box of the scene's current content (None = empty or a
    /// scene without automatic framing).
    pub fn content_bounds(&self) -> Option<(glam::Vec3, glam::Vec3)> {
        match &self.scene {
            SceneImpl::Trigram(s) => s.content_bounds(),
            SceneImpl::Yggdrasil(s) => s.content_bounds(),
            SceneImpl::Flocks(s) => s.content_bounds(),
            SceneImpl::Topology(s) => s.content_bounds(),
            _ => None,
        }
    }

    /// The content box projected with the last frame's camera, panel px
    /// (x0, y0, x1, y1); None when empty or partly behind the eye.
    pub fn content_px(&self) -> Option<[f32; 4]> {
        let (lo, hi) = self.content_bounds()?;
        let mut r = [f32::MAX, f32::MAX, f32::MIN, f32::MIN];
        for i in 0..8 {
            let p = glam::Vec3::new(
                if i & 1 == 0 { lo.x } else { hi.x },
                if i & 2 == 0 { lo.y } else { hi.y },
                if i & 4 == 0 { lo.z } else { hi.z },
            );
            let c = self.camera.view_proj * p.extend(1.0);
            if c.w <= 1e-4 {
                return None;
            }
            let (x, y) = (
                (c.x / c.w * 0.5 + 0.5) * self.vp.w,
                (0.5 - c.y / c.w * 0.5) * self.vp.h,
            );
            r = [r[0].min(x), r[1].min(y), r[2].max(x), r[3].max(y)];
        }
        Some(r)
    }

    /// Camera for this frame.
    pub fn frame_camera(&self) -> CameraGpu {
        let aspect = self.vp.w / self.vp.h.max(1.0);
        match &self.scene {
            SceneImpl::Rain(_) => self.bt.camera_2d(self.vp.w, self.vp.h),
            SceneImpl::Waterfall(s) => s.cam.gpu(aspect, self.bt.angle),
            SceneImpl::Trigram(s) => s.cam.gpu(aspect, self.bt.angle),
            SceneImpl::Planetarium(s) => s.cam.gpu(aspect, self.bt.angle),
            SceneImpl::Collider(s) => s.cam.gpu(aspect, self.bt.angle),
            SceneImpl::Yggdrasil(s) => s.cam.gpu(aspect, self.bt.angle),
            SceneImpl::Flocks(s) => s.cam.gpu(aspect, self.bt.angle),
            SceneImpl::Topology(s) => s.cam.gpu(aspect, self.bt.angle),
        }
    }
}

/// The example configuration, compiled in (`bitfrost diag` checks it;
/// packages also ship it as a file).
pub const EXAMPLE_CONFIG: &str = include_str!("../../../config/bitfrost.example.toml");

#[cfg(test)]
mod tests {
    use super::*;
    use bitfrost_core::SourceKind;

    #[test]
    fn presets_tile_the_window() {
        for p in Preset::ALL {
            let r = p.rects(1600, 900);
            assert_eq!(r.len(), p.count(), "{p:?}");
            let area: f32 = r.iter().map(|v| v.w * v.h).sum();
            assert!(
                area <= 1600.0 * 900.0 && area > 1600.0 * 900.0 * 0.98,
                "{p:?} {area}"
            );
            assert_eq!(Preset::parse(p.id()), Some(p));
        }
        assert_eq!(Preset::Grid3.next(), Preset::One);
        assert_eq!(Preset::parse("2×2"), Some(Preset::Grid2));
    }

    #[test]
    fn scenes_by_name_and_key() {
        assert_eq!(SceneKind::parse("Waterfall"), Ok(SceneKind::Waterfall));
        assert_eq!(SceneKind::parse("skyline"), Err(true));
        assert_eq!(SceneKind::parse("tetris"), Err(false));
        assert_eq!(SceneKind::from_key(3), Some(SceneKind::Trigram));
        assert_eq!(SceneKind::Trigram.key(), 3);
        assert_eq!(SceneKind::from_key(4), Some(SceneKind::Planetarium));
        assert_eq!(SceneKind::from_key(5), Some(SceneKind::Collider));
        assert_eq!(SceneKind::from_key(6), Some(SceneKind::Yggdrasil));
        assert_eq!(SceneKind::from_key(7), Some(SceneKind::Flocks));
        assert_eq!(SceneKind::from_key(8), Some(SceneKind::Topology));
        assert_eq!(SceneKind::from_key(9), None);
        assert_eq!(SceneKind::parse("map"), Ok(SceneKind::Topology));
        assert_eq!(SceneKind::parse("birds"), Ok(SceneKind::Flocks));
        assert_eq!(SceneKind::parse("collision"), Ok(SceneKind::Collider));
        assert_eq!(SceneKind::Planetarium.key(), 4);
    }

    #[test]
    fn layout_parses_from_the_example_config() {
        let text = include_str!("../../../config/bitfrost.example.toml");
        let (cfg, warnings) = parse_layout(text).unwrap();
        let cfg = cfg.unwrap();
        assert_eq!(cfg.preset, Preset::Grid2);
        assert_eq!(cfg.panes.len(), 4);
        assert!(warnings.is_empty(), "{warnings:?}");
        assert!(cfg.aliases.iter().any(|(id, _)| id == "lan"));
        assert!(parse_layout("[layout]\npreset = \"4x4\"\n").is_err());
        assert!(parse_layout("[layout]\npanes = [{ scene = \"tetris\" }]\n").is_err());
        let (c, w) = parse_layout("[layout]\npanes = [{ scene = \"skyline\" }]\n").unwrap();
        assert_eq!(c.unwrap().panes[0].scene, SceneKind::Rain);
        assert_eq!(w.len(), 1);
        assert_eq!(parse_layout("").unwrap().0, None);
    }

    #[test]
    fn sources_resolve_by_name_alias_or_stay_missing() {
        let src = vec![
            SourceInfo {
                id: 0,
                name: "demo-lan".into(),
                kind: SourceKind::Demo,
            },
            SourceInfo {
                id: 1,
                name: "demo-nvme0n1".into(),
                kind: SourceKind::Demo,
            },
        ];
        let al = vec![("disk".to_string(), "nvme0n1".to_string())];
        assert_eq!(SourceSel::resolve(None, &src, &al), SourceSel::All);
        assert_eq!(SourceSel::resolve(Some("lan"), &src, &al), SourceSel::Id(0));
        assert_eq!(
            SourceSel::resolve(Some("disk"), &src, &al),
            SourceSel::Id(1)
        );
        assert_eq!(
            SourceSel::resolve(Some("wifi"), &src, &al),
            SourceSel::Missing("wifi".into())
        );
        assert_eq!(SourceSel::All.next(&src), SourceSel::Id(0));
        assert_eq!(SourceSel::Id(1).next(&src), SourceSel::All);
        assert!(!SourceSel::Missing("x".into()).accepts(0));
    }
}
