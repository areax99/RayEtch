//! Incorporamento (nesting), reference pictures 45-48: the original's NestingDialog (its two
//! modes, padding, edge buffer and three switches) and TrueNestDialog (orientation steps and search
//! times) with RayEtch's own nesting engine.
//!
//! The original (NestingDialog::DoNesting 0x1008c5f40) nests the selection into a selected
//! rectangle that isn't turned (QuickNest::GetTargetRect 0x100231560, PathShape::IsRectangle) and
//! refuses without one ("Select shapes and a target rectangle to nest into."). RayEtch says which
//! sheet it will use, shades it on the canvas while the window is open, and falls back to the work
//! area. "Incorporamento rapido" (QuickNest::NestSelected 0x100230430) turns each object to its
//! smallest box (GetMinimizedOBB 0x100231d60) and packs the boxes once (NestOptimizer::Execute);
//! "Incorporamento vero" (TrueNest, a paid extra there) packs the real outlines with the Sparrow
//! library, turning objects by the step chosen, for the time chosen. Defaults from
//! Preferences::Preferences 0x10098b338: padding and edge buffer 0 mm (+0x74/+0x7c), the three
//! switches on (+0x72/+0x78/+0x80), the quick mode (+0x84 = 0); TrueNestDialog's lists start at
//! 1° and 15 s.
//!
//! Beyond the original (the person asked for a nest more efficient than it):
//! - quick: several packing rules and orders are tried and the tightest layout is kept;
//! - true: free; it searches on every processor core, shows the best layout on the canvas as it
//!   improves, stops by itself once it stops improving, and can be stopped early keeping what it
//!   found; the quick layout competes too, so it is never worse than the quick nest;
//! - true: small objects can go inside the holes of bigger cut ones (part in part);
//! - true: besides the steps chosen, each object also tries the turn of its smallest box;
//! - both: shapes already on the sheet that aren't nested (and locked ones) are kept clear of;
//!   copies of one object are drawn once and placed much faster than different objects.

use crate::app::RayEtch;
use crate::i18n::{tr, trf};
use crate::model::{CutMode, Geometry, P2, Polyline, Shape};
use eframe::egui;
use std::cmp::Reverse;
use std::collections::HashMap;
use std::hash::{Hash, Hasher};
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering::Relaxed};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

const PREFS: &str = "nest_prefs.json";

/// Cells on the sheet for the true nest: small enough for detail, few enough to stay quick.
const SHEET_CELLS: f64 = 500_000.0;

/// TrueNestDialog::TrueNestDialog 0x1008c2748: "Allowed Orientations" (the step objects are turned
/// by, the int list at 0x1019260c8) and "Optimize" ("Express (15 s)", "Compact (45 s)",
/// "Standard (1.5 m)", "Thorough (4 m)").
pub const STEPS: [u32; 10] = [1, 2, 3, 5, 10, 15, 30, 45, 90, 180];
pub const TIMES: [u32; 4] = [15, 45, 90, 240];

/// The Incorporamento window's choices, kept between uses like the original keeps them.
#[derive(serde::Serialize, serde::Deserialize, Clone, Debug, PartialEq)]
#[serde(default)]
pub struct NestOptions {
    /// "Incorporamento rapido" (else "Incorporamento vero")
    pub quick: bool,
    /// "Riempimento": mm kept between objects
    pub padding: f64,
    /// "Buffer di bordo": mm kept from the edge of the sheet or work area
    pub edge: f64,
    /// "Blocca gli oggetti interni": objects inside another one move with it
    pub lock_inner: bool,
    /// "Blocca gli oggetti per la rotazione": objects keep their orientation
    pub lock_rotation: bool,
    /// "Multipagina": what doesn't fit goes on new pages
    pub multipage: bool,
    /// RayEtch: small objects may go inside the holes of bigger cut ones (true nest)
    pub holes: bool,
    /// "Orientamenti consentiti" (true nest): the step objects are turned by, degrees
    pub step: u32,
    /// "Ottimizza" (true nest): the longest it looks for better layouts, seconds
    pub seconds: u32,
}

impl Default for NestOptions {
    fn default() -> Self {
        // the true nest's two lists start at their first entries (setCurrentIndex(0)): 1° and 15 s
        NestOptions { quick: true, padding: 0.0, edge: 0.0, lock_inner: true, lock_rotation: true, multipage: true, holes: true, step: 1, seconds: 15 }
    }
}

/// The saved choices; a step or time not in the lists (an older RayEtch's) becomes the first.
pub fn load_options() -> NestOptions {
    let mut o: NestOptions = crate::i18n::load_json(PREFS).unwrap_or_default();
    if !STEPS.contains(&o.step) {
        o.step = STEPS[0];
    }
    if !TIMES.contains(&o.seconds) {
        o.seconds = TIMES[0];
    }
    o
}

/// The Incorporamento window while open: its choices and the sheet the objects will go into.
pub struct NestDialog {
    pub o: NestOptions,
    /// a selected rectangle that can be the sheet, and its width and height (mm)
    pub rect: Option<(u64, f64, f64)>,
    /// nest into that rectangle (else into the work area)
    pub use_rect: bool,
}

/// The sheet: the target rectangle or the work area (mm: its top-left corner, y up, and size).
#[derive(Clone, Copy, Debug)]
struct Area {
    x0: f64,
    top: f64,
    w: f64,
    h: f64,
}

/// How an outline takes up the sheet.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Fill {
    /// a cut outline: its inside by the even-odd rule with the object's other cut outlines, so
    /// its holes stay free for other objects
    Holed,
    /// inside and holes alike (text, pictures, engraved shapes, holes not used)
    Solid,
    /// just its line (a cut shape that stays put: the material inside it is still there)
    Line,
}

/// One object to nest (a shape, a group, or a shape with what is inside it): its shapes, their
/// outlines in world mm, and the point it turns about.
#[derive(Clone, Debug)]
struct Item {
    ids: Vec<u64>,
    paths: Vec<(Polyline, Fill)>,
    centre: P2,
}

fn bounds<'a>(pts: impl Iterator<Item = &'a P2>) -> (P2, P2) {
    let mut lo = [f64::INFINITY; 2];
    let mut hi = [f64::NEG_INFINITY; 2];
    for p in pts {
        lo[0] = lo[0].min(p[0]);
        lo[1] = lo[1].min(p[1]);
        hi[0] = hi[0].max(p[0]);
        hi[1] = hi[1].max(p[1]);
    }
    (lo, hi)
}

impl Item {
    fn bounds(&self) -> (P2, P2) {
        bounds(self.paths.iter().flat_map(|(pl, _)| pl.pts.iter()))
    }
}

/// The same number for objects of the same shape (copies), wherever they are.
fn item_key(it: &Item) -> u64 {
    let mut h = std::hash::DefaultHasher::new();
    for (pl, f) in &it.paths {
        (pl.closed, *f as u8, pl.pts.len()).hash(&mut h);
        for p in &pl.pts {
            (((p[0] - it.centre[0]) * 1e4).round() as i64, ((p[1] - it.centre[1]) * 1e4).round() as i64).hash(&mut h);
        }
    }
    h.finish()
}

fn turn_about(p: P2, c: P2, deg: f64) -> P2 {
    let (s, k) = deg.to_radians().sin_cos();
    [c[0] + (p[0] - c[0]) * k - (p[1] - c[1]) * s, c[1] + (p[0] - c[0]) * s + (p[1] - c[1]) * k]
}

/// A shape whose outline is a rectangle with its sides along the axes (PathShape::IsRectangle):
/// one drawn as a rectangle and not turned, or any single closed outline with four square corners
/// (a rectangle whose nodes were edited, or one made of lines).
fn is_axis_rect(s: &Shape) -> bool {
    match s.geom {
        Geometry::Rect { .. } => return (s.rot / 90.0 - (s.rot / 90.0).round()).abs() < 1e-6,
        Geometry::Text { .. } | Geometry::Image { .. } => return false,
        _ => {}
    }
    let paths = s.world_paths();
    let [pl] = &paths[..] else { return false };
    if !pl.closed {
        return false;
    }
    let mut pts: Vec<P2> = Vec::new();
    for p in &pl.pts {
        if pts.last().is_none_or(|q: &P2| (q[0] - p[0]).hypot(q[1] - p[1]) > 1e-6) {
            pts.push(*p);
        }
    }
    if pts.len() > 1 && (pts[0][0] - pts[pts.len() - 1][0]).hypot(pts[0][1] - pts[pts.len() - 1][1]) <= 1e-6 {
        pts.pop();
    }
    let n = pts.len();
    if n < 4 {
        return false;
    }
    // the corners: where the outline turns
    let corners: Vec<P2> = (0..n)
        .filter(|&i| {
            let (a, b, c) = (pts[(i + n - 1) % n], pts[i], pts[(i + 1) % n]);
            let cross = (b[0] - a[0]) * (c[1] - b[1]) - (b[1] - a[1]) * (c[0] - b[0]);
            let len = (b[0] - a[0]).hypot(b[1] - a[1]) * (c[0] - b[0]).hypot(c[1] - b[1]);
            cross.abs() > 1e-6 * len.max(1e-12)
        })
        .map(|i| pts[i])
        .collect();
    if corners.len() != 4 {
        return false;
    }
    let (lo, hi) = bounds(corners.iter());
    let tol = 1e-4 * (hi[0] - lo[0]).max(hi[1] - lo[1]).max(1e-9);
    hi[0] - lo[0] > tol
        && hi[1] - lo[1] > tol
        && corners.iter().all(|p| ((p[0] - lo[0]).abs() < tol || (p[0] - hi[0]).abs() < tol) && ((p[1] - lo[1]).abs() < tol || (p[1] - hi[1]).abs() < tol))
}

/// Where one object goes: its page (0: the one shown, then new ones after it), a turn about its
/// centre (degrees, counter-clockwise), then a move (mm).
#[derive(Clone, Copy, Debug)]
pub struct Placement {
    item: usize,
    page: usize,
    deg: f64,
    dx: f64,
    dy: f64,
}

/// What a nest works on.
struct Setup {
    items: Vec<Item>,
    area: Area,
    target: Option<u64>,
    /// outlines that stay put on the sheet and are kept clear of
    fixed: Vec<(Polyline, Fill)>,
}

/// One point inside a closed ring (even-odd).
fn in_ring(p: P2, r: &[P2]) -> bool {
    let n = r.len();
    let mut inside = false;
    let mut j = n - 1;
    for i in 0..n {
        let (a, b) = (r[i], r[j]);
        if (a[1] > p[1]) != (b[1] > p[1]) && p[0] < a[0] + (p[1] - a[1]) / (b[1] - a[1]) * (b[0] - a[0]) {
            inside = !inside;
        }
        j = i;
    }
    inside
}

/// "Blocca gli oggetti interni" (QuickNest::PropagateTransformAlongTree 0x100232bd8): an object
/// lying inside another one's outline joins it, so it moves (and turns) with it.
fn merge_inner(items: Vec<Item>) -> Vec<Item> {
    let n = items.len();
    let boxes: Vec<(P2, P2)> = items.iter().map(|it| it.bounds()).collect();
    let size = |i: usize| (boxes[i].1[0] - boxes[i].0[0]) * (boxes[i].1[1] - boxes[i].0[1]);
    let within = |a: (P2, P2), b: (P2, P2)| a.0[0] >= b.0[0] && a.0[1] >= b.0[1] && a.1[0] <= b.1[0] && a.1[1] <= b.1[1];
    let inside = |a: &Item, b: &Item| {
        let rings: Vec<&[P2]> = b.paths.iter().filter(|(pl, _)| pl.closed && pl.pts.len() >= 3).map(|(pl, _)| &pl.pts[..]).collect();
        let pts: Vec<P2> = a.paths.iter().flat_map(|(pl, _)| pl.pts.iter().copied()).collect();
        let step = (pts.len() / 64).max(1);
        !rings.is_empty() && !pts.is_empty() && pts.iter().step_by(step).all(|p| rings.iter().any(|r| in_ring(*p, r)))
    };
    // each object's nearest container: the smallest bigger one whose outline holds it
    let mut parent: Vec<Option<usize>> = vec![None; n];
    for i in 0..n {
        for j in 0..n {
            if i == j || size(j) <= size(i) || !within(boxes[i], boxes[j]) || parent[i].is_some_and(|p| size(p) <= size(j)) {
                continue;
            }
            if inside(&items[i], &items[j]) {
                parent[i] = Some(j);
            }
        }
    }
    let root = |mut i: usize| {
        while let Some(p) = parent[i] {
            i = p;
        }
        i
    };
    let roots: Vec<usize> = (0..n).map(root).collect();
    let mut slot: HashMap<usize, usize> = HashMap::new();
    let mut out: Vec<Item> = Vec::new();
    for (i, it) in items.into_iter().enumerate() {
        match slot.get(&roots[i]) {
            Some(&k) => {
                out[k].ids.extend(it.ids);
                out[k].paths.extend(it.paths);
            }
            None => {
                slot.insert(roots[i], out.len());
                out.push(it);
            }
        }
    }
    // a container keeps its own middle as the point it turns about
    for it in out.iter_mut() {
        let (lo, hi) = it.bounds();
        it.centre = [(lo[0] + hi[0]) / 2.0, (lo[1] + hi[1]) / 2.0];
    }
    out
}

// ---------------------------------------------------------------- drawing into cells

/// Cells of outlines in a grid of `w` × `h` cells `cell` mm wide whose top-left corner is at
/// (`left`, `top`) mm, rows going down: every line's cells, and the inside of the closed ones
/// (the Holed ones together by the even-odd rule, so their holes stay free; each Solid one whole).
fn draw(paths: &[(&[P2], bool, Fill)], left: f64, top: f64, cell: f64, w: usize, h: usize) -> Vec<bool> {
    let mut g = vec![false; w * h];
    if w == 0 || h == 0 {
        return g;
    }
    let mut holed: Vec<Vec<f64>> = vec![Vec::new(); h];
    let mut solid: Vec<Vec<f64>> = vec![Vec::new(); h];
    for &(pts, closed, fill) in paths {
        if !closed || fill == Fill::Line || pts.len() < 3 {
            continue;
        }
        let rows = if fill == Fill::Holed { &mut holed } else { &mut solid };
        let mut touched: Vec<usize> = Vec::new();
        let n = pts.len();
        for i in 0..n {
            let (a, b) = (pts[i], pts[(i + 1) % n]);
            if a[1] == b[1] {
                continue;
            }
            // the rows whose middle line this edge may cross
            let r0 = ((top - a[1].max(b[1])) / cell - 0.5).floor().max(0.0) as usize;
            let r1 = (top - a[1].min(b[1])) / cell - 0.5;
            if r1 < 0.0 {
                continue;
            }
            for r in r0..=(r1.ceil() as usize).min(h - 1) {
                let y = top - (r as f64 + 0.5) * cell;
                if (a[1] > y) != (b[1] > y) {
                    rows[r].push(a[0] + (y - a[1]) / (b[1] - a[1]) * (b[0] - a[0]));
                    if fill == Fill::Solid {
                        touched.push(r);
                    }
                }
            }
        }
        // a solid outline is filled on its own, so outlines inside it can't cut holes in it
        if fill == Fill::Solid {
            touched.sort_unstable();
            touched.dedup();
            for r in touched {
                fill_pairs(&mut g[r * w..(r + 1) * w], &mut solid[r], left, cell);
                solid[r].clear();
            }
        }
    }
    for (r, xs) in holed.iter_mut().enumerate() {
        if !xs.is_empty() {
            fill_pairs(&mut g[r * w..(r + 1) * w], xs, left, cell);
        }
    }
    for &(pts, closed, _) in paths {
        let n = pts.len();
        if n == 1 {
            mark_line(&mut g, w, h, pts[0], pts[0], left, top, cell);
        }
        let segs = if closed { n } else { n.saturating_sub(1) };
        for i in 0..segs {
            mark_line(&mut g, w, h, pts[i], pts[(i + 1) % n], left, top, cell);
        }
    }
    g
}

/// Fill a row between pairs of crossings, counting every cell they reach into.
fn fill_pairs(row: &mut [bool], xs: &mut [f64], left: f64, cell: f64) {
    xs.sort_by(|a, b| a.total_cmp(b));
    let w = row.len();
    for p in xs.chunks_exact(2) {
        let c0 = (((p[0] - left) / cell).floor().max(0.0) as usize).min(w);
        let c1 = (((p[1] - left) / cell).ceil().max(0.0) as usize).min(w);
        if c1 > c0 {
            row[c0..c1].iter_mut().for_each(|c| *c = true);
        }
    }
}

/// Every cell a segment passes through.
#[allow(clippy::too_many_arguments)]
fn mark_line(g: &mut [bool], w: usize, h: usize, a: P2, b: P2, left: f64, top: f64, cell: f64) {
    let (ax, ay) = ((a[0] - left) / cell, (top - a[1]) / cell);
    let (bx, by) = ((b[0] - left) / cell, (top - b[1]) / cell);
    let (mut cx, mut cy) = (ax.floor() as i64, ay.floor() as i64);
    let (ex, ey) = (bx.floor() as i64, by.floor() as i64);
    let (dx, dy) = (bx - ax, by - ay);
    let (sx, sy) = (if dx > 0.0 { 1 } else { -1 }, if dy > 0.0 { 1 } else { -1 });
    let tdx = if dx != 0.0 { 1.0 / dx.abs() } else { f64::INFINITY };
    let tdy = if dy != 0.0 { 1.0 / dy.abs() } else { f64::INFINITY };
    let mut tx = if dx > 0.0 { (cx as f64 + 1.0 - ax) * tdx } else if dx < 0.0 { (ax - cx as f64) * tdx } else { f64::INFINITY };
    let mut ty = if dy > 0.0 { (cy as f64 + 1.0 - ay) * tdy } else if dy < 0.0 { (ay - cy as f64) * tdy } else { f64::INFINITY };
    let mut set = |x: i64, y: i64| {
        if x >= 0 && y >= 0 && (x as usize) < w && (y as usize) < h {
            g[y as usize * w + x as usize] = true;
        }
    };
    set(cx, cy);
    let steps = (ex - cx).abs() + (ey - cy).abs();
    for _ in 0..steps.min(1 << 22) {
        if tx < ty {
            tx += tdx;
            cx += sx;
        } else {
            ty += tdy;
            cy += sy;
        }
        set(cx, cy);
    }
}

/// Runs of filled cells per row: (row, first, past the end).
fn runs(w: usize, h: usize, cells: &[bool]) -> Vec<(u32, u32, u32)> {
    let mut v = Vec::new();
    for r in 0..h {
        let mut c = 0;
        while c < w {
            if cells[r * w + c] {
                let s = c;
                while c < w && cells[r * w + c] {
                    c += 1;
                }
                v.push((r as u32, s as u32, c as u32));
            } else {
                c += 1;
            }
        }
    }
    v
}

/// The runs grown by a disc `g` cells wide (the padding kept round an object): (width, height,
/// runs), the drawing moved by `g` cells right and down.
fn dilate(plain: &[(u32, u32, u32)], pw: usize, ph: usize, g: usize) -> (usize, usize, Vec<(u32, u32, u32)>) {
    if g == 0 {
        return (pw, ph, plain.to_vec());
    }
    let (gw, gh) = (pw + 2 * g, ph + 2 * g);
    let half: Vec<u32> = (0..=g).map(|d| (((g * g - d * d) as f64).sqrt()).floor() as u32).collect();
    let mut rows: Vec<Vec<(u32, u32)>> = vec![Vec::new(); gh];
    let gg = g as u32;
    for &(r, a, b) in plain {
        for dy in 0..=2 * g {
            let k = half[dy.abs_diff(g)];
            rows[r as usize + dy].push((a + gg - k, b + gg + k));
        }
    }
    let mut out = Vec::new();
    for (r, row) in rows.iter_mut().enumerate() {
        row.sort_unstable();
        let mut cur: Option<(u32, u32)> = None;
        for &(a, b) in row.iter() {
            cur = match cur {
                Some((ca, cb)) if a <= cb => Some((ca, cb.max(b))),
                Some((ca, cb)) => {
                    out.push((r as u32, ca, cb));
                    Some((a, b))
                }
                None => Some((a, b)),
            };
        }
        if let Some((a, b)) = cur {
            out.push((r as u32, a, b));
        }
    }
    (gw, gh, out)
}

/// One object drawn turned by `deg`.
struct Turn {
    deg: f64,
    /// a quarter turn or one lining up the object's smallest box: always tried
    coarse: bool,
    /// the turned outline's left and top from the object's centre (mm): the corner of its cell
    /// (0, 0); copies of an object share their turns
    left: f64,
    top: f64,
    pw: usize,
    ph: usize,
    /// its runs, widest first (they meet what's in the way soonest)
    plain: Vec<(u32, u32, u32)>,
    gw: usize,
    gh: usize,
    /// grown by the padding, widest first; empty without padding (the plain runs serve)
    grown: Vec<(u32, u32, u32)>,
    cells: u64,
    /// the same for the same drawing: copies of an object share where they were last refused
    key: u64,
}

impl Turn {
    /// The runs tested against the sheet.
    fn probe(&self) -> &[(u32, u32, u32)] {
        if self.grown.is_empty() { &self.plain } else { &self.grown }
    }

    /// `it` turned by `deg` and drawn, or None when in this turn it is too big for a sheet of
    /// `fits` cells (width, height: the edge buffer already taken off).
    fn draw(it: &Item, (deg, coarse): (f64, bool), cell: f64, grow: usize, fits: (usize, usize)) -> Option<Turn> {
        let pts: Vec<(Vec<P2>, bool, Fill)> = it.paths.iter().map(|(pl, f)| (pl.pts.iter().map(|p| turn_about(*p, it.centre, deg)).collect(), pl.closed, *f)).collect();
        let (lo, hi) = bounds(pts.iter().flat_map(|(v, _, _)| v.iter()));
        // an outline ending exactly on a cell's edge doesn't take the next cell: two halves fit
        let pw = (((hi[0] - lo[0]) / cell - 1e-6).ceil() as usize).max(1);
        let ph = (((hi[1] - lo[1]) / cell - 1e-6).ceil() as usize).max(1);
        if pw + 2 * grow > fits.0 || ph + 2 * grow > fits.1 {
            return None;
        }
        let refs: Vec<(&[P2], bool, Fill)> = pts.iter().map(|(v, c, f)| (&v[..], *c, *f)).collect();
        let cells = draw(&refs, lo[0], hi[1], cell, pw, ph);
        let mut plain = runs(pw, ph, &cells);
        let count = cells.iter().filter(|c| **c).count() as u64;
        let mut hs = std::hash::DefaultHasher::new();
        (pw, ph, grow, &plain).hash(&mut hs);
        let (gw, gh, mut grown) = if grow > 0 { dilate(&plain, pw, ph, grow) } else { (pw, ph, Vec::new()) };
        grown.sort_by_key(|&(_, a, b)| Reverse(b - a));
        plain.sort_by_key(|&(_, a, b)| Reverse(b - a));
        Some(Turn { deg, coarse, left: lo[0] - it.centre[0], top: hi[1] - it.centre[1], pw, ph, plain, gw, gh, grown, cells: count, key: hs.finish() })
    }
}

// ---------------------------------------------------------------- the sheet

/// The sheet's filled cells: for each row, the next filled cell at or after each column, so an
/// object being placed jumps straight past what's in its way.
struct Sheet {
    w: usize,
    h: usize,
    next: Vec<u32>,
}

impl Sheet {
    fn new(w: usize, h: usize) -> Self {
        Sheet { w, h, next: vec![w as u32; h * (w + 1)] }
    }

    fn fill(&mut self, r: usize, c0: usize, c1: usize) {
        let c1 = c1.min(self.w);
        if r >= self.h || c0 >= c1 {
            return;
        }
        let s = r * (self.w + 1);
        let row = &mut self.next[s..s + self.w + 1];
        for (c, v) in row.iter_mut().enumerate().take(c1).skip(c0) {
            *v = c as u32;
        }
        // the free cells before the run now meet it
        let mut c = c0;
        while c > 0 {
            c -= 1;
            if row[c] == c as u32 {
                break;
            }
            row[c] = row[c].min(c0 as u32);
        }
    }
}

/// Where a drawing first fits: its grown drawing's top-left cell (row, column), or the row above
/// which it fits nowhere (past the sheet's end: nowhere at all).
#[derive(Clone, Copy, Debug, PartialEq)]
enum Fit {
    At(usize, usize),
    NotAbove(usize),
}

/// The top-most, then left-most place for `t`, looking from `from` (row, column) on, no lower
/// than row `max_y` and with its right side no further than column `right` (None: the sheet's).
fn first_fit(sheet: &Sheet, t: &Turn, margin: usize, from: (usize, usize), max_y: usize, right: Option<usize>) -> Fit {
    if t.gw + 2 * margin > sheet.w || t.gh + 2 * margin > sheet.h {
        return Fit::NotAbove(usize::MAX);
    }
    let stride = sheet.w + 1;
    let last = (sheet.h - t.gh - margin).min(max_y);
    let probe = t.probe();
    let right = right.unwrap_or(sheet.w - margin).min(sheet.w - margin);
    let (mut y, mut x0) = (from.0.max(margin), from.1.max(margin));
    while y <= last {
        let mut x = x0;
        'col: while x + t.gw <= right {
            for &(r, a, b) in probe {
                let o = sheet.next[(y + r as usize) * stride + x + a as usize] as usize;
                if o < x + b as usize {
                    x = o + 1 - a as usize;
                    continue 'col;
                }
            }
            return Fit::At(y, x);
        }
        y += 1;
        x0 = margin;
    }
    Fit::NotAbove(y)
}

// ---------------------------------------------------------------- the true nest

/// The true nest's grid: each object drawn in every turn it may take, the sheet, what's in the way.
struct Problem {
    /// per object its turns (copies share theirs) and the point it turns about
    parts: Vec<Arc<Vec<Turn>>>,
    centres: Vec<P2>,
    /// the sheet in cells, with a free border round it where an object's padding may reach
    w: usize,
    h: usize,
    border: usize,
    /// cells kept free at the sheet's edge beyond the border (the edge buffer)
    margin: usize,
    /// the padding in cells
    grow: usize,
    real_w: usize,
    real_h: usize,
    cell: f64,
    area: Area,
    fixed: Vec<(u32, u32, u32)>,
    multipage: bool,
}

/// The turns an object may take, each with whether it is always tried (a quarter turn, or one
/// lining up the object's smallest box): none when rotation is locked; else every step all round
/// and, at steps of 90° or finer, the turn of its smallest box and that turn's quarters.
fn turns_for(it: &Item, o: &NestOptions) -> Vec<(f64, bool)> {
    if o.lock_rotation {
        return vec![(0.0, true)];
    }
    let step = o.step.clamp(1, 360) as f64;
    let quarter = |a: f64| (a / 90.0 - (a / 90.0).round()).abs() < 1e-6;
    let mut v: Vec<(f64, bool)> = (0..).map(|k| k as f64 * step).take_while(|a| *a < 360.0 - 1e-9).map(|a| (a, quarter(a))).collect();
    let (_, _, deg) = min_box(it, true);
    if step <= 90.0 && deg.abs() > 0.01 {
        for q in 0..4 {
            let a = (deg + 90.0 * q as f64).rem_euclid(360.0);
            match v.iter_mut().find(|b| (b.0 - a).abs() < 0.01) {
                Some(b) => b.1 = true,
                None => v.push((a, true)),
            }
        }
    }
    v
}

impl Problem {
    fn build(items: &[Item], fixed: &[(Polyline, Fill)], area: Area, o: &NestOptions, threads: usize) -> Problem {
        let cell = (area.w * area.h / SHEET_CELLS).sqrt().max(0.1);
        let wr = ((area.w / cell + 1e-6).floor() as usize).max(1);
        let hr = ((area.h / cell + 1e-6).floor() as usize).max(1);
        let grow = (o.padding.max(0.0) / cell).ceil() as usize;
        let edge = (o.edge.max(0.0) / cell).ceil() as usize;
        let (border, margin) = (grow.saturating_sub(edge), edge.saturating_sub(grow));
        let (w, h) = (wr + 2 * border, hr + 2 * border);
        let fits = (w.saturating_sub(2 * margin), h.saturating_sub(2 * margin));
        // copies of one object are drawn once and share their turns
        let mut first: HashMap<u64, usize> = HashMap::new();
        let mut uniq: Vec<usize> = Vec::new();
        let which: Vec<usize> = items
            .iter()
            .enumerate()
            .map(|(i, it)| {
                *first.entry(item_key(it)).or_insert_with(|| {
                    uniq.push(i);
                    uniq.len() - 1
                })
            })
            .collect();
        let angles: Vec<Vec<(f64, bool)>> = uniq.iter().map(|&i| turns_for(&items[i], o)).collect();
        // every object in every turn, shared out between the cores
        let mut drawn: Vec<Vec<Turn>> = (0..uniq.len()).map(|_| Vec::new()).collect();
        let chunk = uniq.len().div_ceil(threads.max(1)).max(1);
        std::thread::scope(|s| {
            for (k, slot) in drawn.chunks_mut(chunk).enumerate() {
                let (angles, uniq) = (&angles, &uniq);
                s.spawn(move || {
                    for (j, out) in slot.iter_mut().enumerate() {
                        let u = k * chunk + j;
                        for &deg in &angles[u] {
                            // a turn too big for the sheet, or drawing the same cells as another, adds nothing
                            if let Some(t) = Turn::draw(&items[uniq[u]], deg, cell, grow, fits)
                                && !out.iter().any(|v: &Turn| v.key == t.key)
                            {
                                out.push(t);
                            }
                        }
                    }
                });
            }
        });
        let drawn: Vec<Arc<Vec<Turn>>> = drawn.into_iter().map(Arc::new).collect();
        let parts = which.iter().map(|&u| drawn[u].clone()).collect();
        let refs: Vec<(&[P2], bool, Fill)> = fixed.iter().map(|(pl, f)| (&pl.pts[..], pl.closed, *f)).collect();
        let cells = draw(&refs, area.x0, area.top, cell, wr, hr);
        let b = border as u32;
        let fixed = runs(wr, hr, &cells).into_iter().map(|(r, a, c)| (r + b, a + b, c + b)).collect();
        let centres = items.iter().map(|it| it.centre).collect();
        Problem { parts, centres, w, h, border, margin, grow, real_w: wr, real_h: hr, cell, area, fixed, multipage: o.multipage }
    }
}

#[derive(Clone, Copy, Debug)]
struct Spot {
    page: u32,
    turn: u32,
    x: u32,
    y: u32,
}

/// What makes a layout better, in turn: more objects placed, more of their area placed, fewer
/// pages, the smallest strip of the last page used (the rest stays free as one whole strip),
/// then the least height used.
type Key = (Reverse<usize>, Reverse<u64>, usize, usize, usize);

#[derive(Clone)]
struct Layout {
    at: Vec<Option<Spot>>,
    pages: usize,
    used: usize,
    /// cells of the box holding the last page's objects
    boxed: usize,
    placed: usize,
    cells: u64,
}

impl Layout {
    fn key(&self) -> Key {
        (Reverse(self.placed), Reverse(self.cells), self.pages, self.boxed, self.used)
    }
}

/// Random turns each object tries in a sampled layout, besides the always-tried ones and the one
/// it has in the best layout so far.
const SAMPLE: usize = 6;

/// Steps either side of an object's chosen turn it also tries, to fine-tune the fit.
const REFINE: usize = 6;

/// Place the objects in `order`, filling the sheet down from the top using the least width
/// (`low`) or across from the left using the least height, each object in the turn that grows
/// the strip used least. Each
/// object tries every turn, or with `pick` (fine steps: 1° gives 360 turns) only the quarter
/// turns, its turn in the best layout so far (`pick`'s list) and a few at random, so a layout
/// stays quick and the search still meets every turn.
fn lay_out(p: &Problem, order: &[usize], low: bool, mut pick: Option<(&mut Rng, &[Option<u32>])>) -> Layout {
    let mut at = vec![None; p.parts.len()];
    let mut todo: Vec<usize> = order.to_vec();
    let (mut page, mut pages, mut used, mut boxed, mut placed, mut cells) = (0usize, 0usize, 0usize, 0usize, 0usize, 0u64);
    loop {
        let mut sheet = Sheet::new(p.w, p.h);
        if page == 0 {
            for &(r, a, b) in &p.fixed {
                sheet.fill(r as usize, a as usize, b as usize);
            }
        }
        // where each drawing was last looked for: the sheet only fills up, so nothing before it fits
        let mut memo: HashMap<u64, (usize, usize)> = HashMap::new();
        let mut rest = Vec::new();
        let (mut here, mut bottom, mut env_r, mut env_b) = (0usize, 0usize, 0usize, 0usize);
        let mut cand: Vec<usize> = Vec::new();
        for &i in &todo {
            let turns = &p.parts[i];
            cand.clear();
            match pick.as_mut() {
                Some((rng, keep)) if turns.len() > 2 * SAMPLE => {
                    let n = turns.len();
                    cand.extend(turns.iter().enumerate().filter(|(_, t)| t.coarse).map(|(k, _)| k));
                    let kept = keep.get(i).copied().flatten().map(|k| k as usize);
                    if let Some(k) = kept {
                        cand.push(k);
                    }
                    // half of them a few steps either side of the best turn so far, to fine-tune it
                    for j in 0..SAMPLE {
                        cand.push(match kept {
                            Some(k) if j % 2 == 0 => {
                                let d = 1 + rng.below(3);
                                if rng.below(2) == 0 { (k + d) % n } else { (k + n - d) % n }
                            }
                            _ => rng.below(n),
                        });
                    }
                    cand.sort_unstable();
                    cand.dedup();
                }
                _ => cand.extend(0..turns.len()),
            }
            // `low`: down the sheet from the top, column after column from the left, using the least
            // width (a strip of the whole height stays free on the right); else across it from
            // the left, row after row from the top, using the least height (a strip of the whole
            // width stays free below). The person's choice: a piece of wood's leftover is easy to
            // use again only as a full strip, not round a cluster in a corner.
            let g = p.grow;
            let mut best: Option<((usize, usize, usize), usize, usize, usize)> = None;
            let offer = |best: &mut Option<((usize, usize, usize), usize, usize, usize)>, t: &Turn, k: usize, f: Fit| {
                if let Fit::At(y, x) = f {
                    let (r, b) = (env_r.max(x + g + t.pw), env_b.max(y + g + t.ph));
                    let sc = if low { (r, y + t.gh, x) } else { (b, x, y) };
                    if best.is_none_or(|bb| sc < bb.0) {
                        *best = Some((sc, y, x, k));
                    }
                }
            };
            if low {
                // within the width used so far, then a little wider each time until it fits
                let step = (cand.iter().map(|&k| turns[k].gw).min().unwrap_or(1) / 4).max(1);
                let full = p.w - p.margin;
                let mut right = if here > 0 { env_r + g } else { p.margin + step };
                loop {
                    for &k in &cand {
                        let t = &turns[k];
                        let from = memo.get(&t.key).copied().unwrap_or((0, 0));
                        offer(&mut best, t, k, first_fit(&sheet, t, p.margin, from, usize::MAX, Some(right.min(full))));
                    }
                    if best.is_some() || right >= full {
                        break;
                    }
                    right += step;
                }
            } else {
                // within the height used so far, then the highest place anywhere
                if here > 0 {
                    for &k in &cand {
                        let t = &turns[k];
                        let from = memo.get(&t.key).copied().unwrap_or((0, 0));
                        if let Some(max_y) = (env_b + g).checked_sub(t.gh) {
                            offer(&mut best, t, k, first_fit(&sheet, t, p.margin, from, max_y, None));
                        }
                    }
                }
                if best.is_none() {
                    for &k in &cand {
                        let t = &turns[k];
                        let from = memo.get(&t.key).copied().unwrap_or((0, 0));
                        let f = first_fit(&sheet, t, p.margin, from, usize::MAX, None);
                        // a search over the whole sheet: nothing before what it found fits, now or later
                        memo.insert(t.key, match f {
                            Fit::At(y, x) => (y, x),
                            Fit::NotAbove(y) => (y, 0),
                        });
                        offer(&mut best, t, k, f);
                    }
                }
            }
            // fine steps: the turns either side of the best one, a few steps each way, so a point
            // can settle into a notch (the random turns only come near it now and then)
            if turns.len() > 2 * SAMPLE
                && let Some((sc, ..)) = best
            {
                let n = turns.len();
                let k0 = best.expect("found").3;
                for d in 1..=REFINE {
                    for kk in [(k0 + d) % n, (k0 + n - d) % n] {
                        if cand.contains(&kk) {
                            continue;
                        }
                        let t = &turns[kk];
                        let from = memo.get(&t.key).copied().unwrap_or((0, 0));
                        let f = if low {
                            first_fit(&sheet, t, p.margin, from, usize::MAX, Some(sc.0 + g))
                        } else {
                            match (sc.0 + g).checked_sub(t.gh) {
                                Some(max_y) => first_fit(&sheet, t, p.margin, from, max_y, None),
                                None => continue,
                            }
                        };
                        offer(&mut best, t, kk, f);
                    }
                }
            }
            match best {
                Some((_, y, x, k)) => {
                    let t = &p.parts[i][k];
                    for &(r, a, b) in &t.plain {
                        sheet.fill(y + p.grow + r as usize, x + p.grow + a as usize, x + p.grow + b as usize);
                    }
                    at[i] = Some(Spot { page: page as u32, turn: k as u32, x: x as u32, y: y as u32 });
                    bottom = bottom.max(y + p.grow + t.ph);
                    env_r = env_r.max(x + p.grow + t.pw);
                    env_b = env_b.max(y + p.grow + t.ph);
                    here += 1;
                    placed += 1;
                    // the same area in any turn, so turns don't tip the balance
                    cells += p.parts[i].first().map_or(0, |t| t.cells);
                }
                None => rest.push(i),
            }
        }
        if here > 0 {
            pages = page + 1;
            used = bottom.saturating_sub(p.border);
            // the strip used: its length times the sheet's other side
            boxed = if low { env_r.saturating_sub(p.border) * p.real_h } else { env_b.saturating_sub(p.border) * p.real_w };
        }
        // a new page that took nothing means the rest fit no page
        if !p.multipage || rest.is_empty() || (here == 0 && page > 0) {
            break;
        }
        todo = rest;
        page += 1;
    }
    Layout { at, pages, used, boxed, placed, cells }
}

fn placements(p: &Problem, l: &Layout) -> Vec<Placement> {
    l.at.iter()
        .enumerate()
        .filter_map(|(i, s)| {
            let s = (*s)?;
            let t = &p.parts[i][s.turn as usize];
            let col = (s.x as usize + p.grow) as f64 - p.border as f64;
            let row = (s.y as usize + p.grow) as f64 - p.border as f64;
            let (wx, wy) = (p.area.x0 + col * p.cell, p.area.top - row * p.cell);
            let c = p.centres[i];
            Some(Placement { item: i, page: s.page as usize, deg: t.deg, dx: wx - (c[0] + t.left), dy: wy - (c[1] + t.top) })
        })
        .collect()
}

/// A small, quick random number source (each thread its own).
struct Rng(u64);

impl Rng {
    fn new(seed: u64) -> Self {
        Rng((seed.wrapping_add(1)).wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1)
    }

    fn below(&mut self, n: usize) -> usize {
        let mut x = self.0;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.0 = x;
        (x % n.max(1) as u64) as usize
    }
}

/// A small change to an order: two neighbours swapped, two anywhere swapped, one moved, or the
/// other rule for picking turns.
fn mutate(order: &mut [usize], low: &mut bool, rng: &mut Rng) {
    let n = order.len();
    if n < 2 {
        *low = !*low;
        return;
    }
    match rng.below(12) {
        0 => *low = !*low,
        1..=6 => {
            let i = rng.below(n - 1);
            let j = (i + 1 + rng.below(3)).min(n - 1);
            order.swap(i, j);
        }
        7..=9 => {
            let (i, j) = (rng.below(n), rng.below(n));
            order.swap(i, j);
        }
        _ => {
            let (i, j) = (rng.below(n), rng.below(n));
            let x = order[i];
            if i < j {
                order.copy_within(i + 1..=j, i);
            } else if j < i {
                order.copy_within(j..i, j + 1);
            }
            order[j] = x;
        }
    }
}

/// Orders to start from: biggest first by area, box area, longest side, height, width, perimeter.
fn seed_orders(p: &Problem) -> Vec<Vec<usize>> {
    let n = p.parts.len();
    let stat = |i: usize| p.parts[i].first().map_or((0.0, 0.0, 0.0), |t| (t.cells as f64, t.pw as f64, t.ph as f64));
    let measures: [fn((f64, f64, f64)) -> f64; 6] = [|(c, _, _)| c, |(_, w, h)| w * h, |(_, w, h)| w.max(h), |(_, _, h)| h, |(_, w, _)| w, |(_, w, h)| w + h];
    let mut out: Vec<Vec<usize>> = Vec::new();
    for m in measures {
        let mut o: Vec<usize> = (0..n).collect();
        o.sort_by(|a, b| m(stat(*b)).total_cmp(&m(stat(*a))));
        if !out.contains(&o) {
            out.push(o);
        }
    }
    out
}

/// The best layout found so far, as moves, with what the window shows and what the search needs.
#[derive(Clone)]
struct Best {
    key: Key,
    places: Vec<Placement>,
    placed: usize,
    pages: usize,
    saved: f64,
    order: Vec<usize>,
    low: bool,
    /// each object's turn in this layout
    turns: Vec<Option<u32>>,
    /// where each object is (empty for the quick nest's layout)
    at: Vec<Option<Spot>>,
}

/// Shared between the search's threads and the window.
#[derive(Default)]
pub struct Shared {
    best: Mutex<Option<Best>>,
    /// counts the improvements, so the canvas shows each one once
    improved: AtomicU64,
    /// when the last improvement came, ms into the search
    last_ms: AtomicU64,
    /// layouts tried
    tries: AtomicU64,
    stop: AtomicBool,
    done: AtomicBool,
}

fn offer(p: &Problem, sh: &Shared, l: &Layout, order: &[usize], low: bool, t0: Instant) {
    let key = l.key();
    let mut b = sh.best.lock().unwrap_or_else(|e| e.into_inner());
    if b.as_ref().is_none_or(|cur| key < cur.key) {
        // the material outside the box holding the objects
        let sheet = (p.real_w * p.real_h).max(1);
        let saved = sheet.saturating_sub(l.boxed) as f64 / sheet as f64;
        let turns = l.at.iter().map(|s| s.map(|s| s.turn)).collect();
        *b = Some(Best { key, places: placements(p, l), placed: l.placed, pages: l.pages, saved, order: order.to_vec(), low, turns, at: l.at.clone() });
        sh.improved.fetch_add(1, Relaxed);
        sh.last_ms.store(t0.elapsed().as_millis() as u64, Relaxed);
    }
}

/// The quick nest's layout competes too, so the true nest never does worse than it: boxes fit
/// exactly where the cells lose a fraction of a cell at each object (four 50 mm squares in a
/// 100 mm sheet).
fn offer_quick(p: &Problem, sh: &Shared, places: Vec<Placement>, placed: usize, pages: usize, saved: f64) {
    if placed == 0 {
        return;
    }
    let cells: u64 = places.iter().map(|pl| p.parts[pl.item].first().map_or(0, |t| t.cells)).sum();
    let used = ((1.0 - saved) * p.area.h / p.cell).ceil() as usize;
    // its box is counted across the whole sheet: it wins on the objects it places, not on its shape
    let key = (Reverse(placed), Reverse(cells), pages, used * p.real_w, used);
    let mut b = sh.best.lock().unwrap_or_else(|e| e.into_inner());
    if b.as_ref().is_none_or(|cur| key < cur.key) {
        *b = Some(Best { key, places, placed, pages, saved, order: (0..p.parts.len()).collect(), low: true, turns: vec![None; p.parts.len()], at: Vec::new() });
        sh.improved.fetch_add(1, Relaxed);
    }
}

/// Compaction, as the original's true nest moves objects while it optimises: the objects furthest
/// along the strip are taken out one at a time and put back as near its start as they fit, in
/// any turn they may take (the strip's length found by halving), until a round moves none. Each
/// object that moves leaves room for the ones after it, so the strip shrinks.
fn compact(p: &Problem, l: &mut Layout, low: bool, rng: &mut Rng, stop: &dyn Fn() -> bool) {
    let g = p.grow;
    // half a second at most, so the search keeps going
    let until = Instant::now() + Duration::from_millis(500);
    let far = |l: &Layout, i: usize| {
        let s = l.at[i].expect("placed");
        let t = &p.parts[i][s.turn as usize];
        if low { s.x as usize + g + t.pw } else { s.y as usize + g + t.ph }
    };
    'pages: for page in 0..l.pages {
        for _round in 0..4 {
            let on: Vec<usize> = (0..l.at.len()).filter(|&i| l.at[i].is_some_and(|s| s.page as usize == page)).collect();
            // only the objects near the strip's end can shorten it: those within one object's
            // length of it, the furthest first, 16 at most
            let len = on.iter().map(|&i| far(l, i)).max().unwrap_or(0);
            let size = |i: usize| {
                let t = &p.parts[i][l.at[i].expect("placed").turn as usize];
                if low { t.pw } else { t.ph }
            };
            let reach = on.iter().map(|&i| size(i)).max().unwrap_or(0);
            let mut tail: Vec<usize> = on.iter().copied().filter(|&i| far(l, i) + reach > len).collect();
            tail.sort_by_key(|&i| Reverse(far(l, i)));
            tail.truncate(16);
            let mut moved = false;
            for &i in &tail {
                if stop() || Instant::now() >= until {
                    break 'pages;
                }
                // the sheet without this object
                let mut sheet = Sheet::new(p.w, p.h);
                if page == 0 {
                    for &(r, a, b) in &p.fixed {
                        sheet.fill(r as usize, a as usize, b as usize);
                    }
                }
                for &j in on.iter().filter(|&&j| j != i) {
                    let s = l.at[j].expect("placed");
                    for &(r, a, b) in &p.parts[j][s.turn as usize].plain {
                        sheet.fill(s.y as usize + g + r as usize, s.x as usize + g + a as usize, s.x as usize + g + b as usize);
                    }
                }
                let cur = far(l, i);
                let turns = &p.parts[i];
                let now = l.at[i].expect("placed").turn as usize;
                let mut cand: Vec<usize> = if turns.len() <= 24 {
                    (0..turns.len()).collect()
                } else {
                    let mut v: Vec<usize> = turns.iter().enumerate().filter(|(_, t)| t.coarse).map(|(k, _)| k).collect();
                    v.push(now);
                    for _ in 0..4 {
                        v.push(rng.below(turns.len()));
                    }
                    v
                };
                cand.sort_unstable();
                cand.dedup();
                let mut best: Option<(usize, usize, usize, usize)> = None;
                for &k in &cand {
                    let t = &turns[k];
                    let found = if low {
                        // the smallest right edge it fits with, by halving the limit
                        let lo = p.margin + t.gw;
                        let hi = (cur + g).saturating_sub(1).min(p.w - p.margin);
                        let fit = |right: usize| match first_fit(&sheet, t, p.margin, (0, 0), usize::MAX, Some(right)) {
                            Fit::At(y, x) => Some((y, x)),
                            Fit::NotAbove(_) => None,
                        };
                        if hi < lo {
                            None
                        } else if let Some(mut at) = fit(hi) {
                            let (mut a, mut b) = (lo, hi);
                            while a < b {
                                let m = (a + b) / 2;
                                match fit(m) {
                                    Some(q) => {
                                        at = q;
                                        b = m;
                                    }
                                    None => a = m + 1,
                                }
                            }
                            Some(at)
                        } else {
                            None
                        }
                    } else {
                        match first_fit(&sheet, t, p.margin, (0, 0), usize::MAX, None) {
                            Fit::At(y, x) => Some((y, x)),
                            Fit::NotAbove(_) => None,
                        }
                    };
                    if let Some((y, x)) = found {
                        let f = if low { x + g + t.pw } else { y + g + t.ph };
                        if f < cur && best.is_none_or(|b| f < b.0) {
                            best = Some((f, y, x, k));
                        }
                    }
                }
                if let Some((_, y, x, k)) = best {
                    l.at[i] = Some(Spot { page: page as u32, turn: k as u32, x: x as u32, y: y as u32 });
                    moved = true;
                }
            }
            if !moved {
                break;
            }
        }
    }
    // the last page's strip, measured again
    let last = l.pages.saturating_sub(1) as u32;
    let (mut r, mut b) = (0usize, 0usize);
    for (i, s) in l.at.iter().enumerate() {
        if let Some(s) = s.filter(|s| s.page == last) {
            let t = &p.parts[i][s.turn as usize];
            r = r.max(s.x as usize + g + t.pw);
            b = b.max(s.y as usize + g + t.ph);
        }
    }
    l.used = b.saturating_sub(p.border);
    l.boxed = if low { r.saturating_sub(p.border) * p.real_h } else { b.saturating_sub(p.border) * p.real_w };
}

/// A layout from its spots on one page: what is placed and how much of the strip it uses.
fn measure(p: &Problem, at: &[Option<Spot>], low: bool) -> Layout {
    let g = p.grow;
    let (mut r, mut b, mut placed, mut cells) = (0usize, 0usize, 0usize, 0u64);
    for (i, s) in at.iter().enumerate() {
        if let Some(s) = s {
            let t = &p.parts[i][s.turn as usize];
            r = r.max(s.x as usize + g + t.pw);
            b = b.max(s.y as usize + g + t.ph);
            placed += 1;
            cells += p.parts[i].first().map_or(0, |t| t.cells);
        }
    }
    let used = b.saturating_sub(p.border);
    let boxed = if low { r.saturating_sub(p.border) * p.real_h } else { used * p.real_w };
    Layout { at: at.to_vec(), pages: usize::from(placed > 0), used, boxed, placed, cells }
}

/// The squeeze, the original's true nest's way (Sparrow: a strip a little shorter, then the
/// objects moved until they all fit in it): from the best layout, the strip is cut 1% shorter;
/// the objects now beyond it are put back inside it where they fit, and when one doesn't, an
/// object near the strip's end is taken out to make room and goes back in later. When they all
/// fit, the shorter layout is offered. One short attempt per call, always from the best layout of
/// the moment. Only for a single page with every object placed.
fn squeeze(p: &Problem, sh: &Shared, rng: &mut Rng, t0: Instant, stop: &dyn Fn() -> bool) {
    let n = p.parts.len();
    let g = p.grow;
    let Some(b) = sh.best.lock().unwrap_or_else(|e| e.into_inner()).clone() else { return };
    if b.pages != 1 || b.placed < n || b.at.len() != n {
        return;
    }
    let low = b.low;
    let mut at = b.at.clone();
    let far = |i: usize, s: &Spot| {
        let t = &p.parts[i][s.turn as usize];
        if low { s.x as usize + g + t.pw } else { s.y as usize + g + t.ph }
    };
    let build = |at: &[Option<Spot>]| {
        let mut sheet = Sheet::new(p.w, p.h);
        for &(r, a, c) in &p.fixed {
            sheet.fill(r as usize, a as usize, c as usize);
        }
        for (j, s) in at.iter().enumerate() {
            if let Some(s) = s {
                for &(r, a, c) in &p.parts[j][s.turn as usize].plain {
                    sheet.fill(s.y as usize + g + r as usize, s.x as usize + g + a as usize, s.x as usize + g + c as usize);
                }
            }
        }
        sheet
    };
    let mut prev: Vec<u32> = at.iter().map(|s| s.map_or(0, |s| s.turn)).collect();
    {
        let len = (0..n).filter_map(|i| at[i].map(|s| far(i, &s))).max().unwrap_or(0);
        let target = len.saturating_sub((len.saturating_sub(p.border) / 100).max(1));
        // where object `i` fits with its far edge no further than the target, in its turn so far,
        // the turns either side of it, the quarter turns and a few at random
        let insert = |sheet: &Sheet, i: usize, prev: u32, rng: &mut Rng| -> Option<Spot> {
            let turns = &p.parts[i];
            let nt = turns.len();
            let mut cand: Vec<usize> = turns.iter().enumerate().filter(|(_, t)| t.coarse).map(|(k, _)| k).collect();
            let k0 = prev as usize % nt.max(1);
            for d in 0..=3.min(nt / 2) {
                cand.push((k0 + d) % nt);
                cand.push((k0 + nt - d) % nt);
            }
            for _ in 0..2 {
                cand.push(rng.below(nt));
            }
            cand.sort_unstable();
            cand.dedup();
            let mut best: Option<(usize, Spot)> = None;
            for k in cand {
                let t = &turns[k];
                let f = if low {
                    first_fit(sheet, t, p.margin, (0, 0), usize::MAX, Some(target + g))
                } else {
                    match (target + g).checked_sub(t.gh) {
                        Some(max_y) => first_fit(sheet, t, p.margin, (0, 0), max_y, None),
                        None => continue,
                    }
                };
                if let Fit::At(y, x) = f {
                    let s = Spot { page: 0, turn: k as u32, x: x as u32, y: y as u32 };
                    let fe = far(i, &s);
                    if fe <= target && best.is_none_or(|b| fe < b.0) {
                        best = Some((fe, s));
                    }
                }
            }
            best.map(|b| b.1)
        };
        let mut out: Vec<usize> = (0..n).filter(|&i| at[i].is_some_and(|s| far(i, &s) > target)).collect();
        for &i in &out {
            at[i] = None;
        }
        let reach = (0..n).filter_map(|i| at[i].or(b.at[i]).map(|s| { let t = &p.parts[i][s.turn as usize]; if low { t.pw } else { t.ph } })).max().unwrap_or(1);
        let mut tries = 0;
        // the sheet with what is placed, built again only when an object is taken out
        let mut sheet = build(&at);
        let put = |sheet: &mut Sheet, i: usize, s: Spot| {
            for &(r, a, c) in &p.parts[i][s.turn as usize].plain {
                sheet.fill(s.y as usize + g + r as usize, s.x as usize + g + a as usize, s.x as usize + g + c as usize);
            }
        };
        while !out.is_empty() && tries < 25 * n {
            if stop() {
                return;
            }
            tries += 1;
            let oi = rng.below(out.len());
            let i = out[oi];
            if let Some(s) = insert(&sheet, i, prev[i], rng) {
                at[i] = Some(s);
                prev[i] = s.turn;
                put(&mut sheet, i, s);
                out.swap_remove(oi);
                continue;
            }
            // no room: take out an object near the strip's end and try again
            let tail: Vec<usize> = (0..n).filter(|&j| at[j].is_some_and(|s| far(j, &s) + reach > target)).collect();
            if tail.is_empty() {
                break;
            }
            let j = tail[rng.below(tail.len())];
            let kept = at[j].take();
            let without = build(&at);
            match insert(&without, i, prev[i], rng) {
                Some(s) => {
                    at[i] = Some(s);
                    prev[i] = s.turn;
                    sheet = without;
                    put(&mut sheet, i, s);
                    out.swap_remove(oi);
                    out.push(j);
                }
                // now and then it stays out anyway, so the search can wander further
                None if rng.below(3) == 0 => {
                    sheet = without;
                    out.push(j);
                }
                None => at[j] = kept,
            }
        }
        if std::env::var_os("RAYETCH_NEST_DEBUG").is_some() {
            eprintln!("squeeze: target {target} ({} left out after {tries} tries)", out.len());
        }
        if !out.is_empty() {
            return;
        }
        // they all fit in the shorter strip
        let l = measure(p, &at, low);
        sh.tries.fetch_add(1, Relaxed);
        let before = sh.improved.load(Relaxed);
        offer(p, sh, &l, &b.order, low, t0);
        if std::env::var_os("RAYETCH_NEST_DEBUG").is_some() {
            eprintln!("squeeze: from {} to {} cells, kept: {}", b.key.3, l.boxed, sh.improved.load(Relaxed) != before);
        }
    }
}

/// A layout better than the best so far is compacted first, then offered.
#[allow(clippy::too_many_arguments)]
fn offer_compacted(p: &Problem, sh: &Shared, l: &Layout, order: &[usize], low: bool, t0: Instant, rng: &mut Rng, stop: &dyn Fn() -> bool) {
    let better = sh.best.lock().unwrap_or_else(|e| e.into_inner()).as_ref().is_none_or(|b| l.key() < b.key);
    if !better {
        return;
    }
    let mut c = l.clone();
    let t = Instant::now();
    compact(p, &mut c, low, rng, stop);
    if std::env::var_os("RAYETCH_NEST_DEBUG").is_some() {
        eprintln!("compact: {} -> {} cells in {:.0} ms", l.boxed, c.boxed, t.elapsed().as_secs_f64() * 1000.0);
    }
    offer(p, sh, &c, order, low, t0);
}

/// Look for the best layout until `deadline`, the window stopping it, or half the time (at least
/// 5 s) passing with nothing better found: the start orders first, shared between the threads,
/// then each thread keeps changing the layout a little, keeping changes that don't make it worse,
/// and starts again from the best one, shaken, when it gets stuck.
fn search(p: &Problem, sh: &Shared, deadline: Instant, threads: usize) {
    let n = p.parts.len();
    let orders = seed_orders(p);
    if n == 0 || sh.stop.load(Relaxed) {
        return;
    }
    let t0 = Instant::now();
    let quiet = (deadline.saturating_duration_since(t0) / 3).max(Duration::from_secs(5));
    // for tests: RAYETCH_NEST_FULL=1 searches the whole time
    let quiet = if std::env::var_os("RAYETCH_NEST_FULL").is_some() { Duration::from_secs(3600) } else { quiet };
    // a handful of objects: once about every order has been tried there is nothing left to find
    let limit: u64 = if n <= 7 { (1..=n as u64).product::<u64>() * 4 } else { u64::MAX };
    let stop = || {
        sh.stop.load(Relaxed)
            || Instant::now() >= deadline
            || sh.tries.load(Relaxed) >= limit
            || t0.elapsed() > Duration::from_millis(sh.last_ms.load(Relaxed)) + quiet
    };
    // the first layout at once, so the canvas shows something straight away
    let mut rng0 = Rng::new(99);
    let first = lay_out(p, &orders[0], true, Some((&mut rng0, &[])));
    sh.tries.fetch_add(1, Relaxed);
    offer(p, sh, &first, &orders[0], true, t0);
    offer_compacted(p, sh, &first, &orders[0], true, t0, &mut rng0, &stop);
    let next = AtomicUsize::new(1);
    std::thread::scope(|s| {
        for t in 0..threads.max(1) {
            let (orders, next, stop) = (&orders, &next, &stop);
            s.spawn(move || {
                let mut rng = Rng::new(t as u64);
                loop {
                    if stop() {
                        return;
                    }
                    let k = next.fetch_add(1, Relaxed);
                    if k >= orders.len() * 2 {
                        break;
                    }
                    let (order, low) = (&orders[k / 2], k % 2 == 0);
                    let l = lay_out(p, order, low, Some((&mut rng, &[])));
                    sh.tries.fetch_add(1, Relaxed);
                    offer_compacted(p, sh, &l, order, low, t0, &mut rng, stop);
                }
                if n < 2 {
                    return;
                }
                // one thread keeps squeezing the best layout (with more than one thread)
                if t == 0 && threads > 1 && n >= 3 {
                    while !stop() {
                        squeeze(p, sh, &mut rng, t0, stop);
                    }
                    return;
                }
                let from_best = || sh.best.lock().unwrap_or_else(|e| e.into_inner()).as_ref().map(|b| (b.order.clone(), b.low, b.key, b.turns.clone()));
                let Some(mut cur) = from_best() else { return };
                let mut stale = 0usize;
                loop {
                    if stop() {
                        return;
                    }
                    let (mut order, mut low) = (cur.0.clone(), cur.1);
                    mutate(&mut order, &mut low, &mut rng);
                    let l = lay_out(p, &order, low, Some((&mut rng, &cur.3)));
                    sh.tries.fetch_add(1, Relaxed);
                    let key = l.key();
                    if key <= cur.2 {
                        if key < cur.2 {
                            offer_compacted(p, sh, &l, &order, low, t0, &mut rng, stop);
                            stale = 0;
                        } else {
                            stale += 1;
                        }
                        cur = (order, low, key, l.at.iter().map(|s| s.map(|s| s.turn)).collect());
                    } else {
                        stale += 1;
                    }
                    // stuck: from the best layout again, shaken by a few changes at once
                    if stale > 40 + 2 * n {
                        if let Some(b) = from_best() {
                            let (mut order, mut low) = (b.0, b.1);
                            for _ in 0..2 + rng.below(4) {
                                mutate(&mut order, &mut low, &mut rng);
                            }
                            let l = lay_out(p, &order, low, Some((&mut rng, &b.3)));
                            sh.tries.fetch_add(1, Relaxed);
                            offer_compacted(p, sh, &l, &order, low, t0, &mut rng, stop);
                            cur = (order, low, l.key(), l.at.iter().map(|s| s.map(|s| s.turn)).collect());
                        }
                        stale = 0;
                    }
                }
            });
        }
    });
}

// ---------------------------------------------------------------- the quick nest

/// The smallest box an object fits in when turned (when `turn` allows): its width, height and the
/// turn (degrees, between -45° and 45°) lining it up with the sides (GetMinimizedOBB: the convex
/// hull's sides tried in turn).
fn min_box(it: &Item, turn: bool) -> (f64, f64, f64) {
    let pts: Vec<P2> = it.paths.iter().flat_map(|(pl, _)| pl.pts.iter().copied()).collect();
    let (lo, hi) = bounds(pts.iter());
    let (aw, ah) = (hi[0] - lo[0], hi[1] - lo[1]);
    if !turn || pts.len() < 3 {
        return (aw, ah, 0.0);
    }
    let hull = crate::organize::convex_hull(pts);
    let mut best = (aw * ah, aw, ah, 0.0);
    let n = hull.len();
    for i in 0..n {
        let (a, b) = (hull[i], hull[(i + 1) % n]);
        let phi = (b[1] - a[1]).atan2(b[0] - a[0]);
        let (s, c) = (-phi).sin_cos();
        let (mut x0, mut x1, mut y0, mut y1) = (f64::MAX, f64::MIN, f64::MAX, f64::MIN);
        for p in &hull {
            let (x, y) = (p[0] * c - p[1] * s, p[0] * s + p[1] * c);
            x0 = x0.min(x);
            x1 = x1.max(x);
            y0 = y0.min(y);
            y1 = y1.max(y);
        }
        // only a clearly smaller box is worth a turn
        if (x1 - x0) * (y1 - y0) < best.0 * 0.999 {
            best = ((x1 - x0) * (y1 - y0), x1 - x0, y1 - y0, -phi.to_degrees());
        }
    }
    let (_, mut w, mut h, mut deg) = best;
    while deg > 45.0 {
        deg -= 90.0;
        std::mem::swap(&mut w, &mut h);
    }
    while deg <= -45.0 {
        deg += 90.0;
        std::mem::swap(&mut w, &mut h);
    }
    (w, h, deg)
}

/// A rectangle, y going down from the sheet's top.
#[derive(Clone, Copy, Debug, PartialEq)]
struct R {
    x: f64,
    y: f64,
    w: f64,
    h: f64,
}

const EPS: f64 = 1e-7;

/// Cut a placed rectangle out of the free ones (maximal rectangles): each free rectangle it
/// overlaps leaves up to four pieces; pieces lying inside others go.
fn split(free: &mut Vec<R>, u: R) {
    let mut out: Vec<R> = Vec::with_capacity(free.len() + 4);
    for f in free.drain(..) {
        if u.x >= f.x + f.w - EPS || u.x + u.w <= f.x + EPS || u.y >= f.y + f.h - EPS || u.y + u.h <= f.y + EPS {
            out.push(f);
            continue;
        }
        if u.x > f.x + EPS {
            out.push(R { x: f.x, y: f.y, w: u.x - f.x, h: f.h });
        }
        if u.x + u.w < f.x + f.w - EPS {
            out.push(R { x: u.x + u.w, y: f.y, w: f.x + f.w - u.x - u.w, h: f.h });
        }
        if u.y > f.y + EPS {
            out.push(R { x: f.x, y: f.y, w: f.w, h: u.y - f.y });
        }
        if u.y + u.h < f.y + f.h - EPS {
            out.push(R { x: f.x, y: u.y + u.h, w: f.w, h: f.y + f.h - u.y - u.h });
        }
    }
    let inside = |a: &R, b: &R| a.x >= b.x - EPS && a.y >= b.y - EPS && a.x + a.w <= b.x + b.w + EPS && a.y + a.h <= b.y + b.h + EPS;
    let n = out.len();
    let mut keep = vec![true; n];
    for i in 0..n {
        for j in 0..n {
            // of two equal ones the first stays
            if i != j && keep[j] && inside(&out[i], &out[j]) && (!inside(&out[j], &out[i]) || j < i) {
                keep[i] = false;
                break;
            }
        }
    }
    *free = out.into_iter().zip(keep).filter(|(_, k)| *k).map(|(r, _)| r).collect();
}

/// Pack boxes into a `bw` × `bh` bin around `fixed` ones, in `order`, each where `rule` likes it
/// best: 0 the shortest side left over, 1 the longest side left over, 2 the least area left
/// over, 3 the highest bottom. (x, y, turned a quarter) per box, or None.
fn pack_boxes(bw: f64, bh: f64, sizes: &[(f64, f64)], order: &[usize], turn: bool, rule: u8, fixed: &[R]) -> Vec<Option<(f64, f64, bool)>> {
    let mut free = vec![R { x: 0.0, y: 0.0, w: bw, h: bh }];
    for f in fixed {
        split(&mut free, *f);
    }
    let mut out = vec![None; sizes.len()];
    for &i in order {
        let (w, h) = sizes[i];
        let mut best: Option<((f64, f64), R, bool)> = None;
        for fr in &free {
            for t in [false, true] {
                if t && (!turn || (w - h).abs() < EPS) {
                    continue;
                }
                let (pw, ph) = if t { (h, w) } else { (w, h) };
                if pw > fr.w + EPS || ph > fr.h + EPS {
                    continue;
                }
                let (lw, lh) = (fr.w - pw, fr.h - ph);
                let s = match rule {
                    0 => (lw.min(lh), lw.max(lh)),
                    1 => (lw.max(lh), lw.min(lh)),
                    2 => (fr.w * fr.h - pw * ph, lw.min(lh)),
                    _ => (fr.y + ph, fr.x),
                };
                if best.as_ref().is_none_or(|b| s.0 < b.0.0 - EPS || (s.0 <= b.0.0 + EPS && s.1 < b.0.1 - EPS)) {
                    best = Some((s, R { x: fr.x, y: fr.y, w: pw, h: ph }, t));
                }
            }
        }
        if let Some((_, r, t)) = best {
            split(&mut free, r);
            out[i] = Some((r.x, r.y, t));
        }
    }
    out
}

/// The quick nest: each object's smallest box (turned to it unless rotation is locked), packed
/// with every rule in several orders, keeping the layout that places the most, on the fewest
/// pages, using the least of the last one.
fn quick_nest(s: &Setup, o: &NestOptions) -> (Vec<Placement>, usize, usize, f64) {
    let pad = o.padding.max(0.0);
    let edge = o.edge.max(0.0);
    let (bw, bh) = (s.area.w - 2.0 * edge + pad, s.area.h - 2.0 * edge + pad);
    let boxes: Vec<(f64, f64, f64)> = s.items.iter().map(|it| min_box(it, !o.lock_rotation)).collect();
    let sizes: Vec<(f64, f64)> = boxes.iter().map(|b| (b.0 + pad, b.1 + pad)).collect();
    // what stays put, as boxes; an outline round most of the sheet would block it all, so it doesn't count
    let sheet_area = s.area.w * s.area.h;
    let fixed: Vec<R> = s
        .fixed
        .iter()
        .filter_map(|(pl, f)| {
            let (lo, hi) = bounds(pl.pts.iter());
            if *f == Fill::Line && pl.closed && (hi[0] - lo[0]) * (hi[1] - lo[1]) >= 0.5 * sheet_area {
                return None;
            }
            Some(R { x: lo[0] - (s.area.x0 + edge), y: (s.area.top - edge) - hi[1], w: hi[0] - lo[0] + pad, h: hi[1] - lo[1] + pad })
        })
        .collect();
    let n = sizes.len();
    let measures: [fn((f64, f64)) -> f64; 6] = [|(w, h)| w * h, |(w, h)| w.max(h), |(_, h)| h, |(w, _)| w, |(w, h)| w + h, |(w, h)| w.min(h)];
    let mut orders: Vec<Vec<usize>> = Vec::new();
    for m in measures {
        let mut ord: Vec<usize> = (0..n).collect();
        ord.sort_by(|a, b| m(sizes[*b]).total_cmp(&m(sizes[*a])));
        if !orders.contains(&ord) {
            orders.push(ord);
        }
    }
    // (placed, area placed, pages, used height of the last page) and the spots
    type Found = (usize, f64, usize, f64, Vec<Option<(usize, f64, f64, bool)>>);
    let better = |a: &Found, b: &Found| {
        a.0 > b.0 || (a.0 == b.0 && (a.1 > b.1 + EPS || ((a.1 - b.1).abs() <= EPS && (a.2 < b.2 || (a.2 == b.2 && a.3 < b.3 - EPS)))))
    };
    let mut best: Option<Found> = None;
    if bw > EPS && bh > EPS {
        for ord in &orders {
            for rule in 0..4u8 {
                let mut at: Vec<Option<(usize, f64, f64, bool)>> = vec![None; n];
                let mut todo = ord.clone();
                let (mut page, mut pages, mut used) = (0usize, 0usize, 0.0f64);
                loop {
                    let res = pack_boxes(bw, bh, &sizes, &todo, !o.lock_rotation, rule, if page == 0 { &fixed } else { &[] });
                    let (mut rest, mut here, mut bottom) = (Vec::new(), 0usize, 0.0f64);
                    for &i in &todo {
                        match res[i] {
                            Some((x, y, t)) => {
                                at[i] = Some((page, x, y, t));
                                here += 1;
                                bottom = bottom.max(y + if t { sizes[i].0 } else { sizes[i].1 });
                            }
                            None => rest.push(i),
                        }
                    }
                    if here > 0 {
                        pages = page + 1;
                        used = bottom;
                    }
                    if !o.multipage || rest.is_empty() || (here == 0 && page > 0) {
                        break;
                    }
                    todo = rest;
                    page += 1;
                }
                let placed = at.iter().filter(|a| a.is_some()).count();
                let area: f64 = at.iter().zip(&boxes).filter(|(a, _)| a.is_some()).map(|(_, b)| b.0 * b.1).sum();
                let f: Found = (placed, area, pages, used, at);
                if best.as_ref().is_none_or(|b| better(&f, b)) {
                    best = Some(f);
                }
            }
        }
    }
    let Some((placed, _, pages, used, at)) = best else { return (Vec::new(), 0, 0, 0.0) };
    let places = at
        .iter()
        .enumerate()
        .filter_map(|(i, a)| {
            let (page, x, y, t) = (*a)?;
            let it = &s.items[i];
            let deg = boxes[i].2 + if t { 90.0 } else { 0.0 };
            let turned: Vec<P2> = it.paths.iter().flat_map(|(pl, _)| pl.pts.iter().map(|p| turn_about(*p, it.centre, deg))).collect();
            let (lo, hi) = bounds(turned.iter());
            let (tx, ty) = (s.area.x0 + edge + x, s.area.top - edge - y);
            Some(Placement { item: i, page, deg, dx: tx - lo[0], dy: ty - hi[1] })
        })
        .collect();
    let saved = (1.0 - (used - pad + edge) / s.area.h).clamp(0.0, 1.0);
    (places, placed, pages, saved)
}

// ---------------------------------------------------------------- the app's side

/// A nest being worked out: what is moved and how it was, and the search's shared state.
pub struct NestJob {
    data: JobData,
    shared: Arc<Shared>,
    started: Instant,
    seconds: f64,
    /// the improvement the canvas shows, and its numbers
    shown: u64,
    stats: Option<(usize, usize, f64)>,
}

struct JobData {
    items: Vec<Item>,
    originals: Vec<Shape>,
    target: Option<u64>,
    /// the sheet, shaded on the canvas while the nest runs
    area: Area,
    /// the undo list's length once the nest's own step was added, to take that step back on cancel
    undo_len: usize,
}

/// Every object back as it was, then each placed one turned and moved; with `all`, those for
/// later pages go onto new pages after the one shown (each with a copy of the target rectangle,
/// so it shows what it is cut from).
fn apply(app: &mut RayEtch, job: &JobData, places: &[Placement], all: bool) {
    for s in &job.originals {
        if let Some(d) = app.doc.find_mut(s.id) {
            *d = s.clone();
        }
    }
    for pl in places.iter().filter(|pl| all || pl.page == 0) {
        let it = &job.items[pl.item];
        for s in app.doc.shapes.iter_mut().filter(|s| it.ids.contains(&s.id)) {
            if pl.deg.abs() > 1e-9 {
                s.rotate_about(pl.deg, it.centre);
            }
            s.tx += pl.dx;
            s.ty += pl.dy;
        }
    }
    let last = places.iter().map(|pl| pl.page).max().unwrap_or(0);
    if !all || last == 0 {
        return;
    }
    app.doc.ensure_pages();
    for k in 1..=last {
        let ids: Vec<u64> = places.iter().filter(|pl| pl.page == k).flat_map(|pl| job.items[pl.item].ids.iter().copied()).collect();
        let mut shapes: Vec<Shape> = Vec::new();
        app.doc.shapes.retain(|s| {
            if ids.contains(&s.id) {
                shapes.push(s.clone());
                false
            } else {
                true
            }
        });
        if let Some(mut t) = job.target.and_then(|t| app.doc.find(t).cloned()) {
            t.id = app.doc.alloc_id();
            t.groups.clear();
            shapes.insert(0, t);
        }
        let at = (app.doc.page + k).min(app.doc.pages.len());
        app.doc.pages.insert(at, crate::pages::Page { name: String::new(), shapes });
    }
}

fn report(placed: usize, total: usize, pages: usize, saved: f64) -> String {
    if placed == 0 {
        tr("Incorporamento: nessun oggetto entra nell'area.").into()
    } else if placed < total {
        trf("Incorporamento: {} di {} oggetti (gli altri non entrano).", &[&placed, &total])
    } else if pages > 1 {
        trf("Incorporamento fatto: {} oggetti su {} pagine.", &[&placed, &pages])
    } else {
        trf("Incorporamento fatto: {} oggetti, materiale risparmiato {}%.", &[&placed, &format!("{:.0}", saved * 100.0)])
    }
}

/// The layout made final: objects moved, new pages made, the ones left on this page selected.
fn commit(app: &mut RayEtch, job: &JobData, places: &[Placement], placed: usize, pages: usize, saved: f64) {
    apply(app, job, places, true);
    let away: Vec<u64> = places.iter().filter(|pl| pl.page > 0).flat_map(|pl| job.items[pl.item].ids.iter().copied()).collect();
    app.selection = job.items.iter().flat_map(|it| it.ids.iter().copied()).filter(|id| !away.contains(id)).collect();
    if let Some(t) = job.target {
        app.selection.push(t);
    }
    app.dirty = true;
    app.status = report(placed, job.items.len(), pages, saved);
}

impl RayEtch {
    /// "Incorporamento" (⇧⌘N) and "Incorpora selezione nella destinazione": the window, with the
    /// selected rectangle as the sheet when it is the biggest thing selected (as a sheet is).
    pub fn open_nest_dialog(&mut self) {
        if self.nest_job.is_some() {
            return;
        }
        let cand = self.sheet_candidate();
        let rect = cand.map(|(id, _)| {
            let b = self.doc.bbox_of(&[id]);
            (id, b.w(), b.h())
        });
        self.nest_dialog = Some(NestDialog { o: load_options(), rect, use_rect: cand.is_some_and(|c| c.1) });
    }

    /// A selected rectangle that can be the sheet: a lone shape (not in a group) whose outline is
    /// a rectangle along the axes, the biggest of them, when something else is selected too; with
    /// whether it is also the biggest thing selected.
    pub fn sheet_candidate(&self) -> Option<(u64, bool)> {
        let items = self.selection_items();
        if items.len() < 2 {
            return None;
        }
        let size = |ids: &[u64]| {
            let bb = self.doc.bbox_of(ids);
            if bb.is_valid() { bb.w() * bb.h() } else { 0.0 }
        };
        let t = items
            .iter()
            .filter(|ids| ids.len() == 1)
            .filter_map(|ids| self.doc.find(ids[0]))
            .filter(|s| is_axis_rect(s))
            .max_by(|a, b| size(&[a.id]).total_cmp(&size(&[b.id])))?;
        let biggest = items.iter().filter(|ids| ids[..] != [t.id]).all(|ids| size(ids) < size(&[t.id]));
        Some((t.id, biggest))
    }

    /// The sheet: the chosen rectangle's box, or the work area.
    fn sheet_area(&self, sheet: Option<u64>) -> Area {
        match sheet.filter(|t| self.doc.find(*t).is_some()) {
            Some(t) => {
                let b = self.doc.bbox_of(&[t]);
                Area { x0: b.min[0], top: b.max[1], w: b.w(), h: b.h() }
            }
            None => Area { x0: 0.0, top: self.doc.device.height, w: self.doc.device.width, h: self.doc.device.height },
        }
    }

    /// The objects to nest (groups whole, locked shapes left out), the sheet, and the outlines
    /// already on the sheet that stay put.
    fn nest_setup(&self, o: &NestOptions, sheet: Option<u64>) -> Result<Setup, &'static str> {
        let target = sheet.filter(|t| self.doc.find(*t).is_some());
        let cut = |s: &Shape| self.doc.layers.get(s.layer).is_some_and(|l| matches!(l.mode, CutMode::Line)) && !matches!(s.geom, Geometry::Image { .. });
        let mut items = Vec::new();
        for ids in &self.selection_items() {
            if ids.len() == 1 && Some(ids[0]) == target {
                continue;
            }
            let shapes: Vec<&Shape> = ids.iter().filter_map(|id| self.doc.find(*id)).filter(|s| !s.locked).collect();
            let mut paths: Vec<(Polyline, Fill)> = Vec::new();
            for s in &shapes {
                // a cut outline's holes are scrap, free for other objects; text and engraving aren't
                let f = if o.holes && cut(s) && !matches!(s.geom, Geometry::Text { .. }) { Fill::Holed } else { Fill::Solid };
                paths.extend(s.world_paths().into_iter().filter(|pl| !pl.pts.is_empty()).map(|pl| (pl, f)));
            }
            if paths.is_empty() {
                continue;
            }
            let (lo, hi) = bounds(paths.iter().flat_map(|(pl, _)| pl.pts.iter()));
            items.push(Item { ids: shapes.iter().map(|s| s.id).collect(), paths, centre: [(lo[0] + hi[0]) / 2.0, (lo[1] + hi[1]) / 2.0] });
        }
        if items.is_empty() {
            // the original's "Select one or more shapes to nest into the target rectangle."
            return Err(tr("Seleziona una o più forme da incorporare nel rettangolo di destinazione."));
        }
        if o.lock_inner {
            items = merge_inner(items);
        }
        let area = self.sheet_area(target);
        let moving: std::collections::HashSet<u64> = items.iter().flat_map(|it| it.ids.iter().copied()).collect();
        let mut fixed = Vec::new();
        for s in self.doc.shapes.iter().filter(|s| !moving.contains(&s.id) && Some(s.id) != target) {
            let b = s.bbox();
            if !b.is_valid() || b.max[0] < area.x0 || b.min[0] > area.x0 + area.w || b.max[1] < area.top - area.h || b.min[1] > area.top {
                continue;
            }
            let f = if cut(s) { Fill::Line } else { Fill::Solid };
            fixed.extend(s.world_paths().into_iter().filter(|pl| !pl.pts.is_empty()).map(|pl| (pl, f)));
        }
        Ok(Setup { items, area, target, fixed })
    }

    /// Nest the selection with `o` into `sheet` (a selected rectangle) or the work area: the quick
    /// nest at once, the true one searching in the background while its window shows how it goes.
    pub fn start_nest(&mut self, o: NestOptions, sheet: Option<u64>) {
        if self.screenshot.is_none() {
            crate::i18n::save_json(PREFS, &o);
        }
        let setup = match self.nest_setup(&o, sheet) {
            Ok(s) => s,
            Err(e) => {
                self.status = e.into();
                return;
            }
        };
        if setup.area.w <= 0.0 || setup.area.h <= 0.0 {
            self.status = tr("Incorporamento: nessun oggetto entra nell'area.").into();
            return;
        }
        let originals: Vec<Shape> = setup.items.iter().flat_map(|it| it.ids.iter()).filter_map(|id| self.doc.find(*id).cloned()).collect();
        self.checkpoint_now();
        let undo_len = self.undo.len();
        if o.quick {
            let (places, placed, pages, saved) = quick_nest(&setup, &o);
            let data = JobData { items: setup.items, originals, target: setup.target, area: setup.area, undo_len };
            commit(self, &data, &places, placed, pages, saved);
            return;
        }
        let shared = Arc::new(Shared::default());
        let seconds = o.seconds.clamp(1, 600) as f64;
        let deadline = Instant::now() + Duration::from_secs_f64(seconds);
        // every core but one, so the window stays quick
        let threads = std::thread::available_parallelism().map(|n| n.get()).unwrap_or(2).saturating_sub(1).max(1);
        {
            let (shared, items, fixed, area) = (shared.clone(), setup.items.clone(), setup.fixed, setup.area);
            std::thread::spawn(move || {
                let p = Problem::build(&items, &fixed, area, &o, threads);
                let setup = Setup { items, area, target: None, fixed };
                let (places, placed, pages, saved) = quick_nest(&setup, &o);
                offer_quick(&p, &shared, places, placed, pages, saved);
                search(&p, &shared, deadline, threads);
                shared.done.store(true, Relaxed);
            });
        }
        let data = JobData { items: setup.items, originals, target: setup.target, area: setup.area, undo_len };
        self.nest_job = Some(NestJob { data, shared, started: Instant::now(), seconds, shown: 0, stats: None });
    }

    /// For tests: nest into the sheet the window would pick and wait for the search to end.
    /// Returns the layouts tried.
    pub fn nest_blocking(&mut self, o: NestOptions) -> u64 {
        let sheet = self.sheet_candidate().filter(|c| c.1).map(|c| c.0);
        self.start_nest(o, sheet);
        while let Some(job) = self.nest_job.take() {
            if job.shared.done.load(Relaxed) {
                let tries = job.shared.tries.load(Relaxed);
                let b = job.shared.best.lock().unwrap_or_else(|e| e.into_inner()).clone();
                match b {
                    Some(b) => commit(self, &job.data, &b.places, b.placed, b.pages, b.saved),
                    None => self.status = report(0, job.data.items.len(), 0, 0.0),
                }
                return tries;
            }
            std::thread::sleep(Duration::from_millis(20));
            self.nest_job = Some(job);
        }
        0
    }
}

// ---------------------------------------------------------------- windows

/// A length for the window: whole millimetres without decimals, else one, with the language's
/// decimal mark.
fn mm(v: f64) -> String {
    let r = (v * 10.0).round() / 10.0;
    if (r - r.round()).abs() < 1e-9 {
        format!("{r:.0}")
    } else {
        format!("{r:.1}").replace('.', &crate::i18n::decimal_char().to_string())
    }
}

/// The original's "Optimize" entries.
fn time_name(s: u32) -> &'static str {
    match s {
        15 => tr("Veloce (15 s)"),
        45 => tr("Compatto (45 s)"),
        90 => tr("Standard (1,5 min)"),
        _ => tr("Accurato (4 min)"),
    }
}

/// While the Incorporamento window is open or a nest runs: the sheet the objects go into, shaded
/// and named on the canvas, so it is plain which rectangle is the sheet.
pub fn draw_sheet(app: &RayEtch, painter: &egui::Painter, xf: &crate::canvas::Xf) {
    let area = match (&app.nest_job, &app.nest_dialog) {
        (Some(j), _) => j.data.area,
        (None, Some(d)) => app.sheet_area(if d.use_rect { d.rect.map(|r| r.0) } else { None }),
        _ => return,
    };
    let r = egui::Rect::from_two_pos(xf.to_screen([area.x0, area.top]), xf.to_screen([area.x0 + area.w, area.top - area.h]));
    let accent = crate::theme::ACCENT;
    painter.rect_filled(r, 0.0, accent.gamma_multiply(0.10));
    painter.rect_stroke(r, 0.0, egui::Stroke::new(2.0, accent), egui::StrokeKind::Middle);
    painter.text(r.left_top() + egui::vec2(6.0, 5.0), egui::Align2::LEFT_TOP, tr("Foglio"), egui::FontId::proportional(13.0), accent);
}

/// The Incorporamento window (pictures 46-48) or, while the true nest searches, its progress.
pub fn windows(app: &mut RayEtch, ctx: &egui::Context) {
    if let Some(job) = app.nest_job.take() {
        progress(app, ctx, job);
        return;
    }
    let Some(mut d) = app.nest_dialog.take() else { return };
    let mut open = true;
    let mut act: Option<bool> = None;
    let dim = crate::theme::p().text_dim;
    let bed = (app.doc.device.width, app.doc.device.height);
    crate::theme::centered(ctx, "nesting", egui::Window::new(tr("Incorporamento")).open(&mut open).resizable(false).collapsible(false)).show(ctx, |ui| {
        ui.set_width(500.0);
        // which sheet the objects go into (shaded on the canvas too): the original asks for a
        // rectangle without saying why; here it is named as the sheet
        ui.label(egui::RichText::new(tr("Foglio")).strong());
        ui.group(|ui| {
            ui.set_width(ui.available_width());
            ui.columns(2, |c| {
                c[0].vertical_centered(|ui| {
                    let text = match d.rect {
                        Some((_, w, h)) => trf("Rettangolo selezionato ({} × {} mm)", &[&mm(w), &mm(h)]),
                        None => tr("Rettangolo selezionato").to_string(),
                    };
                    ui.add_enabled_ui(d.rect.is_some(), |ui| {
                        ui.radio_value(&mut d.use_rect, true, text);
                    });
                });
                c[1].vertical_centered(|ui| {
                    ui.radio_value(&mut d.use_rect, false, trf("Area di lavoro ({} × {} mm)", &[&mm(bed.0), &mm(bed.1)]));
                });
            });
            let note = match (d.rect.is_some(), d.use_rect) {
                (true, true) => tr("Il rettangolo selezionato è il foglio: le altre forme vengono incorporate dentro di esso."),
                (true, false) => tr("Le forme vanno nell'area di lavoro; il rettangolo selezionato è trattato come un pezzo."),
                _ => tr("Nessun rettangolo selezionato: le forme vanno nell'area di lavoro. Per usare un foglio, disegna un rettangolo grande come il foglio e selezionalo insieme alle forme."),
            };
            ui.label(egui::RichText::new(note).small().color(dim));
        });
        ui.add_space(6.0);
        ui.label(egui::RichText::new(tr("Modalità")).strong());
        ui.group(|ui| {
            ui.set_width(ui.available_width());
            ui.columns(2, |c| {
                c[0].vertical_centered(|ui| {
                    ui.radio_value(&mut d.o.quick, true, tr("Incorporamento rapido"))
                        .on_hover_text(tr("Ogni oggetto occupa il rettangolo più piccolo che lo contiene: velocissimo"));
                });
                c[1].vertical_centered(|ui| {
                    ui.radio_value(&mut d.o.quick, false, tr("Incorporamento vero"))
                        .on_hover_text(tr("Gli oggetti si incastrano secondo la loro forma reale"));
                });
            });
        });
        ui.add_space(6.0);
        ui.label(egui::RichText::new(tr("Opzioni")).strong());
        ui.group(|ui| {
            ui.set_width(ui.available_width());
            ui.horizontal_top(|ui| {
                egui::Grid::new("nest_numbers").num_columns(2).spacing([8.0, 10.0]).show(ui, |ui| {
                    ui.label(tr("Riempimento:")).on_hover_text(tr("Spazio lasciato tra gli oggetti incorporati"));
                    ui.add(crate::i18n::dv(&mut d.o.padding).speed(0.1).range(0.0..=100.0).max_decimals(2).suffix(" mm"));
                    ui.end_row();
                    ui.label(tr("Buffer di bordo:")).on_hover_text(tr("Distanza minima tra gli oggetti e il bordo del foglio o dell'area di lavoro"));
                    ui.add(crate::i18n::dv(&mut d.o.edge).speed(0.1).range(0.0..=100.0).max_decimals(2).suffix(" mm"));
                    ui.end_row();
                });
                ui.add_space(28.0);
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = 8.0;
                    crate::panels::switch(ui, &mut d.o.lock_inner, tr("Blocca gli oggetti interni")).on_hover_text(tr("Gli oggetti interni si spostano con l'oggetto che li circonda"));
                    crate::panels::switch(ui, &mut d.o.lock_rotation, tr("Blocca gli oggetti per la rotazione")).on_hover_text(tr("Gli oggetti vengono incorporati nell'orientamento originale"));
                    crate::panels::switch(ui, &mut d.o.multipage, tr("Multipagina")).on_hover_text(tr("Incorpora gli oggetti rimanenti in un altro foglio"));
                });
            });
            // the true nest's own choices (TrueNestDialog), shown in both modes (the window keeps
            // one size) and usable in the true one
            ui.separator();
            ui.add_enabled_ui(!d.o.quick, |ui| {
                ui.horizontal_top(|ui| {
                    egui::Grid::new("nest_true").num_columns(2).spacing([8.0, 10.0]).show(ui, |ui| {
                        ui.label(tr("Orientamenti consentiti:")).on_hover_text(tr("Il passo con cui le forme vengono ruotate per cercare l'incastro: 90° prova 4 posizioni, 15° ne prova 24, 1° ne prova 360. Più il passo è piccolo, più l'incastro è stretto ma più tempo serve. Con «Blocca gli oggetti per la rotazione» le forme non ruotano."));
                        ui.add_enabled_ui(!d.o.lock_rotation, |ui| {
                            let shown = if d.o.lock_rotation { tr("Nessuna rotazione").to_string() } else { format!("{}°", d.o.step) };
                            egui::ComboBox::from_id_salt("nest_step").selected_text(shown).show_ui(ui, |ui| {
                                for s in STEPS {
                                    ui.selectable_value(&mut d.o.step, s, format!("{s}°"));
                                }
                            });
                        });
                        ui.end_row();
                        ui.label(tr("Ottimizza:")).on_hover_text(tr("Quanto a lungo cercare disposizioni migliori: più tempo, più disposizioni provate. Si ferma prima se non trova più miglioramenti, e puoi interromperlo quando vuoi."));
                        egui::ComboBox::from_id_salt("nest_time").selected_text(time_name(d.o.seconds)).show_ui(ui, |ui| {
                            for s in TIMES {
                                ui.selectable_value(&mut d.o.seconds, s, time_name(s));
                            }
                        });
                        ui.end_row();
                    });
                    ui.add_space(28.0);
                    crate::panels::switch(ui, &mut d.o.holes, tr("Usa i fori delle forme"))
                        .on_hover_text(tr("Gli oggetti piccoli possono finire dentro i fori di quelli tagliati più grandi (non nelle incisioni né nel testo)"));
                });
            });
        });
        ui.add_space(4.0);
        let hint = if d.o.quick {
            tr("Rapido: RayEtch prova più strategie di impacchettamento e tiene la più compatta. Le forme non selezionate già nel foglio vengono evitate.")
        } else {
            tr("Vero: RayEtch cerca su tutti i core del processore e mostra la disposizione migliore man mano che la trova. Le forme non selezionate già nel foglio vengono evitate.")
        };
        ui.label(egui::RichText::new(hint).small().color(dim));
        ui.add_space(6.0);
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if ui.button(tr("OK")).clicked() {
                act = Some(true);
            }
            if ui.button(crate::i18n::cancel()).clicked() {
                act = Some(false);
            }
        });
    });
    match act {
        Some(true) => {
            let sheet = if d.use_rect { d.rect.map(|r| r.0) } else { None };
            app.start_nest(d.o, sheet);
        }
        Some(false) => {}
        None if open => app.nest_dialog = Some(d),
        None => {}
    }
}

/// The true nest's window while it searches (the original's TrueNestDialog progress): how many
/// objects are placed, the material saved, and buttons to stop (keeping the best layout) or cancel.
fn progress(app: &mut RayEtch, ctx: &egui::Context, mut job: NestJob) {
    let improved = job.shared.improved.load(Relaxed);
    if improved != job.shown {
        let best = job.shared.best.lock().unwrap_or_else(|e| e.into_inner()).clone();
        if let Some(b) = best {
            apply(app, &job.data, &b.places, false);
            job.stats = Some((b.placed, b.pages, b.saved));
        }
        job.shown = improved;
    }
    let done = job.shared.done.load(Relaxed);
    let elapsed = job.started.elapsed().as_secs_f64();
    let total = job.data.items.len();
    let (mut stop, mut cancel) = (false, false);
    let dim = crate::theme::p().text_dim;
    egui::Modal::new(egui::Id::unique("nest_progress")).show(ctx, |ui| {
        ui.set_width(400.0);
        ui.heading(tr("Incorporamento vero"));
        ui.add_space(6.0);
        let left = (job.seconds - elapsed).max(0.0).ceil();
        ui.add(egui::ProgressBar::new((elapsed / job.seconds).clamp(0.0, 1.0) as f32).text(trf("Ancora {} s", &[&left])));
        ui.add_space(4.0);
        match job.stats {
            Some((placed, pages, saved)) => {
                if pages > 1 {
                    ui.label(trf("Posizionati: {} / {}   Pagine: {}", &[&placed, &total, &pages]));
                } else {
                    ui.label(trf("Posizionati: {} / {}", &[&placed, &total]));
                }
                ui.label(trf("Materiale risparmiato: {}%", &[&format!("{:.0}", saved * 100.0)]));
            }
            None => {
                ui.label(tr("Preparazione delle forme…"));
            }
        }
        ui.label(egui::RichText::new(trf("Disposizioni provate: {}", &[&job.shared.tries.load(Relaxed)])).small().color(dim));
        ui.add_space(8.0);
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if ui.button(tr("Interrompi")).on_hover_text(tr("Ferma la ricerca e tieni la disposizione migliore trovata")).clicked() {
                stop = true;
            }
            if ui.button(crate::i18n::cancel()).clicked() {
                cancel = true;
            }
        });
    });
    if cancel {
        job.shared.stop.store(true, Relaxed);
        for s in &job.data.originals {
            if let Some(d) = app.doc.find_mut(s.id) {
                *d = s.clone();
            }
        }
        if app.undo.len() == job.data.undo_len {
            app.undo.pop();
        }
        app.status = tr("Incorporamento annullato").into();
        return;
    }
    if stop || done {
        job.shared.stop.store(true, Relaxed);
        let best = job.shared.best.lock().unwrap_or_else(|e| e.into_inner()).clone();
        match best {
            Some(b) => commit(app, &job.data, &b.places, b.placed, b.pages, b.saved),
            None => {
                apply(app, &job.data, &[], false);
                app.status = report(0, total, 0, 0.0);
            }
        }
        return;
    }
    ctx.request_repaint_after(Duration::from_millis(100));
    app.nest_job = Some(job);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn square(x: f64, y: f64, s: f64) -> Polyline {
        Polyline { pts: vec![[x, y], [x + s, y], [x + s, y + s], [x, y + s]], closed: true }
    }

    fn item(paths: Vec<(Polyline, Fill)>) -> Item {
        let (lo, hi) = bounds(paths.iter().flat_map(|(pl, _)| pl.pts.iter()));
        Item { ids: vec![], paths, centre: [(lo[0] + hi[0]) / 2.0, (lo[1] + hi[1]) / 2.0] }
    }

    fn block(w: usize, h: usize, key: u64) -> Turn {
        let cells = vec![true; w * h];
        Turn { deg: 0.0, coarse: true, left: 0.0, top: 0.0, pw: w, ph: h, plain: runs(w, h, &cells), gw: w, gh: h, grown: vec![], cells: (w * h) as u64, key }
    }

    /// The sheet's jump table finds the top-most, left-most free place, and a search limited to
    /// the rows above some row says so.
    #[test]
    fn sheet_first_fit() {
        let mut sheet = Sheet::new(6, 6);
        let t = block(4, 2, 0);
        assert_eq!(first_fit(&sheet, &t, 0, (0, 0), usize::MAX, None), Fit::At(0, 0));
        for &(r, a, b) in &t.plain {
            sheet.fill(r as usize, a as usize, b as usize);
        }
        assert_eq!(first_fit(&sheet, &t, 0, (0, 0), usize::MAX, None), Fit::At(2, 0));
        assert_eq!(first_fit(&sheet, &t, 0, (0, 0), 1, None), Fit::NotAbove(2));
        // an L leaves room: a 2×2 block fits beside its short arm
        let mut s2 = Sheet::new(4, 4);
        let l = [true, true, false, false, true, true, false, false, true, true, true, true, true, true, true, true];
        for (r, a, b) in runs(4, 4, &l) {
            s2.fill(r as usize, a as usize, b as usize);
        }
        assert_eq!(first_fit(&s2, &block(2, 2, 1), 0, (0, 0), usize::MAX, None), Fit::At(0, 2));
        // too big for the sheet: nowhere
        assert_eq!(first_fit(&s2, &block(5, 1, 2), 0, (0, 0), usize::MAX, None), Fit::NotAbove(usize::MAX));
    }

    /// Growing by the padding is round: one cell grown by 2 becomes a disc, not a square.
    #[test]
    fn padding_is_round() {
        let (gw, gh, g) = dilate(&[(0, 0, 1)], 1, 1, 2);
        assert_eq!((gw, gh), (5, 5));
        // the top row is just the middle cells, the middle row all five
        assert!(g.iter().any(|&(r, a, b)| r == 0 && a >= 1 && b <= 4));
        assert!(g.contains(&(2, 0, 5)));
    }

    /// The quick nest's boxes fill a bin exactly when they can.
    #[test]
    fn boxes_fill_the_bin() {
        let sizes = vec![(50.0, 50.0); 4];
        for rule in 0..4 {
            let r = pack_boxes(100.0, 100.0, &sizes, &[0, 1, 2, 3], false, rule, &[]);
            assert!(r.iter().all(|p| p.is_some()), "rule {rule}");
        }
        // a box turned a quarter fits where it doesn't otherwise
        let r = pack_boxes(30.0, 100.0, &[(80.0, 20.0)], &[0], true, 0, &[]);
        assert!(matches!(r[0], Some((_, _, true))));
        // what stays put is kept clear of
        let r = pack_boxes(100.0, 100.0, &[(40.0, 40.0)], &[0], false, 3, &[R { x: 0.0, y: 0.0, w: 50.0, h: 50.0 }]);
        assert!(r[0].is_some_and(|(x, y, _)| x >= 50.0 - 1e-9 || y >= 50.0 - 1e-9));
        assert!(pack_boxes(100.0, 100.0, &[(60.0, 60.0)], &[0], false, 3, &[R { x: 0.0, y: 0.0, w: 50.0, h: 50.0 }])[0].is_none());
    }

    /// The smallest box of a square turned 30° is the square itself.
    #[test]
    fn min_box_of_a_turned_square() {
        let c = [5.0, 5.0];
        let pts: Vec<P2> = square(0.0, 0.0, 10.0).pts.iter().map(|p| turn_about(*p, c, 30.0)).collect();
        let it = item(vec![(Polyline { pts, closed: true }, Fill::Solid)]);
        let (w, h, deg) = min_box(&it, true);
        assert!((w - 10.0).abs() < 1e-6 && (h - 10.0).abs() < 1e-6, "{w} {h}");
        assert!((deg.abs() - 30.0).abs() < 1e-6, "{deg}");
    }

    /// Part in part: a small square goes inside the hole of a cut frame when holes may be used,
    /// and doesn't fit the sheet when they may not.
    #[test]
    fn small_part_goes_in_a_hole() {
        let frame = item(vec![(square(0.0, 0.0, 60.0), Fill::Holed), (square(10.0, 10.0, 40.0), Fill::Holed)]);
        let small = item(vec![(square(200.0, 200.0, 20.0), Fill::Holed)]);
        let area = Area { x0: 0.0, top: 60.0, w: 70.0, h: 60.0 };
        let o = NestOptions { quick: false, lock_rotation: true, multipage: false, ..Default::default() };
        let p = Problem::build(&[frame, small], &[], area, &o, 2);
        let l = lay_out(&p, &[0, 1], true, None);
        assert_eq!(l.placed, 2);
        let places = placements(&p, &l);
        let f = places.iter().find(|pl| pl.item == 0).unwrap();
        let s = places.iter().find(|pl| pl.item == 1).unwrap();
        // the small square, moved, lies inside the frame's hole, moved
        let hole = [10.0 + f.dx, 10.0 + f.dy];
        let corner = [200.0 + s.dx, 200.0 + s.dy];
        assert!(corner[0] >= hole[0] - 1e-6 && corner[1] >= hole[1] - 1e-6 && corner[0] + 20.0 <= hole[0] + 40.0 + 1e-6 && corner[1] + 20.0 <= hole[1] + 40.0 + 1e-6, "{corner:?} {hole:?}");
        let frame = item(vec![(square(0.0, 0.0, 60.0), Fill::Solid), (square(10.0, 10.0, 40.0), Fill::Solid)]);
        let small = item(vec![(square(200.0, 200.0, 20.0), Fill::Solid)]);
        let p = Problem::build(&[frame, small], &[], area, &o, 2);
        assert_eq!(lay_out(&p, &[0, 1], true, None).placed, 1);
    }

    /// Four 50 mm squares fill a 100 mm sheet exactly: the true nest keeps the quick nest's exact
    /// boxes when its cells can't do as well. The four copies are drawn once.
    #[test]
    fn halves_fit_exactly() {
        let items: Vec<Item> = (0..4).map(|k| item(vec![(square(k as f64 * 70.0, 0.0, 50.0), Fill::Solid)])).collect();
        let area = Area { x0: 0.0, top: 100.0, w: 100.0, h: 100.0 };
        let o = NestOptions { quick: false, multipage: false, ..Default::default() };
        let p = Problem::build(&items, &[], area, &o, 2);
        assert!(Arc::ptr_eq(&p.parts[0], &p.parts[3]));
        // copies share their turns but each goes to its own place: no two overlap
        let l = lay_out(&p, &[0, 1, 2, 3], true, None);
        let places = placements(&p, &l);
        let corners: Vec<P2> = places.iter().map(|pl| [pl.item as f64 * 70.0 + pl.dx, pl.dy]).collect();
        for a in 0..corners.len() {
            for b in a + 1..corners.len() {
                let (pa, pb) = (corners[a], corners[b]);
                assert!((pa[0] - pb[0]).abs() >= 50.0 - 0.5 || (pa[1] - pb[1]).abs() >= 50.0 - 0.5, "{pa:?} {pb:?}");
            }
        }
        let setup = Setup { items, area, target: None, fixed: vec![] };
        let (places, placed, pages, saved) = quick_nest(&setup, &o);
        assert_eq!(placed, 4);
        let sh = Shared::default();
        offer_quick(&p, &sh, places, placed, pages, saved);
        search(&p, &sh, Instant::now() + Duration::from_millis(200), 2);
        assert_eq!(sh.best.lock().unwrap().as_ref().unwrap().placed, 4);
    }

    /// An object inside another one's outline joins it when inner objects are locked.
    #[test]
    fn inner_objects_join_their_container() {
        let mut outer = item(vec![(square(0.0, 0.0, 50.0), Fill::Solid)]);
        outer.ids = vec![1];
        let mut inner = item(vec![(square(10.0, 10.0, 5.0), Fill::Solid)]);
        inner.ids = vec![2];
        let mut away = item(vec![(square(100.0, 0.0, 5.0), Fill::Solid)]);
        away.ids = vec![3];
        let m = merge_inner(vec![inner, outer, away]);
        assert_eq!(m.len(), 2);
        assert!(m.iter().any(|it| it.ids.contains(&1) && it.ids.contains(&2)));
    }

    /// The search never ends worse than its first layout, and here places everything, turning by
    /// 1° steps as the original's first choice.
    #[test]
    fn search_finds_a_layout() {
        let items: Vec<Item> = (0..8).map(|k| item(vec![(square(k as f64 * 30.0, 0.0, 10.0 + k as f64 * 3.0), Fill::Solid)])).collect();
        let area = Area { x0: 0.0, top: 100.0, w: 100.0, h: 100.0 };
        let o = NestOptions { quick: false, lock_rotation: false, padding: 1.0, ..Default::default() };
        let p = Problem::build(&items, &[], area, &o, 2);
        let first = lay_out(&p, &seed_orders(&p)[0], true, None);
        let sh = Shared::default();
        search(&p, &sh, Instant::now() + Duration::from_millis(300), 2);
        let b = sh.best.lock().unwrap().clone().unwrap();
        assert!(b.key <= first.key());
        assert_eq!(b.placed, 8);
    }

    /// Rectangles are found by their outline too: four square corners along the axes, not a turned
    /// one, not a triangle.
    #[test]
    fn rectangle_outlines() {
        let shape = |pts: Vec<P2>| {
            let mut s = Shape::new(0, Geometry::Path { subpaths: vec![Polyline { pts, closed: true }] }, 0, 0.0, 0.0);
            s.tx = 0.0;
            s
        };
        assert!(is_axis_rect(&shape(vec![[0.0, 0.0], [50.0, 0.0], [100.0, 0.0], [100.0, 60.0], [0.0, 60.0]])));
        assert!(!is_axis_rect(&shape(vec![[0.0, 0.0], [100.0, 0.0], [50.0, 60.0]])));
        assert!(!is_axis_rect(&shape(vec![[0.0, 0.0], [100.0, 20.0], [80.0, 120.0], [-20.0, 100.0]])));
        assert!(is_axis_rect(&Shape::new(0, Geometry::Rect { w: 10.0, h: 5.0, radius: 0.0 }, 0, 0.0, 0.0)));
    }
}
