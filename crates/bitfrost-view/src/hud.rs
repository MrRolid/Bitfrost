//! HUD overlay (SPEC 3.3/7): source name, pps, Mbit/s, class ratio bar,
//! a terminal-style "typed" ticker of decoded strings and the anomaly log,
//! the F3 performance overlay (SPEC 6), the corner hint, the help overlay
//! (? / F1), the legend of the active panel's scene (L), panel titles and
//! the active-panel frame, the info card (click) and short toasts. Every
//! text comes from the language files and every identifier goes through
//! [`Ui`] (privacy / promo).

use std::collections::VecDeque;

use bitfrost_core::watch::{self, Severity};
use bitfrost_core::{CounterSnapshot, Palette, StrKind, StringEvent, VisualClass};

use crate::font::{Atlas, EM_FRAC, is_wide, text_cols};
use crate::i18n::Lang;
use crate::scene::{GlyphSample, Icon, LeafIcon, LegendItem, Section};
use crate::types::{ShapeGpu, ShapeKind, SparkGpu, TextItem, scale_mode, shape_flags};
use crate::ui::{Privacy, Ui};

/// Horizontal advance of a half-width glyph relative to the quad size.
pub const ADV: f32 = EM_FRAC * 0.5;

pub struct TextBatch {
    pub items: Vec<TextItem>,
    /// When set, every drawn string is also recorded (promo leak test).
    pub record: Option<Vec<String>>,
    /// Boxes of the labels drawn this frame (panel px; overlap tests).
    pub label_boxes: Vec<[f32; 4]>,
}

impl TextBatch {
    pub fn new() -> TextBatch {
        TextBatch {
            items: Vec::with_capacity(4096),
            record: None,
            label_boxes: Vec::new(),
        }
    }

    pub fn clear(&mut self) {
        self.items.clear();
        self.label_boxes.clear();
    }

    /// Draw `s` with its top-left corner at (x, y); returns the end x.
    /// Wide (CJK) characters take two columns.
    pub fn text(
        &mut self,
        atlas: &Atlas,
        x: f32,
        y: f32,
        size: f32,
        color: [f32; 4],
        s: &str,
    ) -> f32 {
        if let Some(r) = &mut self.record
            && !s.is_empty()
        {
            r.push(s.to_string());
        }
        let adv = size * ADV;
        let mut cx = x;
        for ch in s.chars() {
            let wide = is_wide(ch);
            if ch != ' ' && ch != '\u{3000}' {
                let qx = if wide { cx + adv * 0.5 } else { cx };
                self.items.push(TextItem {
                    rect: [qx, y, size, size],
                    color,
                    info: [atlas.glyph(ch) as f32, 0.0, 0.0, 1.0],
                });
            }
            cx += if wide { 2.0 * adv } else { adv };
        }
        cx
    }

    /// A raw atlas glyph (rain samples in the legend).
    pub fn glyph(&mut self, g: u16, x: f32, y: f32, size: f32, color: [f32; 4]) {
        self.items.push(TextItem {
            rect: [x, y, size, size],
            color,
            info: [g as f32, 0.0, 0.0, 1.0],
        });
    }

    pub fn rect(&mut self, x: f32, y: f32, w: f32, h: f32, color: [f32; 4]) {
        self.items.push(TextItem {
            rect: [x, y, w, h],
            color,
            info: [0.0, 1.0, 0.0, 0.0],
        });
    }

    /// A rectangle with rounded corners of radius `r` (px).
    pub fn rounded(&mut self, x: f32, y: f32, w: f32, h: f32, r: f32, color: [f32; 4]) {
        self.items.push(TextItem {
            rect: [x, y, w, h],
            color,
            info: [0.0, 2.0, r, 0.0],
        });
    }
}

impl Default for TextBatch {
    fn default() -> Self {
        Self::new()
    }
}

/// Smoothed rates derived from the exact counters.
#[derive(Default)]
pub struct Stats {
    last: Option<(f64, CounterSnapshot)>,
    pub pps: f32,
    pub mbit: f32,
    pub iops: f32,
    pub disk_mbs: f32,
    pub events_s: f32,
    pub strings_s: f32,
    pub class_rate: [f32; VisualClass::COUNT],
    pub dropped: u64,
    /// Dropped by the kernel capture ring (live capture only).
    pub cap_dropped: u64,
    pub fps: f32,
    pub cpu_ms: f32,
    pub drained: u32,
}

impl Stats {
    pub fn update_counters(&mut self, now: f64, snap: CounterSnapshot) {
        self.dropped = snap.events_dropped;
        self.cap_dropped = snap.capture_dropped;
        let Some((t0, s0)) = self.last else {
            self.last = Some((now, snap));
            return;
        };
        let dt = now - t0;
        if dt < 0.25 {
            return;
        }
        let a = if self.events_s == 0.0 { 1.0 } else { 0.35 };
        let rate = |new: u64, old: u64| (new.saturating_sub(old) as f64 / dt) as f32;
        let mix = |old: f32, new: f32| old + (new - old) * a;
        self.pps = mix(self.pps, rate(snap.net_packets, s0.net_packets));
        self.mbit = mix(self.mbit, rate(snap.net_bytes, s0.net_bytes) * 8.0 / 1e6);
        self.iops = mix(self.iops, rate(snap.disk_ops, s0.disk_ops));
        self.disk_mbs = mix(self.disk_mbs, rate(snap.disk_bytes, s0.disk_bytes) / 1e6);
        self.events_s = mix(self.events_s, rate(snap.events_total, s0.events_total));
        self.strings_s = mix(self.strings_s, rate(snap.strings_total, s0.strings_total));
        for i in 0..VisualClass::COUNT {
            self.class_rate[i] = mix(
                self.class_rate[i],
                rate(snap.class_bytes[i], s0.class_bytes[i]),
            );
        }
        self.last = Some((now, snap));
    }

    pub fn frame(&mut self, wall_dt: f64, cpu_ms: f32) {
        if wall_dt > 0.0 {
            let fps = (1.0 / wall_dt) as f32;
            self.fps = if self.fps == 0.0 {
                fps
            } else {
                self.fps * 0.93 + fps * 0.07
            };
        }
        self.cpu_ms = if self.cpu_ms == 0.0 {
            cpu_ms
        } else {
            self.cpu_ms * 0.9 + cpu_ms * 0.1
        };
    }
}

struct TickerLine {
    tag: StrKind,
    /// Probe text with markup (rendered on every language / privacy change).
    raw: String,
    shown: String,
    len: usize,
    vclass: VisualClass,
    /// A notice (orange) rather than the class colour.
    notice: bool,
    typed: f32,
}

/// One incident in the anomaly box: repeats of the same incident update
/// its line (counter, evidence) instead of adding lines.
struct AnomalyLine {
    /// Watcher incident id (0: a line without evidence).
    id: u32,
    /// When the incident was first shown (HUD clock).
    clock: f64,
    /// Its latest note.
    last_clock: f64,
    /// The latest note (summary + evidence trailer).
    raw: String,
    shown: String,
    sev: Severity,
    occurrences: u32,
}

/// The anomaly box stays enlarged this long after an alert.
pub const ALERT_ENLARGE_S: f64 = 8.0;
const ANOMALY_LINES: usize = 12;

/// Marker of the notice level (also its legend badge).
pub const NOTICE_MARK: &str = "◆";
/// The notice level's own colour (orange), between info and warn.
pub const NOTICE_RGB: [f32; 3] = [1.0, 0.6, 0.18];

/// Severity marker of an anomaly line.
pub fn severity_mark(sev: Severity) -> &'static str {
    match sev {
        Severity::Info => "○",
        Severity::Notice => NOTICE_MARK,
        Severity::Warn => "●",
        Severity::Alert => "▲",
    }
}

/// Everything the HUD needs to know about the rest of the viewer.
pub struct HudInfo<'a> {
    pub source: &'a str,
    pub sources: &'a [String],
    pub frozen: bool,
    pub flows: usize,
    pub show_hud: bool,
    pub show_overlay: bool,
    pub show_help: bool,
    pub show_legend: bool,
    pub adapter: &'a str,
    pub resolution: (u32, u32),
    pub present: &'a str,
    pub gpu_ms: Option<f32>,
    pub particles: (u32, u32, u32),
    pub dropped_spawns: u64,
    pub post: crate::renderer::PostSettings,
    pub clock: f64,
    pub time: f32,
    /// Sound state, already translated (empty = no sound device in use).
    pub audio: &'a str,
    /// The source is the synthetic generator (SCENES 0.1/10: marked DEMO).
    pub demo: bool,
    /// Staged phase of the demo timeline, translated (empty = none).
    pub demo_phase: &'a str,
    /// Sound sampling (1:N of the note-worthy events played), 1 = all.
    pub sound_sampling: u32,
    /// Sampling of the packet shapes and of the TCP control shapes (1:N).
    pub sampling: (u32, u32),
    /// Message id of the active scene name and its legend.
    pub scene_key: &'a str,
    pub legend: &'a [LegendItem],
    /// Seconds since the last language switch (shows the new language).
    pub lang_switched: f64,
    /// Visible panels (window px).
    pub panels: &'a [PanelHud],
    /// More than one panel on screen (frames and titles).
    pub multi: bool,
    /// Open info card.
    pub card: Option<CardHud<'a>>,
    /// Short message after a key (layout, source, filter...).
    pub toast: Option<&'a str>,
    /// GPU memory line for the F3 overlay ("VRAM targets 93.4 MB, …").
    pub vram: &'a str,
    /// Out-of-memory degradation, translated (empty = full quality).
    pub gpu_warn: &'a str,
    /// Quality preset badge (empty at High unless lowered).
    pub quality: &'a str,
    /// Capture mode and why, translated (key help; empty = not shown).
    pub mode: &'a str,
    /// Kiosk mode: the scene on screen and why, translated (empty = not
    /// in kiosk mode).
    pub kiosk: &'a str,
    /// Burn-in protection (kiosk mode): the HUD's shift this frame in px
    /// (None = off: no shift, no dimming of unchanged boxes).
    pub burn: Option<[f32; 2]>,
    /// Brightness of the HUD (quiet hours; 1 = normal).
    pub brightness: f32,
}

/// A panel as the HUD sees it.
#[derive(Clone, Debug)]
pub struct PanelHud {
    /// x, y, w, h in window px.
    pub rect: [f32; 4],
    /// "2 · Waterfall · all sources".
    pub title: String,
    /// Scene status line (may be empty).
    pub status: String,
    pub active: bool,
    /// Bullet time circles around this panel.
    pub frozen: bool,
}

/// The info card (SCENES 7.3).
#[derive(Clone, Copy, Debug)]
pub struct CardHud<'a> {
    /// Click position (window px).
    pub at: (f32, f32),
    pub lines: &'a [(String, String)],
    /// Some panel shows the trigram cube (hint: V = only this flow).
    pub trigram_hint: bool,
    /// The evidence of an anomaly (not a flow).
    pub anomaly: bool,
    /// The card shows a LAN device (hint: N = name it).
    pub device: bool,
    /// Naming it right now (hint: Enter saves, Esc cancels).
    pub naming: bool,
}

/// Legend icons drawn by the scene shaders.
#[derive(Default)]
pub struct IconBatch {
    pub shapes: Vec<ShapeGpu>,
    pub sparks: Vec<SparkGpu>,
}

impl IconBatch {
    pub fn clear(&mut self) {
        self.shapes.clear();
        self.sparks.clear();
    }
}

pub struct Hud {
    ticker: VecDeque<TickerLine>,
    anomalies: VecDeque<AnomalyLine>,
    /// HUD clock of the last new alert (enlarged anomaly box).
    alert_clock: Option<f64>,
    palette: Palette,
    key: (Lang, Privacy),
    /// Boxes placed by the last [`Hud::build`] (name, x, y, w, h): HUD
    /// panel, F3 overlay, badges, ticker, anomaly log, panel titles. They
    /// never overlap (checked by a test).
    pub boxes: std::cell::RefCell<Vec<(String, [f32; 4])>>,
    /// Rows of the anomaly box placed by the last build (rect, incident id).
    anomaly_rows: std::cell::RefCell<Vec<([f32; 4], u32)>>,
    /// Burn-in protection: when each box last changed.
    dimmer: std::cell::RefCell<crate::burnin::Dimmer>,
}

fn overlaps(a: [f32; 4], b: [f32; 4]) -> bool {
    a[0] < b[0] + b[2] && b[0] < a[0] + a[2] && a[1] < b[1] + b[3] && b[1] < a[1] + a[3]
}

const TICKER_LINES: usize = 8;

/// Message id of a ticker tag (ids are lower case, the anomaly tag is not).
pub(crate) fn tag_id(k: StrKind) -> String {
    format!("tag-{}", k.tag().to_ascii_lowercase())
}

fn lin(vc: VisualClass, p: &Palette, a: f32) -> [f32; 4] {
    let l = p.color(vc).linear();
    [l[0], l[1], l[2], a]
}

/// Group thousands with a thin space: 12 345.
pub fn group(n: u64) -> String {
    let s = n.to_string();
    let mut out = String::with_capacity(s.len() + s.len() / 3);
    for (i, ch) in s.chars().enumerate() {
        if i > 0 && (s.len() - i).is_multiple_of(3) {
            out.push(' ');
        }
        out.push(ch);
    }
    out
}

/// First `cols` text columns of `s`.
pub fn take_cols(s: &str, cols: usize) -> String {
    let mut n = 0;
    let mut out = String::new();
    for c in s.chars() {
        let w = if is_wide(c) { 2 } else { 1 };
        if n + w > cols {
            break;
        }
        n += w;
        out.push(c);
    }
    out
}

/// Word wrap to `cols` columns; words longer than a line (and CJK text,
/// which has no spaces) are broken by characters.
pub fn wrap(s: &str, cols: usize) -> Vec<String> {
    let cols = cols.max(4);
    let mut lines = Vec::new();
    let mut line = String::new();
    let mut n = 0usize;
    for word in s.split(' ') {
        let wn = text_cols(word);
        if n > 0 && n + 1 + wn <= cols {
            line.push(' ');
            line.push_str(word);
            n += 1 + wn;
            continue;
        }
        if n > 0 && wn <= cols {
            lines.push(std::mem::take(&mut line));
            line.push_str(word);
            n = wn;
            continue;
        }
        // Break by characters (continuing the current line).
        if n > 0 {
            line.push(' ');
            n += 1;
        }
        for c in word.chars() {
            let w = if is_wide(c) { 2 } else { 1 };
            if n + w > cols {
                lines.push(std::mem::take(&mut line));
                n = 0;
            }
            line.push(c);
            n += w;
        }
    }
    if !line.is_empty() {
        lines.push(line);
    }
    lines
}

fn stealth_bar(n: usize) -> String {
    "▒".repeat(n.min(24))
}

impl Hud {
    pub fn new() -> Hud {
        Hud {
            ticker: VecDeque::new(),
            anomalies: VecDeque::new(),
            alert_clock: None,
            palette: Palette::default(),
            key: (Lang::En, Privacy::Office),
            boxes: std::cell::RefCell::new(Vec::new()),
            anomaly_rows: std::cell::RefCell::new(Vec::new()),
            dimmer: std::cell::RefCell::new(crate::burnin::Dimmer::default()),
        }
    }

    fn show(ui: &Ui, raw: &str) -> String {
        if ui.privacy.hides() {
            stealth_bar(bitfrost_core::markup::plain(raw).chars().count())
        } else {
            ui.render(raw)
        }
    }

    /// Re-render the stored lines after a language or privacy change.
    pub fn sync(&mut self, ui: &Ui) {
        let key = (ui.i18n.lang(), ui.privacy);
        if key == self.key {
            return;
        }
        self.key = key;
        for l in self.ticker.iter_mut() {
            l.shown = Self::show(ui, &l.raw);
            let old = l.len;
            l.len = l.shown.chars().count();
            if l.typed >= old as f32 {
                l.typed = l.len as f32;
            }
            l.typed = l.typed.min(l.len as f32);
        }
        for a in self.anomalies.iter_mut() {
            a.shown = Self::show(ui, &a.raw);
        }
    }

    /// The incident under a click on the anomaly box: the clicked line, or
    /// the newest one for a click elsewhere in the box.
    pub fn anomaly_at(&self, x: f32, y: f32) -> Option<u32> {
        let inside = |r: [f32; 4]| x >= r[0] && x < r[0] + r[2] && y >= r[1] && y < r[1] + r[3];
        let rows = self.anomaly_rows.borrow();
        if let Some((_, id)) = rows.iter().find(|(r, id)| *id != 0 && inside(*r)) {
            return Some(*id);
        }
        let in_box = self
            .boxes
            .borrow()
            .iter()
            .any(|(n, r)| n == "anomalies" && inside(*r));
        if in_box {
            return rows.iter().map(|r| r.1).find(|&id| id != 0);
        }
        None
    }

    /// Ids of the incidents in the box, newest first.
    pub fn anomaly_ids(&self) -> Vec<u32> {
        self.anomalies
            .iter()
            .map(|a| a.id)
            .filter(|&i| i != 0)
            .collect()
    }

    /// Severity of the newest note of an incident.
    pub fn anomaly_severity(&self, id: u32) -> Option<Severity> {
        self.anomalies.iter().find(|a| a.id == id).map(|a| a.sev)
    }

    /// The info card of an incident: detector, severity, the matched rule
    /// in plain words, when, how many packets, and the evidence; every
    /// identifier goes through [`Ui`] (stealth hides, promo fakes).
    pub fn anomaly_card(&self, id: u32, ui: &Ui) -> Option<Vec<(String, String)>> {
        let a = self.anomalies.iter().find(|a| a.id == id)?;
        let n = watch::decode(&a.raw)?;
        let value = |v: &str| {
            if ui.privacy.hides() && v.contains(bitfrost_core::markup::START) {
                stealth_bar(bitfrost_core::markup::plain(v).chars().count().min(8))
            } else {
                ui.render(v)
            }
        };
        let when = |c: f64| format!("t+{}", crate::infocard::duration(c));
        let span = n.last_ns.saturating_sub(n.first_ns) as f64 * 1e-9;
        let mut v = vec![
            (ui.t("card-anomaly"), Self::show(ui, n.summary)),
            (
                ui.t("card-detector"),
                ui.t(&format!("watch-det-{}", n.det.key())),
            ),
            (
                ui.t("card-severity"),
                format!(
                    "{} {}",
                    severity_mark(n.sev),
                    ui.t(&format!("watch-sev-{}", n.sev.key()))
                ),
            ),
            (ui.t("card-rule"), ui.t(&format!("watch-rule-{}", n.rule))),
            (
                ui.t("card-seen"),
                ui.ta(
                    "card-seen-value",
                    &[
                        ("first", when(a.clock).as_str().into()),
                        ("last", when(a.last_clock).as_str().into()),
                        ("span", crate::infocard::duration(span).as_str().into()),
                    ],
                ),
            ),
            (
                ui.t("card-anomaly-packets"),
                ui.ta(
                    "card-anomaly-packets-value",
                    &[
                        ("packets", n.packets.into()),
                        ("times", n.occurrences.into()),
                    ],
                ),
            ),
        ];
        for (k, val) in &n.fields {
            v.push((ui.t(&format!("watch-field-{k}")), value(val)));
        }
        Some(v)
    }

    pub fn push_string(&mut self, s: &StringEvent, clock: f64, ui: &Ui) {
        self.sync(ui);
        let shown = Self::show(ui, &s.text);
        if s.kind == StrKind::Anomaly {
            let note = watch::decode(&s.text);
            let (id, sev, occurrences, new) =
                note.as_ref().map_or((0, Severity::Warn, 1, true), |n| {
                    (n.id, n.sev, n.occurrences, n.new)
                });
            let pos = (id != 0)
                .then(|| self.anomalies.iter().position(|a| a.id == id))
                .flatten();
            match pos {
                Some(i) => {
                    let mut a = self.anomalies.remove(i).expect("index");
                    a.raw = s.text.clone();
                    a.shown = shown.clone();
                    a.sev = sev;
                    a.occurrences = occurrences;
                    a.last_clock = clock;
                    // A new occurrence comes to the top; an update stays.
                    if new {
                        self.anomalies.push_front(a);
                    } else {
                        self.anomalies.insert(i, a);
                    }
                }
                None => {
                    self.anomalies.push_front(AnomalyLine {
                        id,
                        clock,
                        last_clock: clock,
                        raw: s.text.clone(),
                        shown: shown.clone(),
                        sev,
                        occurrences,
                    });
                    self.anomalies.truncate(ANOMALY_LINES);
                }
            }
            if new && sev == Severity::Alert {
                self.alert_clock = Some(clock);
            }
            // Info and updates live in the anomaly box only; a notice is
            // also written to the event log (the ticker).
            if !new || sev < Severity::Notice {
                return;
            }
        }
        self.ticker.push_back(TickerLine {
            tag: s.kind,
            raw: s.text.clone(),
            len: shown.chars().count(),
            shown,
            vclass: s.vclass,
            notice: s.kind == StrKind::Anomaly
                && watch::peek(&s.text).is_some_and(|(sev, _)| sev == Severity::Notice),
            typed: 0.0,
        });
        // Bound the backlog: drop the oldest untyped lines first.
        while self.ticker.len() > 48 {
            self.ticker.pop_front();
        }
    }

    /// Advance the typing animation.
    pub fn tick(&mut self, dt: f64) {
        let backlog = self
            .ticker
            .iter()
            .filter(|l| l.typed < l.len as f32)
            .count();
        let cps = 55.0 * (1.0 + backlog as f32 * 0.6);
        let mut budget = cps * dt as f32;
        for l in self.ticker.iter_mut() {
            let n = l.len as f32;
            if l.typed >= n {
                continue;
            }
            let step = budget.min(n - l.typed);
            l.typed += step;
            budget -= step;
            if budget <= 0.0 {
                break;
            }
        }
        // Keep only the lines that can be on screen plus the queue.
        while self.ticker.len() > TICKER_LINES
            && self.ticker[0].typed >= self.ticker[0].len as f32
            && self
                .ticker
                .iter()
                .skip(1)
                .take(TICKER_LINES)
                .all(|l| l.typed > 0.0)
        {
            self.ticker.pop_front();
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub fn build(
        &self,
        out: &mut TextBatch,
        icons: &mut IconBatch,
        atlas: &Atlas,
        stats: &Stats,
        info: &HudInfo<'_>,
        ui: &Ui,
    ) {
        let first_item = out.items.len();
        let (w, h) = (info.resolution.0 as f32, info.resolution.1 as f32);
        let s = (h / 1080.0).clamp(0.6, 3.0);
        let m = 18.0 * s;
        let fs = 22.0 * s;
        let lh = fs * 0.95;
        let adv = fs * ADV;
        let base = [0.78, 0.95, 0.82, 0.95];
        let dim = [0.45, 0.62, 0.5, 0.9];
        let panel = [0.0, 0.012, 0.006, 0.62];
        let p = &self.palette;
        let cols = |t: &str| text_cols(t) as f32;
        // An open overlay replaces the HUD (the PROMO marker stays).
        let overlay_open = info.show_legend || info.show_help;
        let show_hud = info.show_hud && !overlay_open;
        let mut boxes: Vec<(String, [f32; 4])> = Vec::new();
        // Clickable anomaly rows exist only while the box is drawn.
        self.anomaly_rows.borrow_mut().clear();
        let hud_box = [m, m, (68.0 * adv + 2.0 * m).min(w - 2.0 * m), lh * 5.3 + m];
        if show_hud {
            boxes.push(("hud".into(), hud_box));
        }

        // --- top-right: F3 overlay, on its own dark box; below the HUD
        // panel when the window is too narrow for both side by side ---
        if info.show_overlay && !overlay_open {
            let lines = f3_lines(info, stats, ui);
            let ofs = fs * 0.9;
            let oadv = ofs * ADV;
            let olh = lh * 0.95;
            let want =
                lines.iter().map(|l| text_cols(l)).max().unwrap_or(10) as f32 * oadv + m * 1.4;
            let oh = olh * lines.len() as f32 + m;
            let beside = w - m - (hud_box[0] + hud_box[2] + m);
            let (ox, oy, ow) = if !show_hud || want <= beside {
                let ow = want.min(w - 2.0 * m);
                (w - m - ow, m, ow)
            } else if beside >= w * 0.3 {
                (w - m - beside, m, beside)
            } else {
                let ow = want.min(w - 2.0 * m);
                (w - m - ow, hud_box[1] + hud_box[3] + m * 0.5, ow)
            };
            out.rect(ox, oy, ow, oh, [0.0, 0.0, 0.0, 0.86]);
            out.rect(ox, oy, ow, 1.5, [0.35, 0.6, 0.45, 0.8]);
            let max_cols = ((ow - m * 1.4) / oadv) as usize;
            for (i, l) in lines.iter().enumerate() {
                out.text(
                    atlas,
                    ox + m * 0.7,
                    oy + m * 0.5 + olh * i as f32,
                    ofs,
                    [0.85, 1.0, 0.9, 1.0],
                    &take_cols(l, max_cols),
                );
            }
            boxes.push(("f3".into(), [ox, oy, ow, oh]));
        }

        // Corner hint (hidden together with the HUD).
        let hfs = fs * 0.72;
        let hint_h = if show_hud { hfs * 1.5 } else { 0.0 };
        if show_hud {
            let hint = ui.t("hud-corner-hint");
            let hw = cols(&hint) * hfs * ADV;
            out.text(
                atlas,
                w - m - hw,
                h - m * 0.5 - hfs,
                hfs,
                [0.5, 0.66, 0.55, 0.7],
                &hint,
            );
        }

        if show_hud {
            // --- top-left: source + rates + ratio bar ---
            let pw = hud_box[2];
            let ph = hud_box[3];
            out.rect(m, m, pw, ph, panel);
            let x0 = m * 1.6;
            let mut y = m * 1.3;
            let big = fs * 1.25;
            let mut x = out.text(
                atlas,
                x0,
                y - fs * 0.15,
                big,
                lin(VisualClass::Plain, p, 1.0),
                "BITFROST",
            );
            x += adv;
            x = out.text(
                atlas,
                x,
                y,
                fs,
                base,
                &format!("› {}", ui.plain(info.source)),
            );
            if !info.sources.is_empty() {
                let list: Vec<String> = info.sources.iter().map(|s| ui.plain(s)).collect();
                let room = ((pw + m - x) / adv).max(0.0) as usize;
                let t = take_cols(&format!("[{}]", list.join(", ")), room.saturating_sub(1));
                out.text(atlas, x + adv, y, fs, dim, &t);
            }
            y += lh * 1.25;
            let net = ui.ta(
                "hud-net-line",
                &[
                    (
                        "pps",
                        format!("{:>9}", group(stats.pps.round() as u64))
                            .as_str()
                            .into(),
                    ),
                    ("mbit", format!("{:>8.1}", stats.mbit).as_str().into()),
                    (
                        "iops",
                        format!("{:>7}", group(stats.iops.round() as u64))
                            .as_str()
                            .into(),
                    ),
                    ("mbs", format!("{:>7.1}", stats.disk_mbs).as_str().into()),
                ],
            );
            out.text(atlas, x0, y, fs, base, &net);
            y += lh * 1.15;

            // Ratio bars by byte rate: network classes, and disk read/write
            // separately (disk throughput would otherwise drown the network).
            let lfs = fs * 0.82;
            let bar_names = [ui.t("hud-bar-net"), ui.t("hud-bar-disk")];
            let label_w = (bar_names.iter().map(|n| cols(n)).fold(4.0, f32::max) + 1.0) * lfs * ADV;
            let bw = pw - 2.0 * (x0 - m) - label_w;
            let bh = 8.0 * s;
            let disk = [VisualClass::DiskRead, VisualClass::DiskWrite];
            let net: Vec<VisualClass> = VisualClass::ALL
                .iter()
                .copied()
                .filter(|v| !disk.contains(v))
                .collect();
            let mut legend: Vec<(VisualClass, f32)> = Vec::new();
            for (name, classes) in [(&bar_names[0], &net[..]), (&bar_names[1], &disk[..])] {
                let total: f32 = classes.iter().map(|v| stats.class_rate[v.index()]).sum();
                out.text(atlas, x0, y + bh * 0.5 - lfs * 0.5, lfs, dim, name);
                let bx0 = x0 + label_w;
                out.rect(bx0, y, bw, bh, [0.02, 0.05, 0.03, 0.8]);
                if total > 0.0 {
                    let mut bx = bx0;
                    for &vc in classes {
                        let share = stats.class_rate[vc.index()] / total;
                        if share <= 0.0 {
                            continue;
                        }
                        let seg = share * bw;
                        out.rect(bx, y, seg, bh, lin(vc, p, 0.95));
                        bx += seg;
                        if share >= 0.005 {
                            legend.push((vc, share));
                        }
                    }
                }
                y += bh + lh * 0.3;
            }
            y -= lh * 0.1;
            // Legend: classes above 0.5 % of their bar.
            let mut lx = x0;
            let sq = lfs * 0.42;
            for (vc, share) in legend {
                let label = format!("{} {:.0}%", ui.class(vc), share * 100.0);
                let need = (cols(&label) + 2.5) * lfs * ADV;
                if lx + need > x0 + pw {
                    break;
                }
                out.rect(lx, y + lfs * 0.33, sq, sq, lin(vc, p, 1.0));
                lx = out.text(atlas, lx + sq + lfs * ADV * 0.6, y, lfs, dim, &label)
                    + lfs * ADV * 1.4;
            }

            // --- bottom-left: ticker ---
            let tw = (72.0 * adv + 2.0 * m).min(w * 0.62);
            let max_chars = ((tw - 2.0 * m) / adv) as usize;
            let th = lh * TICKER_LINES as f32 + m;
            let ty0 = h - m - th;
            out.rect(m, ty0, tw, th, panel);
            boxes.push(("ticker".into(), [m, ty0, tw, th]));
            let visible: Vec<&TickerLine> = self.ticker.iter().filter(|l| l.typed > 0.0).collect();
            let start = visible.len().saturating_sub(TICKER_LINES);
            let mut ly = ty0 + m * 0.5;
            for (i, l) in visible[start..].iter().enumerate() {
                let n = l.typed.floor() as usize;
                let tag = ui.t(&tag_id(l.tag));
                let tag_cols = text_cols(&tag).max(4);
                let col = if l.notice {
                    [NOTICE_RGB[0], NOTICE_RGB[1], NOTICE_RGB[2], 1.0]
                } else {
                    lin(l.vclass, p, 1.0)
                };
                let x = out.text(atlas, x0, ly, fs, dim, "›");
                out.text(atlas, x + adv * 0.5, ly, fs, col, &tag);
                let x = x + adv * 0.5 + tag_cols as f32 * adv;
                let budget = max_chars.saturating_sub(3 + tag_cols);
                let typed: String = l.shown.chars().take(n).collect();
                let body = take_cols(&typed, budget);
                let mut tc = col;
                tc[0] = tc[0] * 0.6 + 0.4;
                tc[1] = tc[1] * 0.6 + 0.4;
                tc[2] = tc[2] * 0.6 + 0.4;
                let ex = out.text(atlas, x + adv, ly, fs, tc, &body);
                let last = i + start + 1 == visible.len();
                let typing = (l.typed as usize) < l.len;
                // The cursor shows only while a new string is being typed
                // (a reaction to data); an idle ticker does not blink.
                if typing && last {
                    out.rect(
                        ex + adv * 0.15,
                        ly + fs * 0.12,
                        adv * 0.85,
                        fs * 0.72,
                        [0.6, 1.0, 0.7, 0.9],
                    );
                }
                ly += lh;
            }

            // --- bottom-right: anomaly log (above the corner hint) ---
            // One line per incident (repeats count up), newest first; after
            // an alert the box is larger for a few seconds (a reaction to a
            // real event, SPEC 2.7). Click a line for its evidence.
            let mut rows = Vec::new();
            if !self.anomalies.is_empty() {
                let enlarged = self
                    .alert_clock
                    .is_some_and(|c| (0.0..ALERT_ENLARGE_S).contains(&(info.clock - c)));
                let (cols_max, frac, max_lines, scale) = if enlarged {
                    (64.0, 0.5, 6, 1.25)
                } else {
                    (52.0, 0.34, 4, 1.0)
                };
                let lfs = fs * 0.9 * scale;
                let llh = lh * scale;
                let aw = (cols_max * adv * scale + 2.0 * m).min(w * frac);
                let shown = self.anomalies.len().min(max_lines);
                let ah = lh + llh * (shown as f32 + 0.2) + m * 0.5;
                let ax = w - m - aw;
                let mut ay = h - m - ah - hint_h;
                // Never over the ticker or the F3 box: above them instead.
                for _ in 0..4 {
                    let r = [ax, ay, aw, ah];
                    match boxes.iter().find(|(_, b)| overlaps(r, *b)) {
                        Some((_, b)) => ay = b[1] - ah - m * 0.5,
                        None => break,
                    }
                }
                let bg = if enlarged {
                    [0.12, 0.0, 0.02, 0.8]
                } else {
                    [0.05, 0.0, 0.01, 0.7]
                };
                out.rect(ax, ay, aw, ah, bg);
                boxes.push(("anomalies".into(), [ax, ay, aw, ah]));
                let red = lin(VisualClass::Anomaly, p, 1.0);
                out.text(
                    atlas,
                    ax + m * 0.6,
                    ay + m * 0.4,
                    fs,
                    red,
                    &ui.t("hud-anomalies"),
                );
                let max_cols = ((aw - m * 1.2) / (lfs * ADV)) as usize;
                for (i, a) in self.anomalies.iter().take(shown).enumerate() {
                    // When it happened (time since start), not a running age:
                    // a still picture stays still.
                    let t = a.clock.max(0.0) as u64;
                    let count = if a.occurrences > 1 {
                        format!(" ×{}", a.occurrences)
                    } else {
                        String::new()
                    };
                    let line = format!(
                        "t+{:02}:{:02} {} {}{count}",
                        t / 60,
                        t % 60,
                        severity_mark(a.sev),
                        a.shown
                    );
                    let line = take_cols(&line, max_cols);
                    let alpha = match a.sev {
                        Severity::Info => 0.6,
                        _ if i == 0 => 1.0,
                        _ => 0.8,
                    };
                    let c = match a.sev {
                        Severity::Alert => {
                            [red[0] * 1.2 + 0.1, red[1] + 0.05, red[2] + 0.05, alpha]
                        }
                        Severity::Warn => [red[0], red[1] * 2.0 + 0.2, red[2] * 2.0 + 0.2, alpha],
                        Severity::Notice => [NOTICE_RGB[0], NOTICE_RGB[1], NOTICE_RGB[2], alpha],
                        Severity::Info => [red[0] * 0.6 + 0.2, red[1] + 0.3, red[2] + 0.3, alpha],
                    };
                    let ly = ay + m * 0.4 + lh + llh * (i as f32 + 0.15);
                    out.text(atlas, ax + m * 0.6, ly, lfs, c, &line);
                    rows.push(([ax, ly - llh * 0.1, aw, llh], a.id));
                }
            }
            *self.anomaly_rows.borrow_mut() = rows;

            // --- badges top-right (below the F3 overlay) ---
            let mut badges = Vec::new();
            if !info.kiosk.is_empty() {
                badges.push(info.kiosk.to_string());
            }
            if info.demo {
                if info.demo_phase.is_empty() {
                    badges.push(ui.t("hud-demo"));
                } else {
                    badges.push(format!("{} · {}", ui.t("hud-demo"), info.demo_phase));
                }
            }
            let level = ui.t(&format!("privacy-{}", ui.privacy.id()));
            badges.push(ui.ta("hud-privacy", &[("level", level.as_str().into())]));
            let (ns, nc) = info.sampling;
            if ns > 1 || nc > 1 {
                let mut t = ui.ta("hud-shown", &[("n", ns.into())]);
                if nc > 1 {
                    t.push(' ');
                    t.push_str(&ui.ta("hud-shown-ctrl", &[("ctrl", nc.into())]));
                }
                badges.push(t);
            }
            if info.sound_sampling > 1 {
                badges.push(ui.ta("hud-sound-shown", &[("n", info.sound_sampling.into())]));
            }
            if !info.audio.is_empty() {
                badges.push(info.audio.to_string());
            }
            if !info.quality.is_empty() {
                badges.push(info.quality.to_string());
            }
            if !info.gpu_warn.is_empty() {
                badges.push(info.gpu_warn.to_string());
            }
            if info.frozen {
                badges.push(ui.t("hud-frozen"));
            }
            if info.lang_switched < 2.5 {
                let name = ui.t(&format!("lang-name-{}", ui.i18n.lang().code()));
                badges.push(ui.ta("hud-lang-switched", &[("lang", name.as_str().into())]));
            }
            // One line while it fits; else several, right-aligned, broken
            // between badges (a badge longer than a line by words).
            let max_cols = (((w - 3.0 * m) / adv).floor() as usize).max(8);
            let mut lines: Vec<String> = Vec::new();
            for b in &badges {
                for piece in wrap(b, max_cols) {
                    match lines.last_mut() {
                        Some(l) if text_cols(l) + 5 + text_cols(&piece) <= max_cols => {
                            l.push_str("  ·  ");
                            l.push_str(&piece);
                        }
                        _ => lines.push(piece),
                    }
                }
            }
            let bwid = lines.iter().map(|l| cols(l)).fold(0.0, f32::max) * adv;
            let bw = bwid + m;
            let bh = lh * lines.len() as f32 + m * 0.4;
            let bx = w - m - bw;
            let mut by = m;
            for _ in 0..4 {
                let r = [bx, by, bw, bh];
                match boxes
                    .iter()
                    .find(|(n, b)| n != "anomalies" && overlaps(r, *b))
                {
                    Some((_, b)) => by = b[1] + b[3] + m * 0.5,
                    None => break,
                }
            }
            out.rect(bx, by, bw, bh, panel);
            boxes.push(("badges".into(), [bx, by, bw, bh]));
            let bc = if info.frozen {
                [1.0, 0.75, 0.2, 1.0]
            } else {
                dim
            };
            for (k, l) in lines.iter().enumerate() {
                let lx = w - m - cols(l) * adv - m * 0.5;
                out.text(atlas, lx, by + m * 0.2 + lh * k as f32, fs, bc, l);
            }
        }

        // PROMO marker: always visible while identifiers are faked (the
        // viewer must know), even with the HUD hidden (SPEC 8.1).
        if ui.privacy == Privacy::Promo {
            let t = ui.t("hud-promo");
            let pfs = fs * 0.7;
            let pw = cols(&t) * pfs * ADV;
            let px = w * 0.5 - pw * 0.5;
            let py = m * 0.4;
            out.rect(
                px - pfs * 0.4,
                py - pfs * 0.1,
                pw + pfs * 0.8,
                pfs * 1.2,
                [0.12, 0.08, 0.0, 0.55],
            );
            out.text(atlas, px, py, pfs, [1.0, 0.8, 0.3, 0.85], &t);
        }

        if info.frozen && !show_hud && !overlay_open {
            let t = ui.t("hud-frozen");
            out.text(
                atlas,
                w * 0.5 - cols(&t) * 0.5 * adv * 1.6,
                m + fs,
                fs * 1.6,
                [1.0, 0.75, 0.2, 1.0],
                &t,
            );
        }

        if show_hud {
            panels(out, atlas, info, s, fs, &mut boxes);
        }
        if let Some(t) = info.toast {
            let tfs = fs * 0.95;
            let tw = cols(t) * tfs * ADV;
            let tx = w * 0.5 - tw * 0.5;
            let ty = h * 0.82;
            out.rect(
                tx - tfs * 0.6,
                ty - tfs * 0.3,
                tw + tfs * 1.2,
                tfs * 1.6,
                [0.0, 0.02, 0.01, 0.8],
            );
            out.text(atlas, tx, ty, tfs, [0.85, 1.0, 0.9, 1.0], t);
        }
        // The info / anomaly card is drawn over everything; its area is a
        // HUD box too, so scene labels keep out of it (a label that only
        // fits under the card is left out).
        if let Some(c) = &info.card
            && !overlay_open
        {
            let r = card(out, atlas, c, w, h, fs, ui);
            boxes.push(("card".into(), r));
        }
        // Burn-in protection: the whole HUD moves by the same few pixels
        // (boxes and clickable rows with it) and unchanged boxes dim. Not
        // the legend and the help, which are opened by hand.
        if let Some(off) = info.burn {
            self.dimmer.borrow_mut().apply(
                &mut out.items[first_item..],
                &mut boxes,
                off,
                info.clock,
            );
            for (r, _) in self.anomaly_rows.borrow_mut().iter_mut() {
                r[0] += off[0];
                r[1] += off[1];
            }
        }
        *self.boxes.borrow_mut() = boxes;

        if info.show_legend {
            self.legend(out, icons, atlas, info, ui);
        } else if info.show_help {
            help(out, atlas, info, ui);
        }
        if info.brightness < 1.0 {
            let b = info.brightness.max(0.0);
            for it in &mut out.items[first_item..] {
                for c in &mut it.color[..3] {
                    *c *= b;
                }
            }
        }
    }
}

/// Lines of the performance overlay (F3).
fn f3_lines(info: &HudInfo<'_>, stats: &Stats, ui: &Ui) -> Vec<String> {
    let (d, sh, sp) = info.particles;
    let gpu = info
        .gpu_ms
        .map_or("n/a".to_string(), |g| format!("{g:.2} ms"));
    let mut ev = ui.ta(
        "overlay-events",
        &[
            (
                "events",
                group(stats.events_s.round() as u64).as_str().into(),
            ),
            ("dropped", group(stats.dropped).as_str().into()),
            ("drained", group(stats.drained as u64).as_str().into()),
        ],
    );
    if stats.cap_dropped > 0 {
        ev.push_str("  ");
        ev.push_str(&ui.ta(
            "overlay-kernel",
            &[("kernel", group(stats.cap_dropped).as_str().into())],
        ));
    }
    let onoff = |b: bool| ui.t(if b { "state-on" } else { "state-off" });
    let pst = info.post;
    let lines = [
        ui.ta(
            "overlay-fps",
            &[
                ("fps", format!("{:>6.1}", stats.fps).as_str().into()),
                ("cpu", format!("{:>6.2}", stats.cpu_ms).as_str().into()),
                ("gpu", gpu.as_str().into()),
            ],
        ),
        ev,
        ui.ta(
            "overlay-particles",
            &[
                ("particles", group((d + sh + sp) as u64).as_str().into()),
                ("drops", group(d as u64).as_str().into()),
                ("shapes", group(sh as u64).as_str().into()),
                ("sparks", group(sp as u64).as_str().into()),
            ],
        ),
        ui.ta(
            "overlay-flows",
            &[
                ("flows", info.flows.into()),
                ("strings", format!("{:.1}", stats.strings_s).as_str().into()),
                ("spawns", group(info.dropped_spawns).as_str().into()),
            ],
        ),
        ui.ta("overlay-adapter", &[("adapter", info.adapter.into())]),
        info.vram.to_string(),
        format!(
            "{}×{}  {}  {}",
            info.resolution.0,
            info.resolution.1,
            info.present,
            ui.ta(
                "overlay-post",
                &[
                    ("bloom", onoff(pst.bloom).as_str().into()),
                    ("trails", onoff(pst.trails).as_str().into()),
                    ("scan", onoff(pst.scanlines).as_str().into()),
                    ("crt", onoff(pst.crt).as_str().into()),
                ],
            )
        ),
    ];
    lines.to_vec()
}

/// Panel titles and status lines, the frame of the active panel.
fn panels(
    out: &mut TextBatch,
    atlas: &Atlas,
    info: &HudInfo<'_>,
    s: f32,
    fs: f32,
    boxes: &mut Vec<(String, [f32; 4])>,
) {
    let pfs = (fs * 0.72).max(9.0);
    let _ = s;
    for p in info.panels {
        let [x, y, pw, ph] = p.rect;
        if info.multi {
            let c = if p.active {
                [0.55, 1.0, 0.65, 0.9]
            } else {
                [0.15, 0.3, 0.2, 0.6]
            };
            let t = if p.active { 2.0 } else { 1.0 };
            out.rect(x, y, pw, t, c);
            out.rect(x, y + ph - t, pw, t, c);
            out.rect(x, y, t, ph, c);
            out.rect(x + pw - t, y, t, ph, c);
        }
        // Title top-right inside the panel; below the badges when the
        // panel touches the window's top-right corner.
        let lines: Vec<&str> = [p.title.as_str(), p.status.as_str()]
            .into_iter()
            .filter(|l| !l.is_empty())
            .collect();
        let max_cols = ((pw - pfs * 2.0) / (pfs * ADV)).max(4.0) as usize;
        let tw = lines
            .iter()
            .map(|l| text_cols(l).min(max_cols))
            .max()
            .unwrap_or(0) as f32
            * pfs
            * ADV;
        let tx = x + pw - tw - pfs * 0.8;
        let mut ty = y + pfs * 0.5;
        let bh = pfs * 1.05 * lines.len() as f32 + pfs * 0.3;
        // Below every HUD box it would touch (HUD panel, F3, badges, other
        // titles); never over them.
        for _ in 0..8 {
            let r = [tx - pfs * 0.4, ty - pfs * 0.15, tw + pfs * 0.8, bh];
            match boxes.iter().find(|(_, b)| overlaps(r, *b)) {
                Some((_, b)) => ty = b[1] + b[3] + pfs * 0.15 + 2.0,
                None => break,
            }
        }
        let r = [tx - pfs * 0.4, ty - pfs * 0.15, tw + pfs * 0.8, bh];
        out.rect(r[0], r[1], r[2], r[3], [0.0, 0.012, 0.006, 0.55]);
        boxes.push((format!("title {}", p.title), r));
        for (i, l) in lines.iter().enumerate() {
            let c = if i == 0 && p.active {
                [0.8, 1.0, 0.85, 0.95]
            } else if p.frozen {
                [1.0, 0.75, 0.2, 1.0]
            } else {
                [0.5, 0.68, 0.56, 0.9]
            };
            out.text(
                atlas,
                tx,
                ty + i as f32 * pfs * 1.05,
                pfs,
                c,
                &take_cols(l, max_cols),
            );
        }
    }
}

/// The info card next to the click; returns its area (window px).
fn card(
    out: &mut TextBatch,
    atlas: &Atlas,
    c: &CardHud<'_>,
    w: f32,
    h: f32,
    fs: f32,
    ui: &Ui,
) -> [f32; 4] {
    let cfs = (fs * 0.8).max(9.0);
    let lh = cfs * 1.12;
    let title = ui.t(if c.anomaly {
        "card-title-anomaly"
    } else {
        "card-title"
    });
    let mut hints = vec![ui.t("card-hint-close")];
    if c.trigram_hint && !c.anomaly {
        hints.insert(0, ui.t("card-hint-trigram"));
    }
    if c.naming {
        hints = vec![ui.t("card-hint-name-edit")];
    } else if c.device && !c.anomaly {
        hints.insert(0, ui.t("card-hint-name"));
    }
    let label_w = c.lines.iter().map(|(l, _)| text_cols(l)).max().unwrap_or(4) + 2;
    let val_cols = 46usize;
    // Long values (an anomaly's rule in plain words) wrap.
    let rows: Vec<(&str, String)> = c
        .lines
        .iter()
        .flat_map(|(l, v)| {
            wrap(v, val_cols)
                .into_iter()
                .enumerate()
                .map(move |(i, line)| (if i == 0 { l.as_str() } else { "" }, line))
        })
        .collect();
    let width = ((label_w + val_cols) as f32 * cfs * ADV + cfs * 1.6)
        .max(
            hints.iter().map(|t| text_cols(t)).max().unwrap_or(0) as f32 * cfs * 0.85 * ADV
                + cfs * 1.6,
        )
        .min(w - 8.0);
    let height = lh * (rows.len() as f32 + 1.6 + hints.len() as f32 * 0.9) + cfs;
    let mut x = c.at.0 + cfs * 1.2;
    if x + width > w - 4.0 {
        x = (c.at.0 - cfs * 1.2 - width).max(4.0);
    }
    let y = (c.at.1 - height * 0.3).clamp(4.0, (h - height - 4.0).max(4.0));
    out.rect(x, y, width, height, [0.0, 0.015, 0.008, 0.93]);
    let bar = if c.anomaly {
        [1.0, 0.25, 0.3, 0.9]
    } else {
        [0.55, 1.0, 0.65, 0.9]
    };
    out.rect(x, y, width, 2.0, bar);
    out.text(
        atlas,
        x + cfs * 0.8,
        y + cfs * 0.5,
        cfs * 1.1,
        [0.75, 1.0, 0.8, 1.0],
        &title,
    );
    let mut ly = y + cfs * 0.5 + lh * 1.4;
    for (label, value) in &rows {
        out.text(atlas, x + cfs * 0.8, ly, cfs, [0.5, 0.7, 0.58, 0.95], label);
        out.text(
            atlas,
            x + cfs * 0.8 + label_w as f32 * cfs * ADV,
            ly,
            cfs,
            [0.92, 1.0, 0.92, 1.0],
            &take_cols(value, val_cols),
        );
        ly += lh;
    }
    ly += lh * 0.2;
    for t in &hints {
        out.text(
            atlas,
            x + cfs * 0.8,
            ly,
            cfs * 0.85,
            [0.45, 0.6, 0.5, 0.9],
            t,
        );
        ly += lh * 0.9;
    }
    [x, y, width, height]
}

/// Full-screen panel for the overlays.
fn overlay_panel(out: &mut TextBatch, w: f32, h: f32) -> [f32; 4] {
    let mx = (w * 0.03).max(12.0);
    let my = (h * 0.03).max(12.0);
    let r = [mx, my, w - 2.0 * mx, h - 2.0 * my];
    out.rect(r[0], r[1], r[2], r[3], [0.0, 0.006, 0.003, 0.97]);
    r
}

/// Key help (? / F1): every key, grouped by purpose.
fn help(out: &mut TextBatch, atlas: &Atlas, info: &HudInfo<'_>, ui: &Ui) {
    let (w, h) = (info.resolution.0 as f32, info.resolution.1 as f32);
    let r = overlay_panel(out, w, h);
    let lang = ui.t(&format!("lang-name-{}", ui.i18n.lang().code()));
    let level = ui.t(&format!("privacy-{}", ui.privacy.id()));
    let click = ui.t("help-mouse-click");
    let drag = ui.t("help-mouse-drag");
    let groups: [(&str, Vec<(&str, String)>); 6] = [
        (
            "help-group-panels",
            vec![
                ("Tab", ui.t("help-key-panel")),
                ("G", ui.t("help-key-layout")),
                ("Z", ui.t("help-key-zoom")),
                ("S", ui.t("help-key-source")),
                ("1 – 8", ui.t("help-key-scene")),
                ("V", ui.t("help-key-filter")),
                ("D", ui.t("help-key-split")),
                ("O", ui.t("help-key-group")),
                (click.as_str(), ui.t("help-key-click")),
                ("N", ui.t("help-key-name")),
                (drag.as_str(), ui.t("help-key-drag")),
            ],
        ),
        (
            "help-group-view",
            vec![
                ("F11 / F", ui.t("help-key-fullscreen")),
                ("H", ui.t("help-key-hud")),
                ("F3", ui.t("help-key-overlay")),
                ("I", ui.t("help-key-labels")),
                ("L", ui.t("help-key-legend")),
                ("? / F1", ui.t("help-key-help")),
                (
                    "F2",
                    ui.ta("help-key-language", &[("lang", lang.as_str().into())]),
                ),
            ],
        ),
        (
            "help-group-privacy",
            vec![(
                "P",
                ui.ta("help-key-privacy", &[("level", level.as_str().into())]),
            )],
        ),
        (
            "help-group-effects",
            vec![
                ("Space", ui.t("help-key-freeze")),
                ("B", ui.t("help-key-bloom")),
                ("T", ui.t("help-key-trails")),
                ("K", ui.t("help-key-scanlines")),
                ("X", ui.t("help-key-crt")),
            ],
        ),
        (
            "help-group-sound",
            vec![
                ("M", ui.t("help-key-sound")),
                ("+ / -", ui.t("help-key-volume")),
            ],
        ),
        (
            "help-group-app",
            vec![
                ("F12", ui.t("help-key-screenshot")),
                ("F10 / Esc", ui.t("help-key-menu")),
                ("Q", ui.t("help-key-quit")),
            ],
        ),
    ];
    let rows: usize = groups.iter().map(|g| g.1.len() + 2).sum::<usize>() + 5;
    let fs = (r[3] / (rows as f32 * 1.05)).clamp(9.0, 30.0 * (h / 1080.0).max(0.6));
    let lh = fs * 1.05;
    let adv = fs * ADV;
    let x0 = r[0] + fs * 1.5;
    let mut y = r[1] + fs;
    out.text(
        atlas,
        x0,
        y,
        fs * 1.3,
        [0.75, 1.0, 0.8, 1.0],
        &ui.t("help-title"),
    );
    y += lh * 1.8;
    let key_cols = groups
        .iter()
        .flat_map(|g| g.1.iter().map(|(k, _)| text_cols(k)))
        .max()
        .unwrap_or(8);
    let key_w = (key_cols.max(8) + 3) as f32 * adv;
    let max_cols = ((r[2] - 3.0 * fs - key_w) / adv) as usize;
    for (gk, keys) in &groups {
        out.text(atlas, x0, y, fs, [0.55, 0.85, 0.65, 1.0], &ui.t(gk));
        y += lh;
        for (k, d) in keys {
            out.text(atlas, x0 + adv * 2.0, y, fs, [1.0, 1.0, 0.85, 1.0], k);
            out.text(
                atlas,
                x0 + key_w,
                y,
                fs,
                [0.8, 0.92, 0.84, 0.95],
                &take_cols(d, max_cols),
            );
            y += lh;
        }
        y += lh * 0.5;
    }
    out.text(
        atlas,
        x0,
        y,
        fs * 0.85,
        [0.5, 0.66, 0.55, 0.9],
        &ui.t("help-close"),
    );
    let mut notes = Vec::new();
    if !info.mode.is_empty() {
        notes.push(ui.ta("help-mode", &[("mode", info.mode.into())]));
    }
    if !info.kiosk.is_empty() {
        notes.push(ui.t("help-kiosk"));
    }
    for (k, t) in notes.iter().enumerate() {
        out.text(
            atlas,
            x0,
            y + lh * (k + 1) as f32,
            fs * 0.85,
            [0.5, 0.66, 0.55, 0.9],
            &take_cols(t, ((r[2] - 3.0 * fs) / adv) as usize),
        );
    }
}

struct Placed<'a> {
    item: &'a LegendItem,
    title: String,
    body: Vec<String>,
    x: f32,
    y: f32,
    header: Option<Section>,
}

impl Hud {
    /// Legend of the active scene (L).
    fn legend(
        &self,
        out: &mut TextBatch,
        icons: &mut IconBatch,
        atlas: &Atlas,
        info: &HudInfo<'_>,
        ui: &Ui,
    ) {
        let (w, h) = (info.resolution.0 as f32, info.resolution.1 as f32);
        let r = overlay_panel(out, w, h);
        let ncols = if r[2] > 1500.0 {
            3
        } else if r[2] > 900.0 {
            2
        } else {
            1
        };
        let scene = ui.t(info.scene_key);
        let title = ui.ta("legend-title", &[("scene", scene.as_str().into())]);
        // Largest font size at which everything fits.
        let mut fs = (17.0 * (h / 1080.0)).clamp(9.0, 40.0);
        let (placed, fs) = loop {
            let p = layout(info.legend, ui, r, ncols, fs);
            if p.1 || fs <= 7.0 {
                break (p.0, fs);
            }
            fs *= 0.93;
        };
        let lh = fs * 1.08;
        let icon = fs * 2.6;
        out.text(
            atlas,
            r[0] + fs,
            r[1] + fs * 0.6,
            fs * 1.4,
            [0.75, 1.0, 0.8, 1.0],
            &title,
        );
        let close = ui.t("legend-close");
        let cw = text_cols(&close) as f32 * fs * 0.85 * ADV;
        out.text(
            atlas,
            r[0] + r[2] - fs - cw,
            r[1] + fs * 0.8,
            fs * 0.85,
            [0.5, 0.66, 0.55, 0.9],
            &close,
        );
        for pl in &placed {
            let mut y = pl.y;
            if let Some(sec) = pl.header {
                out.text(
                    atlas,
                    pl.x,
                    y,
                    fs * 1.1,
                    [0.55, 0.85, 0.65, 1.0],
                    &ui.t(sec.key()),
                );
                y += lh * 1.4;
            }
            self.icon(
                out,
                icons,
                atlas,
                pl.item.icon,
                [pl.x, y, icon, icon],
                info.time,
                fs,
            );
            let tx = pl.x + icon + fs * 0.8;
            out.text(atlas, tx, y, fs, [1.0, 1.0, 0.88, 1.0], &pl.title);
            for (i, l) in pl.body.iter().enumerate() {
                out.text(
                    atlas,
                    tx,
                    y + lh * (i as f32 + 1.0),
                    fs * 0.92,
                    [0.74, 0.88, 0.78, 0.95],
                    l,
                );
            }
        }
    }

    /// The small sample next to a legend entry, drawn by the renderer that
    /// draws the real thing (shapes and sparks by their shaders, glyphs from
    /// the atlas, colours from the palette).
    #[allow(clippy::too_many_arguments)]
    fn icon(
        &self,
        out: &mut TextBatch,
        icons: &mut IconBatch,
        atlas: &Atlas,
        icon: Icon,
        b: [f32; 4],
        t: f32,
        fs: f32,
    ) {
        let p = &self.palette;
        let (cx, cy) = (b[0] + b[2] * 0.5, b[1] + b[3] * 0.5);
        out.rect(b[0], b[1], b[2], b[3], [0.02, 0.04, 0.03, 0.8]);
        let gfs = b[3] / 4.2;
        let column =
            |out: &mut TextBatch, x: f32, glyphs: &[u16], vc: VisualClass, white_head: bool| {
                let n = glyphs.len();
                for (i, &g) in glyphs.iter().enumerate() {
                    let a = 0.25 + 0.75 * (i + 1) as f32 / n as f32;
                    let mut c = lin(vc, p, a);
                    if white_head && i + 1 == n {
                        c = [1.0, 1.0, 1.0, 1.0];
                    }
                    out.glyph(g, x, b[1] + gfs * 0.1 + i as f32 * gfs * 0.95, gfs, c);
                }
            };
        let chars = |s: &str| -> Vec<u16> { s.chars().map(|c| atlas.glyph(c)).collect() };
        let kana = |k: usize| -> Vec<u16> {
            (0..k)
                .map(|i| atlas.rain_set[(i * 7) % atlas.rain_set.len()])
                .collect()
        };
        match icon {
            Icon::Shape(kind, vc, mode, flash) => {
                let period = 1.6;
                let age = if mode == scale_mode::CONST && !flash {
                    0.6
                } else {
                    t % period
                };
                let life = if mode == scale_mode::CONST && !flash {
                    1e9
                } else {
                    period
                };
                let flat = matches!(kind, ShapeKind::Ring | ShapeKind::Hex);
                let rot = if flat {
                    [0.35, 0.0, t * 0.6]
                } else {
                    [t * 0.7 + 0.4, t * 0.9, t * 0.3]
                };
                let size = if kind == ShapeKind::Ring {
                    b[2] * 0.14
                } else {
                    b[2] * 0.3
                };
                icons.shapes.push(ShapeGpu {
                    p0: [cx, cy, 0.0, 0.0],
                    p1: [rot[0], rot[1], rot[2], size],
                    p2: [0.0, 0.0, 0.0, age],
                    p3: [life, 8.0, 0.0, mode],
                    c: [
                        vc.index() as u32,
                        kind as u32,
                        if flash { shape_flags::FLASH } else { 0 },
                        0,
                    ],
                });
            }
            Icon::Sparks(vc) => {
                let period = 1.2;
                let age = t % period;
                for i in 0..14 {
                    let a = i as f32 * std::f32::consts::TAU / 14.0;
                    let r = b[2] * 0.08 + b[2] * 0.42 * (age / period);
                    icons.sparks.push(SparkGpu {
                        a: [cx + a.cos() * r, cy + a.sin() * r, 0.0, 0.0],
                        b: [age, period, b[2] * 0.035, 0.0],
                        c: [vc.index() as u32, 0, 0, 0],
                    });
                }
            }
            Icon::Glyphs(sample, vc) => {
                let x = cx - gfs * 0.5;
                match sample {
                    GlyphSample::Text => column(out, x, &chars("GET/"), vc, false),
                    GlyphSample::Hex => column(out, x, &chars("4F3A"), vc, false),
                    GlyphSample::Kana => column(out, x, &kana(4), vc, false),
                    GlyphSample::Word => column(out, x, &chars("www"), vc, true),
                    GlyphSample::WhiteHead => column(out, x, &chars("HOST"), vc, true),
                }
            }
            Icon::Swatch(vc) => {
                out.rect(
                    b[0] + b[2] * 0.2,
                    b[1] + b[3] * 0.2,
                    b[2] * 0.6,
                    b[3] * 0.6,
                    lin(vc, p, 1.0),
                );
            }
            Icon::Column => {
                let set = kana(4);
                column(out, b[0] + b[2] * 0.12, &set, VisualClass::Tls, false);
                column(
                    out,
                    cx - gfs * 0.5,
                    &chars("a1b2"),
                    VisualClass::Plain,
                    false,
                );
                column(
                    out,
                    b[0] + b[2] * 0.88 - gfs,
                    &chars("7E00"),
                    VisualClass::Quic,
                    false,
                );
            }
            Icon::Wave => {
                let c = lin(VisualClass::Broadcast, p, 0.9);
                let n = 10;
                for i in 0..n {
                    let x = b[0] + b[2] * (i as f32 + 0.5) / n as f32;
                    let hh = b[3] * (0.15 + 0.3 * ((i as f32 * 0.9 - t * 4.0).sin() * 0.5 + 0.5));
                    out.rect(x - b[2] * 0.03, cy - hh * 0.5, b[2] * 0.06, hh, c);
                }
            }
            Icon::Glitch => {
                let c = lin(VisualClass::Anomaly, p, 0.9);
                for i in 0..4 {
                    let off = ((t * 9.0 + i as f32 * 1.7).sin()) * b[2] * 0.12;
                    let y = b[1] + b[3] * (0.15 + 0.2 * i as f32);
                    out.rect(b[0] + b[2] * 0.15 + off, y, b[2] * 0.7, b[3] * 0.09, c);
                }
            }
            Icon::Labels => {
                let c = [0.62, 0.86, 0.7, 0.9];
                for (i, l) in ["10", "0", ":443"].iter().enumerate() {
                    out.text(
                        atlas,
                        b[0] + b[2] * 0.15,
                        b[1] + gfs * 0.3 + i as f32 * gfs,
                        gfs * 0.9,
                        c,
                        l,
                    );
                }
            }
            Icon::Ticker => {
                let c = lin(VisualClass::Plain, p, 1.0);
                out.text(atlas, b[0] + b[2] * 0.08, cy - gfs * 0.5, gfs, c, "› dns");
                out.rect(
                    b[0] + b[2] * 0.75,
                    cy - gfs * 0.4,
                    gfs * 0.35,
                    gfs * 0.75,
                    [0.6, 1.0, 0.7, 0.9],
                );
            }
            Icon::Bars => {
                let mut x = b[0] + b[2] * 0.1;
                for (vc, f) in [
                    (VisualClass::Tls, 0.4),
                    (VisualClass::Quic, 0.2),
                    (VisualClass::Plain, 0.15),
                    (VisualClass::Broadcast, 0.05),
                ] {
                    out.rect(x, cy - b[3] * 0.06, b[2] * f, b[3] * 0.12, lin(vc, p, 0.95));
                    x += b[2] * f;
                }
            }
            Icon::Ridge(vc) => {
                // A ridge line: heights of one row across the ports.
                let hs = [0.0, 0.1, 0.0, 0.55, 0.3, 0.0, 0.0, 0.8, 0.15, 0.0];
                let n = hs.len();
                let c = lin(vc, p, 0.95);
                for (i, hgt) in hs.iter().enumerate() {
                    let x = b[0] + b[2] * (0.08 + 0.84 * i as f32 / (n - 1) as f32);
                    let hh = (b[3] * 0.7 * hgt).max(b[3] * 0.02);
                    out.rect(
                        x - b[2] * 0.025,
                        b[1] + b[3] * 0.85 - hh,
                        b[2] * 0.05,
                        hh,
                        c,
                    );
                }
            }
            Icon::Lanes => {
                let c = lin(VisualClass::Plain, p, 0.7);
                for i in 0..4 {
                    let x = b[0] + b[2] * (0.1 + 0.08 * i as f32);
                    out.rect(x, b[1] + b[3] * 0.2, b[2] * 0.02, b[3] * 0.65, c);
                }
                for i in 0..5 {
                    let x = b[0] + b[2] * (0.45 + 0.11 * i as f32);
                    out.rect(
                        x,
                        b[1] + b[3] * 0.75,
                        b[2] * 0.015,
                        b[3] * 0.1,
                        lin(VisualClass::Tls, p, 0.8),
                    );
                }
            }
            Icon::Diagonal => {
                let c = lin(VisualClass::Anomaly, p, 0.95);
                for i in 0..8 {
                    let f = i as f32 / 7.0;
                    out.rect(
                        b[0] + b[2] * (0.1 + 0.75 * f),
                        b[1] + b[3] * (0.8 - 0.62 * f),
                        b[2] * 0.08,
                        b[3] * 0.07,
                        c,
                    );
                }
            }
            Icon::Dots => {
                let c = lin(VisualClass::Tls, p, 0.95);
                for i in 0..5 {
                    out.rect(
                        b[0] + b[2] * 0.6,
                        b[1] + b[3] * (0.12 + 0.18 * i as f32),
                        b[2] * 0.07,
                        b[3] * 0.07,
                        c,
                    );
                }
            }
            Icon::Points(vc, cluster) => {
                let c = lin(vc, p, 0.9);
                let mut h = 0x2545_f491u32;
                for _ in 0..28 {
                    h = crate::rain::ident(h);
                    let (u, v) = ((h & 0xffff) as f32 / 65535.0, (h >> 16) as f32 / 65535.0);
                    let (u, v) = if cluster {
                        (0.35 + 0.3 * u, 0.35 + 0.3 * v)
                    } else {
                        (0.1 + 0.8 * u, 0.1 + 0.8 * v)
                    };
                    out.rect(
                        b[0] + b[2] * u,
                        b[1] + b[3] * v,
                        b[2] * 0.04,
                        b[3] * 0.04,
                        c,
                    );
                }
            }
            Icon::Cube => {
                let frame = |out: &mut TextBatch, x: f32, y: f32, s: f32, c: [f32; 4]| {
                    let t = (b[2] * 0.02).max(1.0);
                    out.rect(x, y, s, t, c);
                    out.rect(x, y + s - t, s, t, c);
                    out.rect(x, y, t, s, c);
                    out.rect(x + s - t, y, t, s, c);
                };
                frame(
                    out,
                    b[0] + b[2] * 0.12,
                    b[1] + b[3] * 0.12,
                    b[2] * 0.76,
                    [0.4, 0.55, 0.47, 0.8],
                );
                frame(
                    out,
                    b[0] + b[2] * 0.36,
                    b[1] + b[3] * 0.36,
                    b[2] * 0.3,
                    lin(VisualClass::Plain, p, 0.9),
                );
            }
            Icon::Frame => {
                let c = [0.55, 1.0, 0.65, 0.9];
                let t = (b[2] * 0.03).max(1.5);
                let (x, y, s) = (b[0] + b[2] * 0.15, b[1] + b[3] * 0.15, b[2] * 0.7);
                out.rect(x, y, s, t, c);
                out.rect(x, y + s - t, s, t, c);
                out.rect(x, y, t, s, c);
                out.rect(x + s - t, y, t, s, c);
            }
            Icon::Card => {
                out.rect(
                    b[0] + b[2] * 0.15,
                    b[1] + b[3] * 0.2,
                    b[2] * 0.7,
                    b[3] * 0.6,
                    [0.0, 0.03, 0.015, 0.95],
                );
                out.rect(
                    b[0] + b[2] * 0.15,
                    b[1] + b[3] * 0.2,
                    b[2] * 0.7,
                    b[3] * 0.04,
                    [0.55, 1.0, 0.65, 0.9],
                );
                for i in 0..3 {
                    out.rect(
                        b[0] + b[2] * 0.22,
                        b[1] + b[3] * (0.34 + 0.14 * i as f32),
                        b[2] * (0.5 - 0.1 * i as f32),
                        b[3] * 0.05,
                        [0.7, 0.9, 0.75, 0.9],
                    );
                }
            }
            Icon::Orbit => {
                let c = [1.0, 0.75, 0.2, 0.9];
                for i in 0..12 {
                    let a = i as f32 / 12.0 * std::f32::consts::TAU;
                    out.rect(
                        cx + a.cos() * b[2] * 0.32 - b[2] * 0.02,
                        cy + a.sin() * b[3] * 0.14 - b[3] * 0.02,
                        b[2] * 0.04,
                        b[3] * 0.04,
                        c,
                    );
                }
                out.rect(
                    cx - b[2] * 0.05,
                    cy - b[3] * 0.05,
                    b[2] * 0.1,
                    b[3] * 0.1,
                    lin(VisualClass::Plain, p, 1.0),
                );
            }
            Icon::Sphere(vc, big) => {
                let c = if big {
                    [1.0, 0.86, 0.6, 1.0]
                } else {
                    lin(vc, p, 1.0)
                };
                let r = b[3] * if big { 0.3 } else { 0.18 };
                let rows = 9;
                for i in 0..rows {
                    let y = -r + 2.0 * r * (i as f32 + 0.5) / rows as f32;
                    let hw = (r * r - y * y).max(0.0).sqrt();
                    out.rect(
                        cx - hw,
                        cy + y - r / rows as f32,
                        hw * 2.0,
                        2.0 * r / rows as f32,
                        c,
                    );
                }
            }
            Icon::OrbitRing(dashed) => {
                let n = 24;
                for i in 0..n {
                    if dashed && i % 2 == 1 {
                        continue;
                    }
                    let a = i as f32 / n as f32 * std::f32::consts::TAU;
                    let c = if dashed {
                        [0.95, 0.65, 0.3, 0.9]
                    } else {
                        [0.45, 0.65, 0.55, 0.8]
                    };
                    out.rect(
                        cx + a.cos() * b[2] * 0.38 - 1.0,
                        cy + a.sin() * b[3] * 0.22 - 1.0,
                        2.0,
                        2.0,
                        c,
                    );
                }
                out.rect(cx - 3.0, cy - 3.0, 6.0, 6.0, [1.0, 0.86, 0.6, 1.0]);
                let a: f32 = 0.6;
                out.rect(
                    cx + a.cos() * b[2] * 0.38 - 3.0,
                    cy + a.sin() * b[3] * 0.22 - 3.0,
                    6.0,
                    6.0,
                    lin(VisualClass::Tls, p, 1.0),
                );
            }
            Icon::Ice => {
                for i in 0..20 {
                    let a = i as f32 / 20.0 * std::f32::consts::TAU;
                    out.rect(
                        cx + a.cos() * b[2] * 0.3 - 1.0,
                        cy + a.sin() * b[3] * 0.14 - 1.0,
                        2.0,
                        2.0,
                        [0.7, 0.92, 1.0, 0.95],
                    );
                }
                let r = b[3] * 0.12;
                out.rect(
                    cx - r,
                    cy - r,
                    2.0 * r,
                    2.0 * r,
                    lin(VisualClass::Tls, p, 1.0),
                );
            }
            Icon::Comet(vc) => {
                for i in 0..8 {
                    let f = i as f32 / 7.0;
                    let s = b[3] * (0.04 + 0.1 * f);
                    out.rect(
                        b[0] + b[2] * (0.12 + 0.68 * f) - s * 0.5,
                        b[1] + b[3] * (0.7 - 0.4 * f) - s * 0.5,
                        s,
                        s,
                        lin(vc, p, 0.25 + 0.75 * f),
                    );
                }
            }
            Icon::Track(vc, curl) => {
                let c = lin(vc, p, 0.95);
                let (x0, y0) = (b[0] + b[2] * 0.15, b[1] + b[3] * 0.8);
                let r = if curl { b[3] * 0.22 } else { b[2] * 1.2 };
                let n = 22;
                let turn = if curl { 1.6 } else { 0.55 } * std::f32::consts::PI;
                for i in 0..n {
                    let a = turn * i as f32 / (n - 1) as f32;
                    let (x, y) = (x0 + r * a.sin(), y0 - r * (1.0 - a.cos()));
                    let (x, y) = if curl {
                        (x, y)
                    } else {
                        (x, y0 - (x - x0) * 0.55 - r * (1.0 - a.cos()) * 0.2)
                    };
                    out.rect(x - 1.0, y - 1.0, 2.0, 2.0, c);
                }
            }
            Icon::Branch => {
                let c = [0.62, 0.43, 0.25, 0.95];
                for i in 0..14 {
                    let f = i as f32 / 13.0;
                    let s = 1.5 + f * b[3] * 0.16;
                    out.rect(
                        b[0] + b[2] * (0.85 - 0.7 * f) - s * 0.5,
                        b[1] + b[3] * (0.15 + 0.7 * f * f) - s * 0.5,
                        s,
                        s,
                        c,
                    );
                }
            }
            Icon::Leaf(kind) => {
                let r = b[3] * 0.22;
                let (c, ring, rr) = match kind {
                    LeafIcon::Answered => ([0.35, 0.95, 0.42, 1.0], false, r),
                    LeafIcon::Yellow => ([1.0, 0.82, 0.2, 1.0], false, r),
                    LeafIcon::Pending => ([0.92, 0.96, 1.0, 1.0], false, r * 0.5),
                    LeafIcon::NxDomain => ([1.0, 0.28, 0.24, 1.0], true, r),
                    LeafIcon::Empty => ([0.72, 0.78, 0.86, 1.0], true, r),
                };
                if ring {
                    for i in 0..20 {
                        let a = i as f32 / 20.0 * std::f32::consts::TAU;
                        out.rect(
                            cx + a.cos() * rr - 1.0,
                            cy + a.sin() * rr - 1.0,
                            2.0,
                            2.0,
                            c,
                        );
                    }
                } else {
                    let rows = 7;
                    for i in 0..rows {
                        let y = -rr + 2.0 * rr * (i as f32 + 0.5) / rows as f32;
                        let hw = (rr * rr - y * y).max(0.0).sqrt();
                        out.rect(
                            cx - hw,
                            cy + y - rr / rows as f32,
                            hw * 2.0,
                            2.0 * rr / rows as f32,
                            c,
                        );
                    }
                }
                if kind == LeafIcon::Yellow {
                    // Falling: a second leaf lower down, browner.
                    out.rect(
                        cx + r * 1.6,
                        cy + r * 1.2,
                        r * 0.8,
                        r * 0.8,
                        [0.55, 0.33, 0.12, 0.8],
                    );
                }
            }
            Icon::Graft => {
                let c = [0.35, 0.9, 1.0, 0.95];
                for i in 0..16 {
                    if i % 2 == 1 {
                        continue;
                    }
                    let t = i as f32 / 15.0;
                    let x = b[0] + b[2] * (0.2 + 0.6 * t);
                    let y = cy + b[3] * 0.25 - (t * (1.0 - t)) * b[3] * 1.4;
                    out.rect(x - 1.0, y - 1.0, 2.5, 2.5, c);
                }
                let g = [0.35, 0.95, 0.42, 1.0];
                let s = b[3] * 0.18;
                out.rect(
                    b[0] + b[2] * 0.2 - s * 0.5,
                    cy + b[3] * 0.25 - s * 0.5,
                    s,
                    s,
                    g,
                );
                out.rect(
                    b[0] + b[2] * 0.8 - s * 0.5,
                    cy + b[3] * 0.25 - s * 0.5,
                    s,
                    s,
                    g,
                );
            }
            Icon::Bird(vc, predator) => {
                let c = lin(vc, p, 1.0);
                let w = b[3] * if predator { 0.42 } else { 0.3 };
                for i in 0..10 {
                    let f = i as f32 / 9.0;
                    let x = cx - w + 2.0 * w * f;
                    let y = cy - w * 0.25 + (f - 0.5).abs() * w * 0.9 - w * 0.2;
                    out.rect(x - 1.5, y - 1.5, 3.0, 3.0, c);
                }
                if predator {
                    for i in 0..18 {
                        let a = i as f32 / 18.0 * std::f32::consts::TAU;
                        out.rect(
                            cx + a.cos() * w * 1.1 - 1.0,
                            cy + a.sin() * w * 0.6 - 1.0,
                            2.0,
                            2.0,
                            [c[0], c[1], c[2], 0.5],
                        );
                    }
                }
            }
            Icon::Nest => {
                for i in 0..16 {
                    let a = i as f32 / 16.0 * std::f32::consts::TAU;
                    out.rect(
                        cx + a.cos() * b[2] * 0.12 - 1.0,
                        cy + a.sin() * b[3] * 0.08 - 1.0,
                        2.0,
                        2.0,
                        [0.6, 0.75, 0.7, 0.8],
                    );
                }
                for (k, vc) in [VisualClass::Tls, VisualClass::Tls, VisualClass::Tls]
                    .iter()
                    .enumerate()
                {
                    let a = k as f32 * 2.1 + 0.4;
                    let (x, y) = (cx + a.cos() * b[2] * 0.3, cy + a.sin() * b[3] * 0.25);
                    out.rect(x - 3.0, y - 1.5, 6.0, 3.0, lin(*vc, p, 1.0));
                }
            }
            Icon::Badge(text) => {
                let bfs = (b[2] / (text_cols(text) as f32 * ADV + 0.6)).min(fs);
                let tw = text_cols(text) as f32 * bfs * ADV;
                let c = if text == "PROMO" {
                    [1.0, 0.8, 0.3, 0.9]
                } else if text == NOTICE_MARK {
                    [NOTICE_RGB[0], NOTICE_RGB[1], NOTICE_RGB[2], 1.0]
                } else if text == "!!" {
                    lin(VisualClass::Anomaly, p, 1.0)
                } else {
                    [0.45, 0.62, 0.5, 0.95]
                };
                out.text(atlas, cx - tw * 0.5, cy - bfs * 0.5, bfs, c, text);
            }
        }
    }
}

/// Places the legend entries in `ncols` columns at font size `fs`; returns
/// whether everything fits into the panel.
fn layout<'a>(
    items: &'a [LegendItem],
    ui: &Ui,
    r: [f32; 4],
    ncols: usize,
    fs: f32,
) -> (Vec<Placed<'a>>, bool) {
    let lh = fs * 1.08;
    let icon = fs * 2.6;
    let gap = fs * 1.4;
    let top = r[1] + fs * 3.0;
    let bottom = r[1] + r[3] - fs * 0.6;
    let col_w = (r[2] - fs * 2.0 - gap * (ncols as f32 - 1.0)) / ncols as f32;
    let text_cols_n = ((col_w - icon - fs * 0.8) / (fs * 0.92 * ADV)) as usize;
    let mut placed = Vec::with_capacity(items.len());
    let mut col = 0usize;
    let mut y = top;
    let mut last: Option<Section> = None;
    let mut fits = true;
    for it in items {
        let title = ui.t(&it.title_key);
        let body = wrap(&ui.t(&it.body_key), text_cols_n);
        let header = (last != Some(it.section)).then_some(it.section);
        let hh = if header.is_some() { lh * 1.4 } else { 0.0 };
        let need = hh + (lh * (body.len() as f32 + 1.0)).max(icon) + lh * 0.55;
        if y + need > bottom && y > top {
            col += 1;
            y = top;
            if col >= ncols {
                fits = false;
                break;
            }
        }
        let x = r[0] + fs + col as f32 * (col_w + gap);
        placed.push(Placed {
            item: it,
            title,
            body,
            x,
            y,
            header,
        });
        last = Some(it.section);
        y += need;
    }
    (placed, fits)
}

impl Default for Hud {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn grouping() {
        assert_eq!(group(0), "0");
        assert_eq!(group(999), "999");
        assert_eq!(group(1000), "1 000");
        assert_eq!(group(1234567), "1 234 567");
    }

    #[test]
    fn stats_rates() {
        let mut st = Stats::default();
        let mut snap = CounterSnapshot::default();
        st.update_counters(0.0, snap);
        snap.net_packets = 1000;
        snap.net_bytes = 125_000;
        snap.events_total = 1000;
        st.update_counters(1.0, snap);
        assert!((st.pps - 1000.0).abs() < 1e-3);
        assert!((st.mbit - 1.0).abs() < 1e-3);
    }

    #[test]
    fn wrapping() {
        assert_eq!(wrap("aa bb cc", 5), ["aa bb", "cc"]);
        let cjk = wrap("凡例凡例凡例", 6);
        assert_eq!(cjk, ["凡例凡", "例凡例"]);
        assert_eq!(take_cols("凡例ab", 5), "凡例a");
    }

    /// F3 overlay, HUD panel, badges, ticker, anomaly log and panel titles
    /// never cover each other, in every layout and at small and large sizes.
    #[test]
    fn overlays_do_not_cover_each_other() {
        let atlas = Atlas::build();
        atlas.set_sync(true);
        for lang in [Lang::En, Lang::Ja, Lang::De] {
            let ui = Ui::new(lang, Privacy::Office, Default::default());
            let mut hud = Hud::new();
            for (i, kind) in [
                StrKind::Anomaly,
                StrKind::Dns,
                StrKind::Anomaly,
                StrKind::Sni,
            ]
            .into_iter()
            .enumerate()
            {
                hud.push_string(
                    &StringEvent {
                        ts_ns: 0,
                        flow_id: i as u32 + 1,
                        source_id: 0,
                        kind,
                        vclass: VisualClass::Anomaly,
                        text: "port scan 10.13.37.66 -> 192.168.1.20 (~900 ports/3 s)".into(),
                    },
                    i as f64,
                    &ui,
                );
            }
            hud.tick(30.0);
            // Scenes 4, 6 and 7 have the longest status lines.
            for (scene_name, status, scene_key) in [
                (
                    "Planetarium",
                    "47 hosts · 46 with RTT · comets 1:5 · 11.6 Mbit/s",
                    "scene-planetarium",
                ),
                (
                    "Yggdrasil",
                    "144 names · 1200 questions/min · NXDOMAIN 12 · pulses 1:2 · leaves 1:1",
                    "scene-yggdrasil",
                ),
                (
                    "Flocks",
                    "1101 birds · 9 flocks · 2 predators · birds 1:1",
                    "scene-flocks",
                ),
            ] {
                // The longest kiosk badge: scene, anomaly, what the camera
                // follows and the quiet hours.
                let det = ui.t("watch-det-llmnr-poison");
                let kiosk_line = format!(
                    "{} · {} · {}",
                    ui.ta(
                        "hud-kiosk",
                        &[
                            ("scene", ui.t(scene_key).as_str().into()),
                            (
                                "why",
                                ui.ta("kiosk-why-anomaly", &[("detector", det.as_str().into())])
                                    .as_str()
                                    .into()
                            ),
                        ],
                    ),
                    ui.ta("kiosk-cam-anomaly", &[("detector", det.as_str().into())]),
                    ui.t("kiosk-quiet"),
                );
                for (w, h) in [(2560u32, 1440u32), (1920, 1080), (1280, 720), (800, 600)] {
                    // Burn-in protection (kiosk mode): every shift of the
                    // cycle, and no kiosk mode at all.
                    for phase in (0..crate::burnin::RING.len()).map(Some).chain([None]) {
                        for grid in [1usize, 2, 3] {
                            let (fw, fh) = (w as f32, h as f32);
                            let mut panels = Vec::new();
                            for r in 0..grid {
                                for c in 0..grid {
                                    let pw = fw / grid as f32;
                                    let ph = fh / grid as f32;
                                    panels.push(PanelHud {
                                        rect: [c as f32 * pw, r as f32 * ph, pw, ph],
                                        title: format!(
                                            "{} · {scene_name} · all sources",
                                            r * grid + c + 1
                                        ),
                                        status: status.into(),
                                        active: r + c == 0,
                                        frozen: false,
                                    });
                                }
                            }
                            let legend = Vec::new();
                            let sources = vec!["demo-lan".to_string(), "demo-nvme0n1".to_string()];
                            let info = HudInfo {
                                vram: "VRAM 120 MB tracked · budget 3 GB · heap 4 GB",
                                gpu_warn: "",
                                quality: "",
                                mode: "",
                                kiosk: if phase.is_some() { &kiosk_line } else { "" },
                                burn: phase.map(|i| crate::burnin::offset_of(i, h as f32)),
                                brightness: 1.0,
                                source: "demo (synthetic)",
                                sources: &sources,
                                frozen: false,
                                flows: 3,
                                show_hud: true,
                                show_overlay: true,
                                show_help: false,
                                show_legend: false,
                                adapter: "NVIDIA GeForce GTX 1050 Ti (DiscreteGpu, Vulkan)",
                                resolution: (w, h),
                                present: "Fifo",
                                gpu_ms: Some(3.2),
                                particles: (1, 2, 3),
                                dropped_spawns: 0,
                                post: Default::default(),
                                clock: 10.0,
                                time: 10.0,
                                audio: "sound 60 %",
                                demo: true,
                                demo_phase: "port scan",
                                sound_sampling: 4,
                                sampling: (5, 1),
                                scene_key,
                                legend: &legend,
                                lang_switched: 99.0,
                                panels: &panels,
                                multi: grid > 1,
                                card: None,
                                toast: None,
                            };
                            let mut batch = TextBatch::new();
                            let mut icons = IconBatch::default();
                            hud.build(
                                &mut batch,
                                &mut icons,
                                &atlas,
                                &Stats::default(),
                                &info,
                                &ui,
                            );
                            let boxes = hud.boxes.borrow();
                            for n in ["hud", "f3", "badges", "ticker", "anomalies"] {
                                assert!(boxes.iter().any(|(b, _)| b == n), "{n} not placed");
                            }
                            for (i, (na, a)) in boxes.iter().enumerate() {
                                for (nb, b) in &boxes[i + 1..] {
                                    assert!(
                                        !overlaps(*a, *b),
                                        "{lang:?} {w}x{h} grid {grid} shift {phase:?}: {na} {a:?} covers {nb} {b:?}"
                                    );
                                }
                                // Shifted or not, every box stays in the window.
                                assert!(
                                    a[0] >= 0.0
                                        && a[1] >= 0.0
                                        && a[0] + a[2] <= w as f32 + 0.01
                                        && a[1] + a[3] <= h as f32 + 0.01,
                                    "{lang:?} {w}x{h} grid {grid} shift {phase:?}: {na} {a:?} leaves the window"
                                );
                            }
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn ticker_types_progressively() {
        let ui = Ui::new(Lang::En, Privacy::Office, Default::default());
        let mut hud = Hud::new();
        hud.push_string(
            &StringEvent {
                ts_ns: 0,
                flow_id: 1,
                source_id: 0,
                kind: StrKind::Dns,
                vclass: VisualClass::Plain,
                text: "github.com".into(),
            },
            0.0,
            &ui,
        );
        hud.tick(0.05);
        let typed = hud.ticker[0].typed;
        assert!(typed > 0.0 && typed < 10.0);
        hud.tick(1.0);
        assert_eq!(hud.ticker[0].typed, 10.0);
    }
}
