//! Glyph atlas: M PLUS 1 Code (OFL 1.1, assets/fonts/OFL-MPLUS1Code.txt) and
//! Noto Sans SC (OFL 1.1, assets/fonts/OFL-NotoSansSC.txt), rasterised with
//! `fontdue` into a signed distance field, so the same atlas serves 20 px
//! rain glyphs, 4K glyphs and small HUD text. Glyph 0 is a solid block used
//! for rectangles.
//!
//! The static part (ASCII, half-width katakana for the rain, Latin accents,
//! symbols) is built at start-up. Everything else (CJK, full-width kana,
//! rare characters) goes through a dynamic cache: rasterised on first use
//! into free cells, least recently used cells are reused. Noto Sans SC is
//! large (~0.8 s to parse), so it is loaded lazily on a background thread
//! when Simplified Chinese is the UI language or a character is missing in
//! M PLUS 1 Code.

use std::cell::RefCell;
use std::collections::{HashMap, VecDeque};
use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, Ordering};

pub static FONT_BYTES: &[u8] = include_bytes!("../../../assets/fonts/MPLUS1Code-Medium.ttf");
pub static SC_FONT_BYTES: &[u8] = include_bytes!("../../../assets/fonts/NotoSansSC-Regular.otf");

/// Atlas cell size in pixels (SDF resolution).
pub const CELL: u32 = 64;
/// Cells per atlas row.
pub const GRID: u32 = 32;
pub const ATLAS_SIZE: u32 = CELL * GRID;
pub const CELLS: u32 = GRID * GRID;
/// Rasterisation supersampling before distance transform.
const SS: u32 = 4;
/// Em size relative to the cell.
pub const EM_FRAC: f32 = 0.8125;
/// Distance (in cell pixels) mapped to the full 0..1 range around 0.5.
const SPREAD: f32 = 6.0;
/// A dynamic cell used within this many frames is never reused.
const KEEP_FRAMES: u64 = 900;
/// Dynamic glyphs rasterised per frame in window mode.
const PER_FRAME: usize = 24;

const LATIN: &str = "ěščřžýáíéúůťďňóĚŠČŘŽÝÁÍÉÚŮŤĎŇÓäöüÄÖÜßñÑ¿¡àâèêëîïôùûçÀÂÈÊËÎÏÔÙÛÇœŒ";
const SYMBOLS: &str = "·•›‹│─┃━█▓▒░¦°±×µ§«»…■□▲▼◆●○←→↑↓";
/// Katakana in the order of the half-width block U+FF66..U+FF9D. M PLUS 1
/// Code has no half-width katakana, so the full-width glyphs are rasterised
/// horizontally condensed into a half-width cell (the classic rain look).
const KANA: &str = "ヲァィゥェォャュョッーアイウエオカキクケコサシスセソタチツテトナニヌネノハヒフヘホマミムメモヤユヨラリルレロワン";

static SC_FONT: OnceLock<fontdue::Font> = OnceLock::new();
static SC_STARTED: AtomicBool = AtomicBool::new(false);

fn sc_font() -> Option<&'static fontdue::Font> {
    SC_FONT.get()
}

/// Start parsing Noto Sans SC in the background (once).
pub fn load_sc_async() {
    if !SC_STARTED.swap(true, Ordering::AcqRel) {
        std::thread::spawn(|| {
            SC_FONT.get_or_init(|| {
                fontdue::Font::from_bytes(SC_FONT_BYTES, fontdue::FontSettings::default())
                    .expect("embedded SC font must parse")
            });
        });
    }
}

/// Parse Noto Sans SC now (snapshots, tests).
pub fn load_sc_blocking() -> &'static fontdue::Font {
    SC_STARTED.store(true, Ordering::Release);
    SC_FONT.get_or_init(|| {
        fontdue::Font::from_bytes(SC_FONT_BYTES, fontdue::FontSettings::default())
            .expect("embedded SC font must parse")
    })
}

/// East Asian wide / full-width characters take two text columns.
pub fn is_wide(c: char) -> bool {
    matches!(c as u32,
        0x1100..=0x115F
        | 0x2E80..=0x303E
        | 0x3041..=0x33FF
        | 0x3400..=0x4DBF
        | 0x4E00..=0x9FFF
        | 0xA000..=0xA4CF
        | 0xAC00..=0xD7A3
        | 0xF900..=0xFAFF
        | 0xFE30..=0xFE4F
        | 0xFF00..=0xFF60
        | 0xFFE0..=0xFFE6
        | 0x20000..=0x3FFFD)
}

/// Han ideographs (where Chinese and Japanese glyph shapes differ).
fn is_han(c: char) -> bool {
    matches!(c as u32, 0x3400..=0x4DBF | 0x4E00..=0x9FFF | 0xF900..=0xFAFF | 0x20000..=0x3FFFD)
}

/// Text width in half-width columns.
pub fn text_cols(s: &str) -> usize {
    s.chars().map(|c| if is_wide(c) { 2 } else { 1 }).sum()
}

struct Dyn {
    map: HashMap<char, u16>,
    owner: HashMap<u16, char>,
    used: HashMap<u16, u64>,
    free: Vec<u16>,
    queue: VecDeque<char>,
    queued: std::collections::HashSet<char>,
    dirty: Vec<(u16, Vec<u8>)>,
    frame: u64,
    prefer_sc: bool,
    sync: bool,
}

pub struct Atlas {
    /// R8 SDF pixels of the static part, ATLAS_SIZE x ATLAS_SIZE.
    pub pixels: Vec<u8>,
    font: fontdue::Font,
    map: HashMap<char, u16>,
    pub kana_start: u32,
    pub kana_count: u32,
    pub digit_start: u32,
    /// Glyphs used for encrypted payload (katakana, digits, a few symbols).
    pub rain_set: Vec<u16>,
    /// Static glyphs (dynamic cells follow).
    pub count: usize,
    blank: u16,
    question: u16,
    dynamic: RefCell<Dyn>,
}

impl Atlas {
    pub fn build() -> Atlas {
        let font = fontdue::Font::from_bytes(FONT_BYTES, fontdue::FontSettings::default())
            .expect("embedded font must parse");

        // Glyph order. 0 = solid block.
        let mut chars: Vec<char> = Vec::new();
        chars.extend((0x20u8..=0x7e).map(|b| b as char));
        let digit_start = 1 + ('0' as u32 - 0x20);
        let kana_start = 1 + chars.len() as u32;
        let kana: Vec<char> = KANA
            .chars()
            .filter(|&c| font.lookup_glyph_index(c) != 0)
            .collect();
        let kana_count = kana.len() as u32;
        chars.extend(kana.iter().copied());
        for c in LATIN.chars().chain(SYMBOLS.chars()) {
            if font.lookup_glyph_index(c) != 0 && !chars.contains(&c) {
                chars.push(c);
            }
        }
        assert!(chars.len() < 512, "static atlas part too big");

        let mut pixels = vec![0u8; (ATLAS_SIZE * ATLAS_SIZE) as usize];
        // Solid block in cell 0.
        for y in 0..CELL {
            for x in 0..CELL {
                pixels[(y * ATLAS_SIZE + x) as usize] = 255;
            }
        }

        // Rasterise + distance transform in parallel. The static kana are
        // condensed into half-width cells (rain).
        let cells: Vec<(usize, Vec<u8>)> = std::thread::scope(|s| {
            let threads = std::thread::available_parallelism()
                .map(|n| n.get())
                .unwrap_or(4)
                .min(16);
            let chunk = chars.len().div_ceil(threads);
            let font = &font;
            let handles: Vec<_> = chars
                .chunks(chunk)
                .enumerate()
                .map(|(ci, part)| {
                    s.spawn(move || {
                        part.iter()
                            .enumerate()
                            .map(|(k, &c)| {
                                let idx = ci * chunk + k + 1;
                                (idx, render_cell(font, c, true))
                            })
                            .collect::<Vec<_>>()
                    })
                })
                .collect();
            handles
                .into_iter()
                .flat_map(|h| h.join().expect("atlas thread"))
                .collect()
        });
        for (idx, cell) in cells {
            blit(&mut pixels, idx as u16, &cell);
        }

        let mut map = HashMap::new();
        for (i, &c) in chars.iter().enumerate() {
            map.insert(c, (i + 1) as u16);
        }

        let mut rain_set: Vec<u16> = (0..kana_count).map(|k| (kana_start + k) as u16).collect();
        for c in "0123456789Z:.=*+-<>¦|".chars() {
            if let Some(&g) = map.get(&c) {
                rain_set.push(g);
            }
        }
        let count = chars.len() + 1;
        let free: Vec<u16> = (count as u16..CELLS as u16).rev().collect();

        Atlas {
            pixels,
            font,
            blank: map[&' '],
            question: map[&'?'],
            map,
            kana_start,
            kana_count,
            digit_start,
            rain_set,
            count,
            dynamic: RefCell::new(Dyn {
                map: HashMap::new(),
                owner: HashMap::new(),
                used: HashMap::new(),
                free,
                queue: VecDeque::new(),
                queued: Default::default(),
                dirty: Vec::new(),
                frame: 0,
                prefer_sc: false,
                sync: false,
            }),
        }
    }

    /// Rasterise missing glyphs immediately instead of over the next frames
    /// (snapshots, tests: deterministic output).
    pub fn set_sync(&self, sync: bool) {
        self.dynamic.borrow_mut().sync = sync;
    }

    /// UI language: Simplified Chinese prefers Noto Sans SC for Han
    /// characters (Japanese shapes otherwise). Clears the dynamic cache.
    pub fn set_prefer_sc(&self, prefer: bool) {
        let mut d = self.dynamic.borrow_mut();
        if d.prefer_sc == prefer {
            return;
        }
        d.prefer_sc = prefer;
        let cells: Vec<u16> = d.map.drain().map(|(_, g)| g).collect();
        for g in cells {
            d.owner.remove(&g);
            d.used.remove(&g);
            d.free.push(g);
        }
        d.queue.clear();
        d.queued.clear();
        drop(d);
        if prefer {
            if self.dynamic.borrow().sync {
                load_sc_blocking();
            } else {
                load_sc_async();
            }
        }
    }

    /// Glyph index for a character: static, cached, or (being) rasterised.
    /// A glyph that is not ready yet is blank for a frame or two.
    pub fn glyph(&self, c: char) -> u16 {
        if !is_wide(c)
            && let Some(&g) = self.map.get(&c)
        {
            return g;
        }
        let mut d = self.dynamic.borrow_mut();
        let frame = d.frame;
        if let Some(&g) = d.map.get(&c) {
            d.used.insert(g, frame);
            return g;
        }
        if d.sync {
            drop(d);
            return self.rasterise(c).unwrap_or(self.question);
        }
        if d.queued.insert(c) {
            d.queue.push_back(c);
        }
        self.blank
    }

    pub fn has(&self, c: char) -> bool {
        self.map.contains_key(&c) || self.dynamic.borrow().map.contains_key(&c)
    }

    pub fn is_kana(&self, g: u16) -> bool {
        (g as u32) >= self.kana_start && (g as u32) < self.kana_start + self.kana_count
    }

    /// Once per frame: rasterise queued glyphs (window mode budget).
    pub fn pump(&self) {
        let todo: Vec<char> = {
            let mut d = self.dynamic.borrow_mut();
            d.frame += 1;
            let n = d.queue.len().min(PER_FRAME);
            d.queue.drain(..n).collect()
        };
        for c in todo {
            let r = self.rasterise(c);
            let mut d = self.dynamic.borrow_mut();
            if r.is_none() && SC_STARTED.load(Ordering::Acquire) && sc_font().is_none() {
                // Waiting for the SC font: try again later.
                d.queue.push_back(c);
            } else {
                d.queued.remove(&c);
            }
        }
    }

    /// Cells rasterised since the last call (to upload to the texture).
    pub fn take_dirty(&self) -> Vec<(u16, Vec<u8>)> {
        std::mem::take(&mut self.dynamic.borrow_mut().dirty)
    }

    /// Pixel origin of a cell in the atlas.
    pub fn cell_origin(g: u16) -> (u32, u32) {
        ((g as u32 % GRID) * CELL, (g as u32 / GRID) * CELL)
    }

    /// Dynamic glyphs currently cached.
    pub fn dynamic_count(&self) -> usize {
        self.dynamic.borrow().map.len()
    }

    fn pick_font(&self, c: char) -> Option<&fontdue::Font> {
        let prefer_sc = self.dynamic.borrow().prefer_sc;
        let in_mplus = self.font.lookup_glyph_index(c) != 0;
        let sync = self.dynamic.borrow().sync;
        let sc = || {
            if sync {
                Some(load_sc_blocking())
            } else {
                load_sc_async();
                sc_font()
            }
        };
        if prefer_sc && is_han(c) {
            return sc().filter(|f| f.lookup_glyph_index(c) != 0);
        }
        if in_mplus {
            return Some(&self.font);
        }
        sc().filter(|f| f.lookup_glyph_index(c) != 0)
    }

    fn rasterise(&self, c: char) -> Option<u16> {
        let Some(font) = self.pick_font(c) else {
            // Missing everywhere (once the SC font is loaded): '?'.
            if sc_font().is_some() || self.dynamic.borrow().sync {
                let q = self.question;
                self.dynamic.borrow_mut().map.insert(c, q);
                return Some(q);
            }
            return None;
        };
        let cell = render_cell(font, c, false);
        let mut d = self.dynamic.borrow_mut();
        let g = match d.free.pop() {
            Some(g) => g,
            None => {
                let frame = d.frame;
                let victim = d
                    .used
                    .iter()
                    .filter(|&(_, &f)| frame.saturating_sub(f) > KEEP_FRAMES)
                    .min_by_key(|&(&g, &f)| (f, g))
                    .map(|(&g, _)| g)?;
                if let Some(old) = d.owner.remove(&victim) {
                    d.map.remove(&old);
                }
                victim
            }
        };
        let frame = d.frame;
        d.map.insert(c, g);
        d.owner.insert(g, c);
        d.used.insert(g, frame);
        d.dirty.push((g, cell));
        Some(g)
    }
}

fn blit(pixels: &mut [u8], g: u16, cell: &[u8]) {
    let (gx, gy) = Atlas::cell_origin(g);
    for y in 0..CELL {
        let dst = ((gy + y) * ATLAS_SIZE + gx) as usize;
        let src = (y * CELL) as usize;
        pixels[dst..dst + CELL as usize].copy_from_slice(&cell[src..src + CELL as usize]);
    }
}

/// Rasterise one glyph into an SDF cell. `condense`: full-width glyphs are
/// squeezed into a half-width cell (rain katakana).
fn render_cell(font: &fontdue::Font, c: char, condense: bool) -> Vec<u8> {
    let px = CELL as f32 * EM_FRAC * SS as f32;
    let big = (CELL * SS) as i32;
    let (ascent, descent) = font
        .horizontal_line_metrics(px)
        .map_or((px * 0.88, -px * 0.12), |lm| (lm.ascent, lm.descent));
    let baseline = (big as f32 - (ascent - descent)) * 0.5 + ascent;
    let half_adv = px * 0.5;
    let (m, bitmap) = font.rasterize(c, px);
    let mut inside = vec![false; (big * big) as usize];
    // Full-width glyphs (katakana) are condensed into a half-width cell.
    let sx = if condense && m.advance_width > half_adv * 1.5 {
        half_adv * 1.12 / m.advance_width
    } else {
        1.0
    };
    // Glyphs are centred in the cell by their (condensed) advance.
    let adv = m.advance_width * sx;
    let ox = (big as f32 - adv) * 0.5 + m.xmin as f32 * sx;
    let oy = (baseline - (m.ymin + m.height as i32) as f32).round() as i32;
    let tw = (m.width as f32 * sx).ceil() as i32;
    for y in 0..m.height as i32 {
        for x in 0..tw {
            let src = (((x as f32 + 0.5) / sx) as i32).min(m.width as i32 - 1);
            let v = bitmap[(y * m.width as i32 + src) as usize];
            let (tx, ty) = (ox.round() as i32 + x, oy + y);
            if v >= 128 && tx >= 0 && ty >= 0 && tx < big && ty < big {
                inside[(ty * big + tx) as usize] = true;
            }
        }
    }
    let n = big as usize;
    let d_out = edt(&inside, n, true);
    let d_in = edt(&inside, n, false);
    let mut out = vec![0u8; (CELL * CELL) as usize];
    let ss = SS as usize;
    for cy in 0..CELL as usize {
        for cx in 0..CELL as usize {
            let mut acc = 0.0f32;
            for sy in 0..ss {
                for sx in 0..ss {
                    let i = (cy * ss + sy) * n + cx * ss + sx;
                    // Positive inside, distances in supersampled pixels.
                    acc += d_in[i].sqrt() - d_out[i].sqrt();
                }
            }
            let sd = acc / (ss * ss) as f32 / SS as f32;
            let v = (0.5 + sd / (2.0 * SPREAD)).clamp(0.0, 1.0);
            out[cy * CELL as usize + cx] = (v * 255.0).round() as u8;
        }
    }
    out
}

/// Squared Euclidean distance transform (Felzenszwalb & Huttenlocher).
/// With `to_inside` the distance of every pixel to the nearest inside pixel,
/// otherwise to the nearest outside pixel.
fn edt(inside: &[bool], n: usize, to_inside: bool) -> Vec<f32> {
    const INF: f32 = 1e20;
    let mut grid: Vec<f32> = inside
        .iter()
        .map(|&b| if b == to_inside { 0.0 } else { INF })
        .collect();
    let mut f = vec![0.0f32; n];
    let mut d = vec![0.0f32; n];
    let mut v = vec![0usize; n];
    let mut z = vec![0.0f32; n + 1];
    for x in 0..n {
        for y in 0..n {
            f[y] = grid[y * n + x];
        }
        edt_1d(&f, &mut d, &mut v, &mut z);
        for y in 0..n {
            grid[y * n + x] = d[y];
        }
    }
    for y in 0..n {
        f.copy_from_slice(&grid[y * n..(y + 1) * n]);
        edt_1d(&f, &mut d, &mut v, &mut z);
        grid[y * n..(y + 1) * n].copy_from_slice(&d);
    }
    grid
}

fn edt_1d(f: &[f32], d: &mut [f32], v: &mut [usize], z: &mut [f32]) {
    let n = f.len();
    let mut k = 0usize;
    v[0] = 0;
    z[0] = f32::NEG_INFINITY;
    z[1] = f32::INFINITY;
    for q in 1..n {
        let qf = q as f32;
        loop {
            let p = v[k];
            let pf = p as f32;
            let s = ((f[q] + qf * qf) - (f[p] + pf * pf)) / (2.0 * qf - 2.0 * pf);
            if s <= z[k] {
                if k == 0 {
                    v[0] = q;
                    z[0] = f32::NEG_INFINITY;
                    z[1] = f32::INFINITY;
                    break;
                }
                k -= 1;
                continue;
            }
            k += 1;
            v[k] = q;
            z[k] = s;
            z[k + 1] = f32::INFINITY;
            break;
        }
    }
    k = 0;
    for (q, dq) in d.iter_mut().enumerate().take(n) {
        let qf = q as f32;
        while z[k + 1] < qf {
            k += 1;
        }
        let p = v[k] as f32;
        *dq = (qf - p) * (qf - p) + f[v[k]];
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn edt_line() {
        let n = 8;
        let mut inside = vec![false; n * n];
        inside[3 * n + 3] = true;
        let d = edt(&inside, n, true);
        assert_eq!(d[3 * n + 3], 0.0);
        assert_eq!(d[3 * n + 5], 4.0);
        assert_eq!(d[5 * n + 5], 8.0);
    }

    #[test]
    fn atlas_has_needed_glyphs() {
        let a = Atlas::build();
        assert!(a.kana_count >= 50, "katakana present");
        assert!(a.has('ア') && a.has('ン'));
        for c in "Az09.ěščřžýáíéůú│█›·".chars() {
            assert!(a.has(c), "missing {c}");
        }
        assert_eq!(a.glyph('0') as u32, a.digit_start);
        // Dynamic CJK: Japanese from M PLUS, Chinese from Noto Sans SC.
        a.set_sync(true);
        for c in "凡例ヘルプ图例帮助".chars() {
            let g = a.glyph(c);
            assert!(g as usize >= a.count, "{c} should be dynamic");
            assert_ne!(g, a.glyph('?'), "{c} missing");
        }
        assert!(a.take_dirty().len() >= 8);
        assert!(is_wide('图') && !is_wide('ｱ') && !is_wide('a'));
        assert_eq!(text_cols("a图"), 3);
        // 'A' must contain ink: its cell centre region should be > 0.5 somewhere.
        let (gx, gy) = Atlas::cell_origin(a.glyph('A'));
        let mut maxv = 0;
        for y in 0..CELL {
            for x in 0..CELL {
                maxv = maxv.max(a.pixels[((gy + y) * ATLAS_SIZE + gx + x) as usize]);
            }
        }
        assert!(maxv > 160);
        // Condensed katakana must have ink and stay within a half-width cell.
        let (gx, gy) = Atlas::cell_origin(a.kana_start as u16 + 11);
        let mut ink_cols = 0;
        for x in 0..CELL {
            if (0..CELL).any(|y| a.pixels[((gy + y) * ATLAS_SIZE + gx + x) as usize] > 128) {
                ink_cols += 1;
            }
        }
        assert!(ink_cols > 8 && ink_cols < 40, "kana ink width {ink_cols}");
    }
}
