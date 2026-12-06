//! One readable label style for every scene (rain, waterfall, trigram cube,
//! planetarium, collision detector): text on a slightly darkened,
//! semi-transparent rounded backing – enough contrast on bright bloom and
//! on black – with the same font size rule everywhere, and one placer that
//! keeps labels off each other, off the HUD boxes and inside the panel.

use glam::Mat4;

use crate::font::{Atlas, text_cols};
use crate::hosts::HostDir;
use crate::hud::{ADV, TextBatch};
use crate::ui::Ui;

/// What every scene's label pass gets.
pub struct LabelCtx<'a> {
    pub atlas: &'a Atlas,
    pub ui: &'a Ui,
    pub view_proj: Mat4,
    /// Panel size (px).
    pub w: f32,
    pub h: f32,
    /// HUD boxes over this panel, in panel px (from the last frame).
    pub avoid: Vec<[f32; 4]>,
    pub hosts: &'a HostDir,
    /// Pick id of the selected flow (0 = none).
    pub selected: u32,
    /// Display scale factor (DPI / 96; 1.0 = 100 %).
    pub dpi: f32,
}

impl LabelCtx<'_> {
    pub fn font_size(&self) -> f32 {
        font_size(self.w, self.h, self.dpi)
    }

    pub fn placer(&self) -> Placer {
        Placer::new(self.w, self.h, &self.avoid)
    }

    pub fn project(&self, p: glam::Vec3) -> Option<(f32, f32)> {
        crate::camera::project(self.view_proj, p, self.w, self.h)
    }
}

/// Backing colour (linear rgb, alpha).
pub const BACK: [f32; 4] = [0.004, 0.010, 0.008, 0.66];
/// Leader line colour.
pub const LEADER: [f32; 4] = [0.55, 0.75, 0.65, 0.55];
/// Corner radius, padding and line height relative to the font size.
pub const RADIUS_EM: f32 = 0.35;
pub const PAD_X_EM: f32 = 0.38;
pub const PAD_Y_EM: f32 = 0.16;
pub const LINE_EM: f32 = 1.08;
/// Label size in logical px (physical px / scale factor): grows with the
/// panel between these bounds.
pub const MIN_LOGICAL: f32 = 9.0;
pub const MAX_LOGICAL: f32 = 13.0;
/// Readable floor in physical px (the glyph atlas below it smears).
pub const FLOOR_PX: f32 = 9.0;
/// Never taller than this share of the panel height (a small panel on a
/// high-DPI screen keeps its labels in proportion to the scene).
pub const MAX_SHARE: f32 = 1.0 / 30.0;

/// Font size (physical px) of labels in a panel of `w`×`h` physical px on a
/// display with scale factor `dpi` – the same rule in every scene: the
/// panel's logical size picks a size between [`MIN_LOGICAL`] and
/// [`MAX_LOGICAL`], scaled by the display; at most [`MAX_SHARE`] of the
/// panel height, never below [`FLOOR_PX`].
pub fn font_size(w: f32, h: f32, dpi: f32) -> f32 {
    let dpi = dpi.clamp(0.5, 4.0);
    let (wl, hl) = (w / dpi, h / dpi);
    let logical = (hl / 72.0).min(wl / 110.0).clamp(MIN_LOGICAL, MAX_LOGICAL);
    (logical * dpi).min(h * MAX_SHARE).max(FLOOR_PX)
}

/// One line of a label: text and colour.
pub type Line<'a> = (&'a str, [f32; 4]);

/// Width and height of the box of `lines` (backing included).
pub fn measure(lines: &[Line<'_>], fs: f32) -> (f32, f32) {
    let cols = lines.iter().map(|l| text_cols(l.0)).max().unwrap_or(0) as f32;
    (
        cols * fs * ADV + 2.0 * PAD_X_EM * fs,
        lines.len() as f32 * fs * LINE_EM + 2.0 * PAD_Y_EM * fs,
    )
}

/// Draw a label whose box has its top-left corner at (x, y).
pub fn draw(out: &mut TextBatch, atlas: &Atlas, x: f32, y: f32, lines: &[Line<'_>], fs: f32) {
    let (w, h) = measure(lines, fs);
    out.rounded(x, y, w, h, RADIUS_EM * fs, BACK);
    out.label_boxes.push([x, y, w, h]);
    let mut ty = y + PAD_Y_EM * fs + (LINE_EM - 1.0) * 0.5 * fs;
    for (t, c) in lines {
        out.text(atlas, x + PAD_X_EM * fs, ty, fs, *c, t);
        ty += fs * LINE_EM;
    }
}

/// Elbow leader from the anchor (ax, ay) to the nearest edge of a box:
/// horizontal then vertical, one pixel wide.
pub fn leader(out: &mut TextBatch, ax: f32, ay: f32, b: [f32; 4]) {
    let ex = if ax < b[0] {
        b[0]
    } else if ax > b[0] + b[2] {
        b[0] + b[2]
    } else {
        ax
    };
    let ey = (ay).clamp(b[1] + 2.0, b[1] + b[3] - 2.0);
    // Horizontal part at the anchor's height, vertical part at the edge.
    let (x0, x1) = if ax < ex { (ax, ex) } else { (ex, ax) };
    if x1 - x0 >= 1.0 {
        out.rect(x0, ay - 0.5, x1 - x0, 1.0, LEADER);
    }
    let (y0, y1) = if ay < ey { (ay, ey) } else { (ey, ay) };
    if y1 - y0 >= 1.0 {
        out.rect(ex - 0.5, y0, 1.0, y1 - y0, LEADER);
    }
}

pub fn overlaps(a: [f32; 4], b: [f32; 4]) -> bool {
    a[0] < b[0] + b[2] && b[0] < a[0] + a[2] && a[1] < b[1] + b[3] && b[1] < a[1] + a[3]
}

/// Greedy placement: the first free candidate wins; a box is free when it
/// lies inside the panel and touches no placed label and no reserved area
/// (HUD boxes, static labels).
#[derive(Clone, Debug, Default)]
pub struct Placer {
    taken: Vec<[f32; 4]>,
    w: f32,
    h: f32,
}

impl Placer {
    /// A panel `w`×`h` px; `avoid` are areas in panel px (HUD boxes).
    pub fn new(w: f32, h: f32, avoid: &[[f32; 4]]) -> Placer {
        Placer {
            taken: avoid.to_vec(),
            w,
            h,
        }
    }

    pub fn reserve(&mut self, r: [f32; 4]) {
        self.taken.push(r);
    }

    pub fn free(&self, r: [f32; 4]) -> bool {
        r[0] >= 1.0
            && r[1] >= 1.0
            && r[0] + r[2] <= self.w - 1.0
            && r[1] + r[3] <= self.h - 1.0
            && !self.taken.iter().any(|o| overlaps(r, *o))
    }

    /// Take the first free top-left candidate for a `bw`×`bh` box.
    pub fn place(
        &mut self,
        cands: impl IntoIterator<Item = (f32, f32)>,
        bw: f32,
        bh: f32,
    ) -> Option<(f32, f32)> {
        for (x, y) in cands {
            let r = [x, y, bw, bh];
            if self.free(r) {
                self.taken.push(r);
                return Some((x, y));
            }
        }
        None
    }

    /// A box next to an anchor point: right, left, above, below – first
    /// close (`gap`), then further out (with a leader line). Returns the
    /// top-left corner and whether the box is detached from the anchor.
    pub fn around(
        &mut self,
        ax: f32,
        ay: f32,
        bw: f32,
        bh: f32,
        gap: f32,
    ) -> Option<(f32, f32, bool)> {
        for (k, d) in [gap, gap + bh * 1.2, gap + bh * 2.6, gap + bh * 4.2]
            .into_iter()
            .enumerate()
        {
            let far = k > 0;
            let cands = [
                (ax + d, ay - bh * 0.5),
                (ax - d - bw, ay - bh * 0.5),
                (ax + d * 0.6, ay - d - bh),
                (ax + d * 0.6, ay + d),
                (ax - d * 0.6 - bw, ay - d - bh),
                (ax - d * 0.6 - bw, ay + d),
                (ax - bw * 0.5, ay - d - bh),
                (ax - bw * 0.5, ay + d),
            ];
            if let Some((x, y)) = self.place(cands, bw, bh) {
                return Some((x, y, far));
            }
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn boxes_stay_free_inside_and_off_the_avoided_areas() {
        let hud = [[0.0, 0.0, 300.0, 80.0]];
        let mut p = Placer::new(800.0, 600.0, &hud);
        let mut boxes = Vec::new();
        for i in 0..40 {
            if let Some((x, y, _)) =
                p.around(150.0 + (i % 5) as f32, 60.0 + i as f32, 90.0, 30.0, 6.0)
            {
                boxes.push([x, y, 90.0, 30.0]);
            }
        }
        assert!(boxes.len() > 10);
        for (i, a) in boxes.iter().enumerate() {
            assert!(!overlaps(*a, hud[0]), "{a:?}");
            assert!(a[0] >= 0.0 && a[1] >= 0.0 && a[0] + a[2] <= 800.0 && a[1] + a[3] <= 600.0);
            for b in &boxes[i + 1..] {
                assert!(!overlaps(*a, *b), "{a:?} {b:?}");
            }
        }
    }

    #[test]
    fn font_size_rule() {
        // Full HD at 100 %: the logical maximum.
        assert_eq!(font_size(1920.0, 1080.0, 1.0), MAX_LOGICAL);
        // 1280×800 at 100 %: smaller than rc3 (14.8 px) and in proportion.
        let vm = font_size(1280.0, 800.0, 1.0);
        assert!((vm - 800.0 / 72.0).abs() < 1e-3, "{vm}");
        // The same physical window at 150 % and 200 %: the same logical
        // size class, larger in px, but never above 1/30 of the panel.
        for dpi in [1.5f32, 2.0] {
            let fs = font_size(1280.0, 800.0, dpi);
            assert!(fs > font_size(1280.0, 800.0, 1.0), "{dpi}: {fs}");
            assert!(fs <= 800.0 * MAX_SHARE + 1e-3, "{dpi}: {fs}");
        }
        // 4K at 200 % = Full HD logical: twice the px.
        assert_eq!(font_size(3840.0, 2160.0, 2.0), 2.0 * MAX_LOGICAL);
        // A tiny panel: the readable floor.
        assert_eq!(font_size(240.0, 135.0, 2.0), FLOOR_PX);
        // Monotonic in the panel size.
        let mut last = 0.0;
        for h in (100..2200).step_by(50) {
            let fs = font_size(h as f32 * 16.0 / 9.0, h as f32, 1.0);
            assert!(fs >= last);
            last = fs;
        }
    }
}
