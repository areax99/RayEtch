//! Modifica › Ottimizza le forme selezionate: the original's OptimizeShapesDialog (person's
//! picture 70). Three switches, each with a slider 0-200 (setupUi 0x1008a5730):
//! "Forme di origine lisce" (cbSmoothShapes, off; 0.025 mm a step, up to 5 mm), "Adatta forme
//! alle linee" (cbLineFit, on; 0.002 mm a step, up to 0.4 mm) and "Adatta le forme agli archi"
//! (cbArcFit, on; 0.002 mm a step). Every change recomputes at once on the drawing (Compute
//! 0x1008a5e84 undoes the last try, then ShapeOptimizer::ComputeSmooth(smooth, arc, line)) and
//! shows "%1 punti -=> %2 punti" and "%1 linee / %2 curve -=> %3 linee / %4 curve"; OK keeps it,
//! Annulla puts the shapes back.
//!
//! The fitting itself is RayEtch's own: smoothing averages the outline over the distance, line
//! fitting keeps the points a straight run can't do without (Douglas-Peucker), arc fitting
//! replaces runs of points by cubic curves that stay within the tolerance (chord-length
//! least squares), and corners sharper than CORNER_DEG are kept as corners.

use crate::curves::{BezNode, BezPath};
use crate::model::{Geometry, P2, Polyline, Shape};

/// Slider steps (setupUi: setMaximum(200)) and what one step is worth (Compute).
pub const SLIDER_MAX: u32 = 200;
pub const SMOOTH_STEP_MM: f64 = 0.025;
pub const FIT_STEP_MM: f64 = 0.002;
/// Corners sharper than this stay corners when fitting curves (estimated).
pub const CORNER_DEG: f64 = 45.0;
/// Curve fitting tries runs of at most this many points (a guard; estimated).
const MAX_RUN: usize = 400;

#[derive(Clone, Debug)]
pub struct OptimizeDlg {
    pub smooth_on: bool,
    pub smooth: u32,
    pub line_on: bool,
    pub line: u32,
    pub arc_on: bool,
    pub arc: u32,
    /// the selected shapes as they were, to try again from and to put back on Annulla
    pub originals: Vec<Shape>,
    /// (points, lines, curves) before and after
    pub before: (usize, usize, usize),
    pub after: (usize, usize, usize),
    /// the settings the drawing shows now
    pub applied: Option<(bool, u32, bool, u32, bool, u32)>,
}

impl OptimizeDlg {
    pub fn new(originals: Vec<Shape>) -> Self {
        let before = count(&originals);
        OptimizeDlg { smooth_on: false, smooth: 0, line_on: true, line: 0, arc_on: true, arc: 0, originals, before, after: before, applied: None }
    }

    pub fn smooth_mm(&self) -> f64 {
        if self.smooth_on { self.smooth as f64 * SMOOTH_STEP_MM } else { 0.0 }
    }
    pub fn line_mm(&self) -> f64 {
        if self.line_on { self.line as f64 * FIT_STEP_MM } else { 0.0 }
    }
    pub fn arc_mm(&self) -> f64 {
        if self.arc_on { self.arc as f64 * FIT_STEP_MM } else { 0.0 }
    }
    pub fn key(&self) -> (bool, u32, bool, u32, bool, u32) {
        (self.smooth_on, self.smooth, self.line_on, self.line, self.arc_on, self.arc)
    }

    /// The shapes with the current settings.
    pub fn compute(&self) -> Vec<Shape> {
        let (s, l, a) = (self.smooth_mm(), self.line_mm(), self.arc_mm());
        self.originals.iter().map(|sh| optimize_shape(sh, s, l, a, self.line_on, self.arc_on)).collect()
    }
}

/// (points, straight segments, curved segments) of some shapes, as the dialog counts them.
pub fn count(shapes: &[Shape]) -> (usize, usize, usize) {
    let mut c = (0, 0, 0);
    for s in shapes {
        if matches!(s.geom, Geometry::Image { .. }) {
            continue;
        }
        for p in crate::curves::curves_of(&s.geom) {
            c.0 += p.nodes.len();
            for i in 0..p.segments() {
                if p.segment(i).4 { c.2 += 1 } else { c.1 += 1 }
            }
        }
    }
    c
}

/// One shape optimized: its outlines (local coordinates) smoothed and refitted. Pictures and
/// text are left as they are, like the original leaves images alone.
pub fn optimize_shape(s: &Shape, smooth: f64, line_tol: f64, arc_tol: f64, line_on: bool, arc_on: bool) -> Shape {
    if matches!(s.geom, Geometry::Image { .. } | Geometry::Text { .. }) {
        return s.clone();
    }
    // nothing asked: the shape stays exactly as it is (and keeps being a rectangle, an ellipse…)
    if smooth <= 0.0 && !line_on && !arc_on {
        return s.clone();
    }
    let paths = s.geom.local_paths();
    let mut out: Vec<BezPath> = Vec::new();
    for p in &paths {
        let pl = if smooth > 0.0 { smooth_polyline(p, smooth) } else { p.clone() };
        out.push(fit_polyline(&pl, line_tol, arc_tol, line_on, arc_on));
    }
    let mut n = s.clone();
    n.geom = if out.iter().all(|b| b.nodes.iter().all(|k| k.h_in.is_none() && k.h_out.is_none())) {
        Geometry::Path { subpaths: out.iter().map(|b| Polyline { pts: b.nodes.iter().map(|k| k.p).collect(), closed: b.closed }).collect() }
    } else {
        Geometry::Curves { subpaths: out }
    };
    n
}

fn dist(a: P2, b: P2) -> f64 {
    (a[0] - b[0]).hypot(a[1] - b[1])
}

/// The outline evened out over `d` mm: points every d/4, each the weighted mean of those within
/// d along the outline (an open path keeps its two ends).
pub fn smooth_polyline(p: &Polyline, d: f64) -> Polyline {
    if p.pts.len() < 3 || d <= 0.0 {
        return p.clone();
    }
    let step = (d / 4.0).max(0.01);
    // resample evenly
    let mut src = p.pts.clone();
    if p.closed {
        src.push(p.pts[0]);
    }
    let mut pts: Vec<P2> = vec![src[0]];
    let mut carry = 0.0;
    for w in src.windows(2) {
        let l = dist(w[0], w[1]);
        let mut t = step - carry;
        while t < l {
            let k = t / l;
            pts.push([w[0][0] + (w[1][0] - w[0][0]) * k, w[0][1] + (w[1][1] - w[0][1]) * k]);
            t += step;
        }
        carry = (carry + l) % step;
    }
    if !p.closed {
        pts.push(*src.last().unwrap());
    } else if pts.len() > 1 && dist(pts[0], *pts.last().unwrap()) < step * 0.5 {
        pts.pop();
    }
    let n = pts.len();
    if n < 3 {
        return p.clone();
    }
    let half = ((d / step).round() as isize).max(1);
    let sigma = half as f64 / 2.0;
    let mut out = Vec::with_capacity(n);
    for i in 0..n as isize {
        if !p.closed && (i == 0 || i == n as isize - 1) {
            out.push(pts[i as usize]);
            continue;
        }
        let (mut sx, mut sy, mut sw) = (0.0, 0.0, 0.0);
        for k in -half..=half {
            let j = i + k;
            let j = if p.closed {
                j.rem_euclid(n as isize)
            } else if j < 0 || j >= n as isize {
                continue;
            } else {
                j
            };
            let w = (-(k as f64 * k as f64) / (2.0 * sigma * sigma)).exp();
            sx += pts[j as usize][0] * w;
            sy += pts[j as usize][1] * w;
            sw += w;
        }
        out.push([sx / sw, sy / sw]);
    }
    Polyline { pts: out, closed: p.closed }
}

/// The turn at point i between the segments before and after it, degrees.
fn turn_deg(a: P2, b: P2, c: P2) -> f64 {
    let (u, v) = ([b[0] - a[0], b[1] - a[1]], [c[0] - b[0], c[1] - b[1]]);
    let (lu, lv) = (u[0].hypot(u[1]), v[0].hypot(v[1]));
    if lu < 1e-12 || lv < 1e-12 {
        return 0.0;
    }
    ((u[0] * v[0] + u[1] * v[1]) / (lu * lv)).clamp(-1.0, 1.0).acos().to_degrees()
}

/// Largest distance of points[from..=to] from the straight line between the two ends.
fn line_error(pts: &[P2], from: usize, to: usize) -> f64 {
    (from + 1..to).map(|i| crate::model::dist_seg(pts[i], pts[from], pts[to])).fold(0.0, f64::max)
}

/// A cubic through the run's two ends, its handles along the end tangents, their lengths by least
/// squares over chord-length parameters; with the largest distance of the run's points from it.
fn fit_cubic(pts: &[P2], t0: P2, t1: P2) -> Option<([P2; 4], f64)> {
    let n = pts.len();
    if n < 3 {
        return None;
    }
    let mut u = vec![0.0; n];
    for i in 1..n {
        u[i] = u[i - 1] + dist(pts[i - 1], pts[i]);
    }
    let total = u[n - 1];
    if total < 1e-9 {
        return None;
    }
    for x in u.iter_mut() {
        *x /= total;
    }
    let (p0, p3) = (pts[0], pts[n - 1]);
    let (mut c00, mut c01, mut c11, mut x0, mut x1) = (0.0, 0.0, 0.0, 0.0, 0.0);
    for i in 0..n {
        let t = u[i];
        let s = 1.0 - t;
        let (b0, b1, b2, b3) = (s * s * s, 3.0 * s * s * t, 3.0 * s * t * t, t * t * t);
        let a1 = [t0[0] * b1, t0[1] * b1];
        let a2 = [t1[0] * b2, t1[1] * b2];
        c00 += a1[0] * a1[0] + a1[1] * a1[1];
        c01 += a1[0] * a2[0] + a1[1] * a2[1];
        c11 += a2[0] * a2[0] + a2[1] * a2[1];
        let tmp = [pts[i][0] - (p0[0] * (b0 + b1) + p3[0] * (b2 + b3)), pts[i][1] - (p0[1] * (b0 + b1) + p3[1] * (b2 + b3))];
        x0 += a1[0] * tmp[0] + a1[1] * tmp[1];
        x1 += a2[0] * tmp[0] + a2[1] * tmp[1];
    }
    let det = c00 * c11 - c01 * c01;
    let seg = dist(p0, p3);
    let (mut al, mut ar) = if det.abs() > 1e-12 { ((x0 * c11 - x1 * c01) / det, (c00 * x1 - c01 * x0) / det) } else { (seg / 3.0, seg / 3.0) };
    if al < seg * 1e-3 || ar < seg * 1e-3 || al > seg * 2.0 || ar > seg * 2.0 {
        al = seg / 3.0;
        ar = seg / 3.0;
    }
    let c1 = [p0[0] + t0[0] * al, p0[1] + t0[1] * al];
    let c2 = [p3[0] + t1[0] * ar, p3[1] + t1[1] * ar];
    // the error: each point's distance from the curve, sampled finely
    let samples: Vec<P2> = (0..=64).map(|k| crate::curves::cubic(p0, c1, c2, p3, k as f64 / 64.0)).collect();
    let err = pts.iter().map(|q| samples.windows(2).map(|w| crate::model::dist_seg(*q, w[0], w[1])).fold(f64::INFINITY, f64::min)).fold(0.0, f64::max);
    Some(([p0, c1, c2, p3], err))
}

fn unit(v: P2) -> P2 {
    let l = v[0].hypot(v[1]);
    if l < 1e-12 { [0.0, 0.0] } else { [v[0] / l, v[1] / l] }
}

/// The outline as lines and curves: from each point, the longest run that a straight line (within
/// `line_tol`) or one curve (within `arc_tol`) covers, never across a sharp corner.
pub fn fit_polyline(p: &Polyline, line_tol: f64, arc_tol: f64, line_on: bool, arc_on: bool) -> BezPath {
    let mut pts = p.pts.clone();
    // drop repeated points
    pts.dedup_by(|a, b| dist(*a, *b) < 1e-9);
    if p.closed && pts.len() > 1 && dist(pts[0], *pts.last().unwrap()) < 1e-9 {
        pts.pop();
    }
    if pts.len() < 3 || (!line_on && !arc_on) {
        return BezPath::from_polyline(&Polyline { pts, closed: p.closed });
    }
    let n = pts.len();
    // a closed outline starts at its sharpest corner, so the seam isn't in the middle of a curve
    if p.closed {
        let k = (0..n).max_by(|&a, &b| turn_deg(pts[(a + n - 1) % n], pts[a], pts[(a + 1) % n]).total_cmp(&turn_deg(pts[(b + n - 1) % n], pts[b], pts[(b + 1) % n]))).unwrap_or(0);
        pts.rotate_left(k);
        pts.push(pts[0]);
    }
    let m = pts.len();
    let corner = |i: usize| -> bool {
        if i == 0 || i + 1 >= m {
            return true;
        }
        turn_deg(pts[i - 1], pts[i], pts[i + 1]) > CORNER_DEG
    };
    // tangent at a point inside a run: along its neighbours
    let tangent_out = |i: usize| -> P2 { if corner(i) { unit([pts[i + 1][0] - pts[i][0], pts[i + 1][1] - pts[i][1]]) } else { unit([pts[i + 1][0] - pts[i - 1][0], pts[i + 1][1] - pts[i - 1][1]]) } };
    let tangent_in = |j: usize| -> P2 { if corner(j) { unit([pts[j - 1][0] - pts[j][0], pts[j - 1][1] - pts[j][1]]) } else { unit([pts[j - 1][0] - pts[j + 1][0], pts[j - 1][1] - pts[j + 1][1]]) } };
    let mut nodes: Vec<BezNode> = vec![BezNode::corner(pts[0])];
    let mut i = 0;
    while i + 1 < m {
        // a straight run: as long as the line stays within the tolerance (and no corner in between)
        let mut j_line = i + 1;
        if line_on {
            while j_line + 1 < m && !corner(j_line) && line_error(&pts, i, j_line + 1) <= line_tol {
                j_line += 1;
            }
        }
        // one curve: as long as it stays within the tolerance
        let mut best_curve: Option<(usize, [P2; 4])> = None;
        if arc_on && arc_tol > 0.0 {
            let mut j = i + 2;
            while j < m && j - i <= MAX_RUN {
                if (i + 1..j).any(&corner) {
                    break;
                }
                match fit_cubic(&pts[i..=j], tangent_out(i), tangent_in(j)) {
                    Some((c, e)) if e <= arc_tol => best_curve = Some((j, c)),
                    _ => break,
                }
                j += 1;
            }
        }
        match best_curve {
            Some((j, c)) if j > j_line => {
                nodes.last_mut().unwrap().h_out = Some(c[1]);
                nodes.push(BezNode { p: c[3], h_in: Some(c[2]), h_out: None, smooth: false, fillet: None });
                i = j;
            }
            _ => {
                nodes.push(BezNode::corner(pts[j_line]));
                i = j_line;
            }
        }
    }
    if p.closed {
        // the last node is the first one again
        let last = nodes.pop().unwrap();
        nodes[0].h_in = last.h_in;
    }
    // a node between two curves that meet without a turn is smooth
    let k = nodes.len();
    for idx in 0..k {
        let nd = nodes[idx];
        if let (Some(a), Some(b)) = (nd.h_in, nd.h_out) {
            let t = turn_deg(a, nd.p, b);
            nodes[idx].smooth = t < 5.0 || (180.0 - t) < 5.0;
        }
    }
    BezPath { nodes, closed: p.closed }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dense_circle_becomes_a_few_curves() {
        let pts: Vec<P2> = (0..360).map(|k| {
            let a = (k as f64).to_radians();
            [20.0 * a.cos(), 20.0 * a.sin()]
        }).collect();
        let p = Polyline { pts, closed: true };
        let b = fit_polyline(&p, 0.0, 0.05, true, true);
        let curved = (0..b.segments()).filter(|&i| b.segment(i).4).count();
        assert!(b.nodes.len() < 40, "{} nodes", b.nodes.len());
        assert!(curved > 0);
        // every flattened point stays near the circle
        for q in b.flatten().pts {
            assert!((q[0].hypot(q[1]) - 20.0).abs() < 0.1);
        }
    }

    #[test]
    fn straight_runs_become_lines_and_corners_stay() {
        // a square with many points on each side
        let mut pts = Vec::new();
        for k in 0..10 { pts.push([k as f64, 0.0]); }
        for k in 0..10 { pts.push([10.0, k as f64]); }
        for k in 0..10 { pts.push([10.0 - k as f64, 10.0]); }
        for k in 0..10 { pts.push([0.0, 10.0 - k as f64]); }
        let b = fit_polyline(&Polyline { pts, closed: true }, 0.0, 0.05, true, true);
        assert_eq!(b.nodes.len(), 4);
        assert_eq!((0..b.segments()).filter(|&i| b.segment(i).4).count(), 0);
    }

    #[test]
    fn smoothing_keeps_open_ends() {
        let p = Polyline { pts: vec![[0.0, 0.0], [5.0, 3.0], [10.0, 0.0], [15.0, 3.0], [20.0, 0.0]], closed: false };
        let s = smooth_polyline(&p, 2.0);
        assert_eq!(s.pts[0], [0.0, 0.0]);
        assert_eq!(*s.pts.last().unwrap(), [20.0, 0.0]);
        assert!(s.pts.len() > p.pts.len());
    }
}
