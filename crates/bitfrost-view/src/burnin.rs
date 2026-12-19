//! Burn-in protection for long-running screens (kiosk mode). Screen care,
//! not a data effect, and the legend says so:
//!
//! - the whole HUD (boxes, badges, panel titles, the corner hint) shifts by
//!   a few pixels every [`STEP_S`] seconds, along a slow ring of
//!   [`RING`] offsets (one full cycle in 27 minutes); the first step is no
//!   shift, so a short run looks exactly as without it. Every HUD box moves
//!   by the same offset, so they never cover each other, and the scene
//!   labels keep out of the shifted boxes;
//! - a HUD box whose text has not changed for [`DIM_AFTER_S`] dims slowly
//!   to [`DIM_TO`] of its brightness and comes back at once when it
//!   changes.
//!
//! Pure functions of the HUD clock: the same run gives the same picture.

use std::collections::BTreeMap;

use crate::types::TextItem;

/// Seconds between two shifts.
pub const STEP_S: f64 = 180.0;
/// Shift directions (multiples of [`amplitude`]): no shift first, then a
/// ring around it.
pub const RING: [(f32, f32); 9] = [
    (0.0, 0.0),
    (1.0, 0.0),
    (1.0, 1.0),
    (0.0, 1.0),
    (-1.0, 1.0),
    (-1.0, 0.0),
    (-1.0, -1.0),
    (0.0, -1.0),
    (1.0, -1.0),
];
/// A box unchanged this long starts to dim …
pub const DIM_AFTER_S: f64 = 600.0;
/// … over this many seconds …
pub const DIM_RAMP_S: f64 = 60.0;
/// … to this share of its brightness.
pub const DIM_TO: f32 = 0.7;

/// Shift amplitude in px for a window `h` px high: 3 px at 1080p, the
/// same share of the HUD's scale elsewhere (always well inside the HUD's
/// margin of 18 px at 1080p, so nothing leaves the window).
pub fn amplitude(h: f32) -> f32 {
    3.0 * (h / 1080.0).clamp(0.6, 3.0)
}

/// Index into [`RING`] at HUD clock `clock` (`step_s` seconds a step).
pub fn phase(clock: f64, step_s: f64) -> usize {
    if !(clock.is_finite() && step_s > 0.0) || clock < 0.0 {
        return 0;
    }
    (clock / step_s).floor() as usize % RING.len()
}

/// The shift (px) of phase `i` for a window `h` px high.
pub fn offset_of(i: usize, h: f32) -> [f32; 2] {
    let (x, y) = RING[i % RING.len()];
    let a = amplitude(h);
    [x * a, y * a]
}

/// Brightness factor of a box unchanged for `unchanged` seconds.
pub fn dim_factor(unchanged: f64) -> f32 {
    let t = ((unchanged - DIM_AFTER_S) / DIM_RAMP_S).clamp(0.0, 1.0) as f32;
    1.0 - (1.0 - DIM_TO) * t
}

/// Burn-in state of the HUD: when each box last changed.
#[derive(Clone, Debug, Default)]
pub struct Dimmer {
    /// Box name → (content signature, HUD clock of the last change).
    seen: BTreeMap<String, (u64, f64)>,
}

fn sig_mix(h: u64, v: u32) -> u64 {
    (h ^ v as u64).wrapping_mul(0x0100_0000_01b3)
}

fn signature<'a>(items: impl Iterator<Item = &'a TextItem>) -> u64 {
    items.fold(0xcbf2_9ce4_8422_2325, |h, it| {
        let h = it.rect.iter().fold(h, |h, v| sig_mix(h, v.to_bits()));
        let h = it.color.iter().fold(h, |h, v| sig_mix(h, v.to_bits()));
        it.info.iter().fold(h, |h, v| sig_mix(h, v.to_bits()))
    })
}

fn inside(it: &TextItem, b: &[f32; 4]) -> bool {
    let (cx, cy) = (it.rect[0] + it.rect[2] * 0.5, it.rect[1] + it.rect[3] * 0.5);
    cx >= b[0] && cx <= b[0] + b[2] && cy >= b[1] && cy <= b[1] + b[3]
}

impl Dimmer {
    /// Dim the items of boxes unchanged for long (items outside every box
    /// count as one more box), then shift every item and box by `offset`.
    pub fn apply(
        &mut self,
        items: &mut [TextItem],
        boxes: &mut [(String, [f32; 4])],
        offset: [f32; 2],
        clock: f64,
    ) {
        // Which box each item belongs to (the first that holds it).
        let owner: Vec<Option<usize>> = items
            .iter()
            .map(|it| boxes.iter().position(|(_, b)| inside(it, b)))
            .collect();
        let mut factors = vec![1.0f32; boxes.len() + 1];
        let mut live = std::collections::BTreeSet::new();
        for (bi, f) in factors.iter_mut().enumerate() {
            let name = boxes.get(bi).map_or("(rest)", |b| b.0.as_str());
            let sig = signature(
                items
                    .iter()
                    .zip(&owner)
                    .filter(|(_, o)| o.unwrap_or(boxes.len()) == bi)
                    .map(|(it, _)| it),
            );
            let e = self.seen.entry(name.to_string()).or_insert((sig, clock));
            if e.0 != sig || clock < e.1 {
                *e = (sig, clock);
            }
            *f = dim_factor(clock - e.1);
            live.insert(name.to_string());
        }
        self.seen.retain(|k, _| live.contains(k));
        for (it, o) in items.iter_mut().zip(&owner) {
            let f = factors[o.unwrap_or(boxes.len())];
            for c in &mut it.color[..3] {
                *c *= f;
            }
            it.rect[0] += offset[0];
            it.rect[1] += offset[1];
        }
        for (_, b) in boxes.iter_mut() {
            b[0] += offset[0];
            b[1] += offset[1];
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn item(x: f32, y: f32, glyph: f32) -> TextItem {
        TextItem {
            rect: [x, y, 10.0, 10.0],
            color: [1.0, 1.0, 1.0, 1.0],
            info: [glyph, 0.0, 0.0, 0.0],
        }
    }

    #[test]
    fn the_shift_is_a_slow_ring_that_starts_unshifted() {
        assert_eq!(phase(0.0, STEP_S), 0);
        assert_eq!(offset_of(0, 1080.0), [0.0, 0.0]);
        assert_eq!(phase(STEP_S - 0.01, STEP_S), 0);
        assert_eq!(phase(STEP_S, STEP_S), 1);
        assert_eq!(phase(STEP_S * RING.len() as f64, STEP_S), 0);
        assert_eq!(phase(f64::NAN, STEP_S), 0);
        // A few pixels, inside the HUD margin at every size.
        for h in [270.0, 540.0, 1080.0, 2160.0, 4320.0] {
            let m = 18.0 * (h / 1080.0f32).clamp(0.6, 3.0);
            for i in 0..RING.len() {
                let [x, y] = offset_of(i, h);
                assert!(x.abs() < m * 0.5 && y.abs() < m * 0.5, "{h} {i}");
            }
        }
        assert_eq!(offset_of(1, 1080.0), [3.0, 0.0]);
        // Every offset is used once a cycle.
        let mut seen: Vec<[f32; 2]> = (0..RING.len()).map(|i| offset_of(i, 1080.0)).collect();
        seen.dedup();
        assert_eq!(seen.len(), RING.len());
    }

    #[test]
    fn unchanged_boxes_dim_and_come_back_on_a_change() {
        let mut d = Dimmer::default();
        let boxes = vec![
            ("hud".to_string(), [0.0, 0.0, 100.0, 50.0]),
            ("badges".to_string(), [200.0, 0.0, 100.0, 50.0]),
        ];
        let frame = |d: &mut Dimmer, counter: f32, clock: f64| {
            let mut items = vec![item(5.0, 5.0, counter), item(205.0, 5.0, 1.0)];
            let mut b = boxes.clone();
            d.apply(&mut items, &mut b, [3.0, -3.0], clock);
            (items, b)
        };
        let (items, b) = frame(&mut d, 0.0, 0.0);
        assert_eq!(items[0].rect[..2], [8.0, 2.0]);
        assert_eq!(b[1].1[..2], [203.0, -3.0]);
        assert_eq!(items[1].color, [1.0; 4]);
        // The counter changes every second, the badge never does.
        let mut last = (Vec::new(), Vec::new());
        for t in 1..=(DIM_AFTER_S + DIM_RAMP_S) as u32 {
            last = frame(&mut d, t as f32, t as f64);
        }
        assert_eq!(last.0[0].color[0], 1.0);
        assert!((last.0[1].color[0] - DIM_TO).abs() < 1e-6);
        assert_eq!(last.0[1].color[3], 1.0);
        // Half way into the ramp.
        let mut d2 = Dimmer::default();
        frame(&mut d2, 0.0, 0.0);
        let mid = frame(&mut d2, 0.0, DIM_AFTER_S + DIM_RAMP_S * 0.5).0;
        assert!((mid[1].color[0] - (1.0 + DIM_TO) * 0.5).abs() < 1e-6);
        // The badge changes: full brightness at once.
        let mut items = vec![item(5.0, 5.0, 0.0), item(205.0, 5.0, 2.0)];
        let mut b = boxes.clone();
        d.apply(
            &mut items,
            &mut b,
            [0.0, 0.0],
            DIM_AFTER_S + DIM_RAMP_S + 1.0,
        );
        assert_eq!(items[1].color[0], 1.0);
    }
}
