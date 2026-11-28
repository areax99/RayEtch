//! Two tools at the bottom of the left bar (pictures 42-43):
//! - "Imposta il punto iniziale della forma": click an outline where the laser should start
//!   cutting it; ⇧+click also reverses its direction; ⌘+click puts back the default.
//! - "Arrotonda angoli": click a corner to round it with the radius set under the button.

use crate::app::RayEtch;
use crate::canvas::Xf;
use crate::curves::{BezNode, BezPath, FilletOrig, curves_of};
use crate::i18n::tr;
use crate::model::{Geometry, P2, Polyline};
use eframe::egui::{self, Color32, Pos2, Stroke};

/// How near (screen pixels) a click must be to an outline or a corner (estimated, as the node grab).
const PICK_PX: f32 = 9.0;
/// Corners straighter than this (degrees of turn) aren't rounded.
const MIN_TURN_DEG: f64 = 2.0;
/// "Radius:" default under the corner tool (picture 42: 5,00).
pub const DEFAULT_RADIUS: f64 = 5.0;

fn dist(a: P2, b: P2) -> f64 {
    (a[0] - b[0]).hypot(a[1] - b[1])
}

/// Where a path starts: rotated to begin at `frac` of its length (a closed one), or turned so the
/// nearer end leads (an open one); then reversed when asked. Used by the job planner.
pub fn apply_start(pl: &Polyline, frac: Option<f64>, reversed: bool) -> Polyline {
    let mut out = pl.clone();
    if let Some(f) = frac
        && pl.pts.len() >= 2
    {
        if pl.closed {
            let p = crate::model::path_point_at(pl, f);
            // the segment holding the point, the point put in, the ring turned to begin there
            let n = pl.pts.len();
            let mut best = (0usize, f64::INFINITY);
            for i in 0..n {
                let d = crate::model::dist_seg(p, pl.pts[i], pl.pts[(i + 1) % n]);
                if d < best.1 {
                    best = (i, d);
                }
            }
            let mut pts = pl.pts.clone();
            let at = best.0 + 1;
            if dist(pts[best.0], p) < 1e-9 {
                pts.rotate_left(best.0);
            } else if dist(pts[at % n], p) < 1e-9 {
                pts.rotate_left(at % n);
            } else {
                pts.insert(at, p);
                pts.rotate_left(at);
            }
            out.pts = pts;
        } else if f > 0.5 {
            out.pts.reverse();
        }
    }
    if reversed {
        if out.closed && out.pts.len() > 1 {
            // same start, other way round
            out.pts[1..].reverse();
        } else {
            out.pts.reverse();
        }
    }
    out
}

impl RayEtch {
    /// Start-point tool click: plain sets the start, Shift also reverses, Cmd/Ctrl resets.
    pub fn set_start_point(&mut self, world: P2, xf: &Xf, shift: bool, command: bool) {
        let tol = PICK_PX as f64 / xf.zoom as f64;
        let mut best: Option<(u64, usize, f64, f64)> = None;
        for s in self.doc.shapes.iter().filter(|s| !matches!(s.geom, Geometry::Image { .. })) {
            if let Some((i, f, d)) = s.nearest_on_outline(world)
                && d <= tol
                && best.is_none_or(|b| d < b.3)
            {
                best = Some((s.id, i, f, d));
            }
        }
        let Some((id, i, f, _)) = best else { return };
        self.checkpoint_now();
        if let Some(s) = self.doc.find_mut(id) {
            if command {
                s.start = None;
                s.reversed = false;
                self.status = tr("Punto iniziale ripristinato").into();
            } else {
                s.start = Some((i, f));
                if shift {
                    s.reversed = !s.reversed;
                }
                self.status = tr("Punto iniziale impostato").into();
            }
        }
        self.selection = vec![id];
        self.dirty = true;
    }

    /// Corner tool click. A rounded corner (its arc or either end) is put back as it was when
    /// clicked with the radius it has, or rounded again with the new one; a sharp corner is rounded.
    pub fn round_corner(&mut self, world: P2, xf: &Xf, radius: f64) {
        let pick = PICK_PX as f64 / xf.zoom as f64 * 1.5;
        // rounded corners first: the arc's middle and its two ends
        let mut arc: Option<(u64, usize, usize, f64)> = None;
        let mut corner: Option<(u64, usize, usize, f64)> = None;
        for s in self.doc.shapes.iter().filter(|s| !matches!(s.geom, Geometry::Image { .. } | Geometry::Text { .. })) {
            for (pi, p) in curves_of(&s.geom).iter().enumerate() {
                let n = p.nodes.len();
                for (ni, node) in p.nodes.iter().enumerate() {
                    if node.fillet.is_some() && n >= 2 {
                        let (p0, c1, c2, p3, _) = p.segment(ni);
                        let d = [p0, p3, crate::curves::cubic(p0, c1, c2, p3, 0.5)]
                            .iter()
                            .map(|q| dist(s.to_world(*q), world))
                            .fold(f64::INFINITY, f64::min);
                        if d <= pick && arc.is_none_or(|b| d < b.3) {
                            arc = Some((s.id, pi, ni, d));
                        }
                    }
                    let d = dist(s.to_world(node.p), world);
                    if d <= pick && corner.is_none_or(|b| d < b.3) {
                        corner = Some((s.id, pi, ni, d));
                    }
                }
            }
        }
        let Some((id, pi, ni, _)) = arc.or(corner) else { return };
        let Some(s) = self.doc.find(id).cloned() else { return };
        // the radius in the shape's own units (a scaled shape is rounded as it looks)
        let k = ((s.sx.abs() + s.sy.abs()) / 2.0).max(1e-9);
        let r = radius / k;
        let mut paths = curves_of(&s.geom);
        let status;
        if arc.is_some() {
            let was = paths[pi].nodes[ni].fillet.map(|f| f.radius).unwrap_or(0.0);
            let at = unfillet(&mut paths[pi], ni);
            if (was - r).abs() <= 1e-6 * r.max(1.0) {
                status = tr("Angolo ripristinato");
            } else {
                fillet(&mut paths[pi], at, r);
                status = tr("Raggio dell'angolo cambiato");
            }
        } else if fillet(&mut paths[pi], ni, r) {
            status = tr("Angolo arrotondato");
        } else {
            self.status = tr("Questo punto non è un angolo da arrotondare").into();
            return;
        }
        self.checkpoint_now();
        if let Some(sm) = self.doc.find_mut(id) {
            sm.geom = Geometry::Curves { subpaths: paths };
            sm.barcode = None;
            sm.start = None;
        }
        self.selection = vec![id];
        self.dirty = true;
        self.status = status.into();
    }
}

/// Put a rounded corner back: the arc starting at node `i` (its two nodes) becomes the corner it
/// replaced. Returns the corner's index.
pub fn unfillet(p: &mut BezPath, i: usize) -> usize {
    let Some(o) = p.nodes[i].fillet else { return i };
    let n = p.nodes.len();
    let j = (i + 1) % n;
    let corner = BezNode { p: o.p, h_in: o.h_in, h_out: o.h_out, smooth: o.smooth, fillet: None };
    if j > i {
        p.nodes.remove(j);
        p.nodes[i] = corner;
        i
    } else {
        // the arc wraps from the last node to the first
        p.nodes.remove(i);
        p.nodes[0] = corner;
        0
    }
}

/// Round node `i` of a path with an arc of radius `r`, tangent to the two sides (cut back so the
/// arc never takes more than half of either side). False when it isn't a corner.
pub fn fillet(p: &mut BezPath, i: usize, r: f64) -> bool {
    let asked = r;
    let n = p.nodes.len();
    if n < 3 || r <= 0.0 || (!p.closed && (i == 0 || i + 1 == n)) {
        return false;
    }
    let c = p.nodes[i].p;
    // the directions the sides leave the corner (along a handle when the side is a curve)
    let prev = p.nodes[(i + n - 1) % n];
    let next = p.nodes[(i + 1) % n];
    let a_dir = p.nodes[i].h_in.unwrap_or(prev.h_out.unwrap_or(prev.p));
    let b_dir = p.nodes[i].h_out.unwrap_or(next.h_in.unwrap_or(next.p));
    let unit = |q: P2| {
        let (dx, dy) = (q[0] - c[0], q[1] - c[1]);
        let l = dx.hypot(dy);
        if l < 1e-12 { None } else { Some([dx / l, dy / l]) }
    };
    let (Some(u), Some(v)) = (unit(a_dir), unit(b_dir)) else { return false };
    let cos = (u[0] * v[0] + u[1] * v[1]).clamp(-1.0, 1.0);
    let theta = cos.acos(); // angle between the two sides at the corner
    let turn = std::f64::consts::PI - theta;
    if turn.to_degrees() < MIN_TURN_DEG || theta < 1e-6 {
        return false;
    }
    // tangent points at d from the corner, the arc's handles 4/3·tan(turn/4)·r long
    let room = (dist(c, prev.p) / 2.0).min(dist(c, next.p) / 2.0);
    let d = (r / (theta / 2.0).tan()).min(room);
    let r = d * (theta / 2.0).tan();
    let h = 4.0 / 3.0 * (turn / 4.0).tan() * r;
    let a = [c[0] + u[0] * d, c[1] + u[1] * d];
    let b = [c[0] + v[0] * d, c[1] + v[1] * d];
    let o = p.nodes[i];
    let orig = FilletOrig { p: o.p, h_in: o.h_in, h_out: o.h_out, smooth: o.smooth, radius: asked };
    let na = BezNode { p: a, h_in: None, h_out: Some([a[0] - u[0] * h, a[1] - u[1] * h]), smooth: false, fillet: Some(orig) };
    let nb = BezNode { p: b, h_in: Some([b[0] - v[0] * h, b[1] - v[1] * h]), h_out: None, smooth: false, fillet: None };
    // a curved side keeps its own handle on the far end; this end turns straight into the arc
    p.nodes.remove(i);
    p.nodes.insert(i, nb);
    p.nodes.insert(i, na);
    true
}

/// The start of each outline (a dot) and its direction (an arrow), on every shape while the
/// start-point tool is on.
pub fn draw_starts(app: &RayEtch, painter: &egui::Painter, xf: &Xf) {
    let col = Color32::from_rgb(40, 170, 80);
    for s in app.doc.shapes.iter().filter(|s| !matches!(s.geom, Geometry::Image { .. })) {
        for (i, pl) in s.world_paths().iter().enumerate() {
            if pl.pts.len() < 2 {
                continue;
            }
            let frac = s.start.filter(|st| st.0 == i).map(|st| st.1);
            let p = apply_start(pl, frac, s.reversed);
            let a = xf.to_screen(p.pts[0]);
            // the direction: toward the first point a few pixels away
            let mut b = xf.to_screen(p.pts[1]);
            for q in p.pts.iter().skip(1) {
                let sq = xf.to_screen(*q);
                if sq.distance(a) > 14.0 {
                    b = sq;
                    break;
                }
            }
            let dir = (b - a).normalized();
            if !dir.is_finite() {
                continue;
            }
            let tip = a + dir * 14.0;
            let side = egui::vec2(-dir.y, dir.x) * 4.0;
            let set = frac.is_some() || s.reversed;
            painter.circle_filled(a, if set { 4.5 } else { 3.5 }, if set { col } else { col.gamma_multiply(0.6) });
            painter.line_segment([a, tip], Stroke::new(1.5, col));
            painter.add(egui::Shape::convex_polygon(vec![tip + dir * 4.0, tip + side, tip - side], col, Stroke::NONE));
        }
    }
}

/// While "Arrotonda angoli" is on: a small square on each corner that can be rounded, a filled
/// one on both ends of each rounded corner (picture 42).
pub fn draw_corners(app: &RayEtch, painter: &egui::Painter, xf: &Xf) {
    let col = Color32::from_rgb(150, 60, 40);
    for s in app.doc.shapes.iter().filter(|s| !matches!(s.geom, Geometry::Image { .. } | Geometry::Text { .. })) {
        for p in curves_of(&s.geom) {
            let n = p.nodes.len();
            if n < 3 || n > 400 {
                continue;
            }
            for (i, node) in p.nodes.iter().enumerate() {
                let c = xf.to_screen(s.to_world(node.p));
                if node.fillet.is_some() {
                    let e = xf.to_screen(s.to_world(p.nodes[(i + 1) % n].p));
                    for q in [c, e] {
                        painter.rect_filled(egui::Rect::from_center_size(q, egui::vec2(5.0, 5.0)), 0.0, col);
                    }
                    continue;
                }
                let mut probe = p.clone();
                let after_arc = i > 0 && p.nodes[i - 1].fillet.is_some() || (i == 0 && p.closed && p.nodes[n - 1].fillet.is_some());
                if !after_arc && fillet(&mut probe, i, 1.0) {
                    painter.rect_stroke(egui::Rect::from_center_size(c, egui::vec2(6.0, 6.0)), 0.0, Stroke::new(1.0, col), egui::StrokeKind::Middle);
                }
            }
        }
    }
}

/// The two tool icons, in the left bar's style.
pub fn paint_icon(p: &egui::Painter, c: Pos2, fillet_tool: bool, col: Color32, k: f32) {
    let o = |x: f32, y: f32| c + egui::vec2(x, y) * k;
    let st = Stroke::new(1.6 * k, col);
    if fillet_tool {
        // two sides meeting in a dashed corner, a round arc between them
        p.add(egui::Shape::dashed_line(&[o(-9.0, 0.0), o(-1.0, -6.0)], Stroke::new(1.0 * k, col), 2.0, 2.0));
        p.add(egui::Shape::dashed_line(&[o(-9.0, 0.0), o(-1.0, 6.0)], Stroke::new(1.0 * k, col), 2.0, 2.0));
        let pts: Vec<Pos2> = (0..=10)
            .map(|j| {
                let a = (-60.0 + 120.0 * j as f32 / 10.0).to_radians();
                o(5.0 - 7.0 * a.cos(), 9.0 * a.sin())
            })
            .collect();
        p.add(egui::Shape::line(pts, st));
    } else {
        // a shape with an arrow at its start
        p.add(egui::Shape::closed_line(vec![o(-8.0, -4.0), o(-2.0, -9.0), o(8.0, -4.0), o(8.0, 8.0), o(-8.0, 8.0)], st));
        p.line_segment([o(-2.0, -9.0), o(6.0, -12.0)], Stroke::new(1.4 * k, col));
        p.add(egui::Shape::convex_polygon(vec![o(9.0, -13.0), o(4.0, -14.0), o(5.5, -9.5)], col, Stroke::NONE));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A square's corner rounded with r = 2 gives tangent points 2 mm along each side and an arc
    /// 2 mm from the corner's centre point; a start point turns a ring to begin there.
    #[test]
    fn fillet_and_start_point() {
        let mut sq = curves_of(&Geometry::Rect { w: 20.0, h: 20.0, radius: 0.0 })[0].clone();
        assert!(fillet(&mut sq, 0, 2.0));
        assert_eq!(sq.nodes.len(), 5);
        let (a, b) = (sq.nodes[0].p, sq.nodes[1].p);
        assert!(dist(a, [-10.0, -8.0]) < 1e-9 && dist(b, [-8.0, -10.0]) < 1e-9, "{a:?} {b:?}");
        // the arc's middle is r away from the circle's centre (-8, -8)
        let f = sq.flatten();
        let mid = crate::curves::cubic(a, sq.nodes[0].h_out.unwrap(), sq.nodes[1].h_in.unwrap(), b, 0.5);
        assert!((dist(mid, [-8.0, -8.0]) - 2.0).abs() < 0.01, "{mid:?}");
        assert!(f.pts.len() > 5);
        let ring = Polyline { pts: vec![[0.0, 0.0], [10.0, 0.0], [10.0, 10.0], [0.0, 10.0]], closed: true };
        let st = apply_start(&ring, Some(0.125), false);
        assert!(dist(st.pts[0], [5.0, 0.0]) < 1e-9 && dist(st.pts[1], [10.0, 0.0]) < 1e-9);
        // clicking the rounded corner again puts it back as it was
        let at = unfillet(&mut sq, 0);
        assert_eq!(sq.nodes.len(), 4);
        assert!(dist(sq.nodes[at].p, [-10.0, -10.0]) < 1e-9 && sq.nodes[at].fillet.is_none());
        let rv = apply_start(&ring, Some(0.125), true);
        assert!(dist(rv.pts[0], [5.0, 0.0]) < 1e-9 && dist(rv.pts[1], [0.0, 0.0]) < 1e-9);
    }
}
