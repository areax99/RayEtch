//! Curves: outlines made of nodes joined by straight lines or cubic Bézier curves, and the
//! "Modifica nodi" tool that edits them (reference pictures 23-32: the original's node toolbar
//! and its keys S, L, C, D, I, M, B, T, E, A).
//!
//! A node has a point and, for the curve on each side, a handle (none: that side is straight).
//! A smooth node keeps its two handles on one line; a corner node moves them on their own.
//! Shapes keep their own kind until a node is changed: then they become a Curves shape.

use crate::app::{RayEtch, Tool};
use crate::canvas::Xf;
use crate::i18n::tr;
use crate::model::{Geometry, P2, Polyline};
use eframe::egui::{self, Color32, Pos2, Stroke};
use serde::{Deserialize, Serialize};

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq)]
pub struct BezNode {
    pub p: P2,
    /// handle of the curve coming in (from the node before)
    pub h_in: Option<P2>,
    /// handle of the curve going out (to the node after)
    pub h_out: Option<P2>,
    /// smooth: the two handles stay on one line through the node
    #[serde(default)]
    pub smooth: bool,
    /// on the first node of a rounded corner's arc: the corner it replaced and the radius asked,
    /// so "Arrotonda angoli" can put it back or round it again (shapetools.rs)
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fillet: Option<FilletOrig>,
}

/// A corner as it was before it was rounded, and the radius it was rounded with.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq)]
pub struct FilletOrig {
    pub p: P2,
    pub h_in: Option<P2>,
    pub h_out: Option<P2>,
    pub smooth: bool,
    pub radius: f64,
}

impl BezNode {
    pub fn corner(p: P2) -> Self {
        BezNode { p, h_in: None, h_out: None, smooth: false, fillet: None }
    }
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Default)]
pub struct BezPath {
    pub nodes: Vec<BezNode>,
    pub closed: bool,
}

/// Ellipse quarter as a cubic: handle length = KAPPA × radius.
const KAPPA: f64 = 0.552_284_749_8;
/// Pieces a curve is drawn and cut with: about one per FLATTEN_MM, within these bounds.
const FLATTEN_MM: f64 = 0.25;
const FLATTEN_MIN: usize = 4;
const FLATTEN_MAX: usize = 96;
/// Node, handle and line grab distance in screen pixels (estimated, as NODE_GRAB_PX).
const GRAB_PX: f32 = 7.0;

fn lerp(a: P2, b: P2, t: f64) -> P2 {
    [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t]
}
fn dist(a: P2, b: P2) -> f64 {
    (a[0] - b[0]).hypot(a[1] - b[1])
}

pub fn cubic(p0: P2, c1: P2, c2: P2, p3: P2, t: f64) -> P2 {
    let u = 1.0 - t;
    let (a, b, c, d) = (u * u * u, 3.0 * u * u * t, 3.0 * u * t * t, t * t * t);
    [a * p0[0] + b * c1[0] + c * c2[0] + d * p3[0], a * p0[1] + b * c1[1] + c * c2[1] + d * p3[1]]
}

impl BezPath {
    pub fn segments(&self) -> usize {
        let n = self.nodes.len();
        if n < 2 { 0 } else if self.closed { n } else { n - 1 }
    }

    /// Segment i: its four points (a straight side's handle sits on its own end) and whether it curves.
    pub fn segment(&self, i: usize) -> (P2, P2, P2, P2, bool) {
        let n = self.nodes.len();
        let (a, b) = (self.nodes[i], self.nodes[(i + 1) % n]);
        let curved = a.h_out.is_some() || b.h_in.is_some();
        (a.p, a.h_out.unwrap_or(a.p), b.h_in.unwrap_or(b.p), b.p, curved)
    }

    fn steps(&self, i: usize) -> usize {
        let (p0, c1, c2, p3, curved) = self.segment(i);
        if !curved {
            return 1;
        }
        let len = dist(p0, c1) + dist(c1, c2) + dist(c2, p3);
        ((len / FLATTEN_MM) as usize).clamp(FLATTEN_MIN, FLATTEN_MAX)
    }

    pub fn flatten(&self) -> Polyline {
        let mut pts = Vec::new();
        if let Some(f) = self.nodes.first() {
            pts.push(f.p);
        }
        for i in 0..self.segments() {
            let (p0, c1, c2, p3, _) = self.segment(i);
            let k = self.steps(i);
            for j in 1..=k {
                pts.push(cubic(p0, c1, c2, p3, j as f64 / k as f64));
            }
        }
        if self.closed && pts.len() > 1 {
            pts.pop();
        }
        Polyline { pts, closed: self.closed }
    }

    pub fn from_polyline(p: &Polyline) -> Self {
        BezPath { nodes: p.pts.iter().map(|q| BezNode::corner(*q)).collect(), closed: p.closed }
    }

    /// The point of segment i nearest `p`: (t, the point, distance).
    pub fn nearest_on(&self, i: usize, p: P2) -> (f64, P2, f64) {
        let (p0, c1, c2, p3, curved) = self.segment(i);
        // a straight line: t measured along it (split puts the node at lerp(p0, p3, t)); the
        // cubic with handles on its ends would run along it unevenly and the node landed elsewhere
        if !curved {
            let (vx, vy) = (p3[0] - p0[0], p3[1] - p0[1]);
            let l2 = (vx * vx + vy * vy).max(1e-18);
            let t = (((p[0] - p0[0]) * vx + (p[1] - p0[1]) * vy) / l2).clamp(0.0, 1.0);
            let q = lerp(p0, p3, t);
            return (t, q, dist(q, p));
        }
        let k = self.steps(i).max(16);
        let mut best = (0.0, p0, f64::INFINITY);
        for j in 0..k {
            let (t0, t1) = (j as f64 / k as f64, (j + 1) as f64 / k as f64);
            let (a, b) = (cubic(p0, c1, c2, p3, t0), cubic(p0, c1, c2, p3, t1));
            let (vx, vy) = (b[0] - a[0], b[1] - a[1]);
            let l2 = (vx * vx + vy * vy).max(1e-18);
            let s = (((p[0] - a[0]) * vx + (p[1] - a[1]) * vy) / l2).clamp(0.0, 1.0);
            let q = [a[0] + vx * s, a[1] + vy * s];
            let d = dist(q, p);
            if d < best.2 {
                best = (t0 + (t1 - t0) * s, q, d);
            }
        }
        best
    }

    /// Split segment i at t (de Casteljau): a new node goes in after node i; the curve keeps its shape.
    pub fn split(&mut self, i: usize, t: f64) -> usize {
        let n = self.nodes.len();
        let (p0, c1, c2, p3, curved) = self.segment(i);
        let j = (i + 1) % n;
        if !curved {
            self.nodes.insert(i + 1, BezNode::corner(lerp(p0, p3, t)));
            return i + 1;
        }
        let (a, b, c) = (lerp(p0, c1, t), lerp(c1, c2, t), lerp(c2, p3, t));
        let (d, e) = (lerp(a, b, t), lerp(b, c, t));
        let m = lerp(d, e, t);
        self.nodes[i].h_out = Some(a);
        self.nodes[j].h_in = Some(c);
        self.nodes.insert(i + 1, BezNode { p: m, h_in: Some(d), h_out: Some(e), smooth: true, fillet: None });
        i + 1
    }
}

/// A shape's outlines as editable curves (local coordinates), without changing the shape.
pub fn curves_of(g: &Geometry) -> Vec<BezPath> {
    match g {
        Geometry::Curves { subpaths } => subpaths.clone(),
        Geometry::Rect { w, h, radius } if *radius <= 0.0 => {
            let (x, y) = (w / 2.0, h / 2.0);
            vec![BezPath { nodes: [[-x, -y], [x, -y], [x, y], [-x, y]].iter().map(|p| BezNode::corner(*p)).collect(), closed: true }]
        }
        Geometry::Ellipse { rx, ry } => {
            let (kx, ky) = (rx * KAPPA, ry * KAPPA);
            let n = |p: P2, hin: P2, hout: P2| BezNode { p, h_in: Some(hin), h_out: Some(hout), smooth: true, fillet: None };
            vec![BezPath {
                nodes: vec![
                    n([*rx, 0.0], [*rx, -ky], [*rx, ky]),
                    n([0.0, *ry], [kx, *ry], [-kx, *ry]),
                    n([-rx, 0.0], [-rx, ky], [-rx, -ky]),
                    n([0.0, -ry], [-kx, -ry], [kx, -ry]),
                ],
                closed: true,
            }]
        }
        other => other.local_paths().iter().map(BezPath::from_polyline).collect(),
    }
}

// ------------------------------------------------------------------ the tool

/// The node toolbar's modes (pictures 24-32), each with its key.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum NodeMode {
    #[default]
    Select,
    Insert,
    DeleteNode,
    DeleteLine,
    Smooth,
    Corner,
    Break,
    LineToCurve,
    CurveToLine,
    Align,
}

impl NodeMode {
    pub const ALL: [NodeMode; 10] = [
        NodeMode::Select,
        NodeMode::Insert,
        NodeMode::DeleteNode,
        NodeMode::DeleteLine,
        NodeMode::Smooth,
        NodeMode::Corner,
        NodeMode::Break,
        NodeMode::LineToCurve,
        NodeMode::CurveToLine,
        NodeMode::Align,
    ];

    /// The key that does the same with the pointer over the drawing (picture 23).
    pub fn key(self) -> Option<&'static str> {
        Some(match self {
            NodeMode::Select => return None,
            NodeMode::Insert => "I",
            NodeMode::DeleteNode | NodeMode::DeleteLine => "D",
            NodeMode::Smooth | NodeMode::LineToCurve => "S",
            NodeMode::Corner => "C",
            NodeMode::Break => "B",
            NodeMode::CurveToLine => "L",
            NodeMode::Align => "A",
        })
    }

    /// The original's tooltips (pictures 22, 24-32).
    pub fn tip(self) -> &'static str {
        match self {
            NodeMode::Select => tr("Fai clic per selezionare forme o nodi"),
            NodeMode::Insert => tr("Fai clic su una linea o curva per inserire un nuovo nodo (oppure premi il tasto I)"),
            NodeMode::DeleteNode => tr("Fai clic per eliminare un nodo esistente (oppure premi il tasto D)"),
            NodeMode::DeleteLine => tr("Fai clic per eliminare una linea o curva esistente (oppure premi il tasto D)"),
            NodeMode::Smooth => tr("Fai clic per lisciare un nodo esistente (oppure premi il tasto S)"),
            NodeMode::Corner => tr("Fai clic per convertire un nodo liscio in un angolo (oppure premi il tasto C)"),
            NodeMode::Break => tr("Fai clic per spezzare una forma a livello di un nodo (oppure premi il tasto B)"),
            NodeMode::LineToCurve => tr("Fai clic per convertire una linea in una curva (oppure premi il tasto S)"),
            NodeMode::CurveToLine => tr("Fai clic per convertire una curva in una linea (oppure premi il tasto L)"),
            NodeMode::Align => tr("Fai clic per allineare le forme attualmente selezionate all'asse più vicino alla linea su cui si è fatto clic (oppure premi il tasto A)"),
        }
    }
}

/// What a drag on the canvas moves.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Grab {
    Node(usize, usize),
    HandleIn(usize, usize),
    HandleOut(usize, usize),
    /// a line or curve, picked at t, bent through the pointer
    Segment(usize, usize, f64),
}

/// What is under a point (screen), nearest first: handles of the picked node, nodes, then lines.
fn hit(paths: &[BezPath], to_screen: &dyn Fn(P2) -> Pos2, picked: Option<(usize, usize)>, pos: Pos2, world: P2, tol: f64, to_local: &dyn Fn(P2) -> P2) -> Option<Grab> {
    if let Some((pi, ni)) = picked
        && let Some(n) = paths.get(pi).and_then(|p| p.nodes.get(ni))
    {
        if n.h_in.is_some_and(|h| to_screen(h).distance(pos) <= GRAB_PX) {
            return Some(Grab::HandleIn(pi, ni));
        }
        if n.h_out.is_some_and(|h| to_screen(h).distance(pos) <= GRAB_PX) {
            return Some(Grab::HandleOut(pi, ni));
        }
    }
    for (pi, p) in paths.iter().enumerate() {
        for (ni, n) in p.nodes.iter().enumerate() {
            if to_screen(n.p).distance(pos) <= GRAB_PX {
                return Some(Grab::Node(pi, ni));
            }
        }
    }
    let l = to_local(world);
    let mut best: Option<(usize, usize, f64, f64)> = None;
    for (pi, p) in paths.iter().enumerate() {
        for i in 0..p.segments() {
            let (t, q, _) = p.nearest_on(i, l);
            let d = to_screen(q).distance(pos) as f64;
            if d <= tol.max(GRAB_PX as f64) && best.is_none_or(|b| d < b.3) {
                best = Some((pi, i, t, d));
            }
        }
    }
    best.map(|(pi, i, t, _)| Grab::Segment(pi, i, t))
}

impl RayEtch {
    /// The edited shape's curves (local), and its id.
    fn node_curves(&self) -> Option<(u64, Vec<BezPath>)> {
        let id = self.node_edit.shape?;
        let s = self.doc.find(id)?;
        Some((id, curves_of(&s.geom)))
    }

    /// Put edited curves back into the shape (it becomes a Curves shape).
    fn set_node_curves(&mut self, id: u64, mut paths: Vec<BezPath>) {
        paths.retain(|p| p.nodes.len() >= 2);
        if let Some(s) = self.doc.find_mut(id) {
            s.geom = Geometry::Curves { subpaths: paths };
            s.barcode = None;
        }
        self.dirty = true;
    }

    /// Apply a node mode at a world point (a click with that mode, or its key under the pointer).
    pub fn node_action(&mut self, mode: NodeMode, world: P2, xf: &Xf, tol: f64) -> bool {
        let Some((id, mut paths)) = self.node_curves() else { return false };
        let Some(s) = self.doc.find(id).cloned() else { return false };
        let to_screen = |p: P2| xf.to_screen(s.to_world(p));
        let to_local = |p: P2| s.to_local(p);
        let pos = xf.to_screen(world);
        let g = hit(&paths, &to_screen, None, pos, world, tol, &to_local);
        let node = match g {
            Some(Grab::Node(pi, ni)) => Some((pi, ni)),
            _ => None,
        };
        let seg = match g {
            Some(Grab::Segment(pi, i, t)) => Some((pi, i, t)),
            _ => None,
        };
        let mut changed = true;
        match mode {
            NodeMode::Select => changed = false,
            NodeMode::Insert => match seg {
                Some((pi, i, t)) => {
                    let ni = paths[pi].split(i, t);
                    self.node_edit.picked = Some((pi, ni));
                }
                None => changed = false,
            },
            NodeMode::DeleteNode => match node {
                Some((pi, ni)) if paths[pi].nodes.len() > 2 => {
                    paths[pi].nodes.remove(ni);
                    self.node_edit.picked = None;
                }
                _ => changed = false,
            },
            NodeMode::DeleteLine => match seg {
                Some((pi, i, _)) => {
                    let p = paths.remove(pi);
                    let n = p.nodes.len();
                    if p.closed {
                        // the closed outline opens where the line was: it starts after it
                        let mut nodes: Vec<BezNode> = (0..n).map(|k| p.nodes[(i + 1 + k) % n]).collect();
                        nodes[0].h_in = None;
                        nodes[n - 1].h_out = None;
                        paths.insert(pi, BezPath { nodes, closed: false });
                    } else {
                        let (mut a, mut b) = (p.nodes[..=i].to_vec(), p.nodes[i + 1..].to_vec());
                        if let Some(x) = a.last_mut() {
                            x.h_out = None;
                        }
                        if let Some(x) = b.first_mut() {
                            x.h_in = None;
                        }
                        for part in [b, a] {
                            if part.len() >= 2 {
                                paths.insert(pi, BezPath { nodes: part, closed: false });
                            }
                        }
                    }
                    self.node_edit.picked = None;
                }
                None => changed = false,
            },
            NodeMode::Smooth | NodeMode::LineToCurve => {
                if let (Some((pi, ni)), NodeMode::Smooth) = (node, mode) {
                    smooth_node(&mut paths[pi], ni);
                    self.node_edit.picked = Some((pi, ni));
                } else if let Some((pi, i, _)) = seg {
                    line_to_curve(&mut paths[pi], i);
                } else if let Some((pi, ni)) = node {
                    smooth_node(&mut paths[pi], ni);
                } else {
                    changed = false;
                }
            }
            NodeMode::Corner => match node {
                Some((pi, ni)) => {
                    paths[pi].nodes[ni].smooth = false;
                    self.node_edit.picked = Some((pi, ni));
                }
                None => changed = false,
            },
            NodeMode::CurveToLine => match seg {
                Some((pi, i, _)) => {
                    let n = paths[pi].nodes.len();
                    paths[pi].nodes[i].h_out = None;
                    paths[pi].nodes[(i + 1) % n].h_in = None;
                }
                None => changed = false,
            },
            NodeMode::Break => match node {
                Some((pi, ni)) => {
                    let p = paths.remove(pi);
                    let n = p.nodes.len();
                    if p.closed {
                        // opens at the node: the node is both ends now
                        let mut nodes: Vec<BezNode> = (0..=n).map(|k| p.nodes[(ni + k) % n]).collect();
                        nodes[0].h_in = None;
                        nodes[n].h_out = None;
                        nodes[0].smooth = false;
                        nodes[n].smooth = false;
                        paths.insert(pi, BezPath { nodes, closed: false });
                    } else if ni > 0 && ni + 1 < n {
                        let (mut a, mut b) = (p.nodes[..=ni].to_vec(), p.nodes[ni..].to_vec());
                        a[ni].h_out = None;
                        b[0].h_in = None;
                        paths.insert(pi, BezPath { nodes: b, closed: false });
                        paths.insert(pi, BezPath { nodes: a, closed: false });
                    } else {
                        paths.insert(pi, p);
                        changed = false;
                    }
                    self.node_edit.picked = None;
                }
                None => changed = false,
            },
            NodeMode::Align => {
                // the clicked line's direction turned to the nearest axis: the selection turns with it
                if let Some((pi, i, _)) = seg {
                    let (p0, _, _, p3, _) = paths[pi].segment(i);
                    let (a, b) = (s.to_world(p0), s.to_world(p3));
                    let ang = (b[1] - a[1]).atan2(b[0] - a[0]).to_degrees();
                    let target = (ang / 90.0).round() * 90.0;
                    let turn = target - ang;
                    if turn.abs() > 1e-9 {
                        self.checkpoint_now();
                        let c = self.doc.bbox_of(&self.selection).center();
                        let sel = self.selection.clone();
                        for sh in self.doc.shapes.iter_mut().filter(|x| sel.contains(&x.id)) {
                            sh.rotate_about(turn, c);
                        }
                        self.dirty = true;
                        return true;
                    }
                }
                return false;
            }
        }
        if changed {
            self.checkpoint_now();
            self.set_node_curves(id, paths);
        }
        changed
    }

    /// Canc / D with a node picked removes it (an outline keeps at least two nodes).
    pub fn delete_picked_node(&mut self) {
        let Some((id, mut paths)) = self.node_curves() else { return };
        let Some((pi, ni)) = self.node_edit.picked else { return };
        let Some(p) = paths.get_mut(pi) else { return };
        if p.nodes.len() <= 2 || ni >= p.nodes.len() {
            return;
        }
        self.checkpoint_now();
        p.nodes.remove(ni);
        self.set_node_curves(id, paths);
        self.node_edit.picked = None;
    }
}

/// Smooth a node: handles on the line through its neighbours, a third of the way to each.
pub fn smooth_node(p: &mut BezPath, i: usize) {
    let n = p.nodes.len();
    if n < 2 {
        return;
    }
    let prev = if i > 0 { Some(p.nodes[i - 1].p) } else if p.closed { Some(p.nodes[n - 1].p) } else { None };
    let next = if i + 1 < n { Some(p.nodes[i + 1].p) } else if p.closed { Some(p.nodes[0].p) } else { None };
    let c = p.nodes[i].p;
    let (a, b) = (prev.unwrap_or(c), next.unwrap_or(c));
    let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
    let l = dx.hypot(dy).max(1e-9);
    let (ux, uy) = (dx / l, dy / l);
    let node = &mut p.nodes[i];
    if let Some(a) = prev {
        let k = dist(a, c) / 3.0;
        node.h_in = Some([c[0] - ux * k, c[1] - uy * k]);
    }
    if let Some(b) = next {
        let k = dist(b, c) / 3.0;
        node.h_out = Some([c[0] + ux * k, c[1] + uy * k]);
    }
    node.smooth = true;
}

/// A straight line becomes a curve: its handles a third of the way along it (it still looks
/// straight until a handle or the line is dragged).
pub fn line_to_curve(p: &mut BezPath, i: usize) {
    let n = p.nodes.len();
    let j = (i + 1) % n;
    let (a, b) = (p.nodes[i].p, p.nodes[j].p);
    if p.nodes[i].h_out.is_none() {
        p.nodes[i].h_out = Some(lerp(a, b, 1.0 / 3.0));
    }
    if p.nodes[j].h_in.is_none() {
        p.nodes[j].h_in = Some(lerp(a, b, 2.0 / 3.0));
    }
}

/// Move a handle; on a smooth node the other one turns to stay opposite (keeping its length).
fn move_handle(n: &mut BezNode, out: bool, to: P2) {
    let other = if out { n.h_in } else { n.h_out };
    if out { n.h_out = Some(to) } else { n.h_in = Some(to) }
    if n.smooth
        && let Some(o) = other
    {
        let k = dist(o, n.p);
        let (dx, dy) = (n.p[0] - to[0], n.p[1] - to[1]);
        let l = dx.hypot(dy).max(1e-9);
        let q = [n.p[0] + dx / l * k, n.p[1] + dy / l * k];
        if out { n.h_in = Some(q) } else { n.h_out = Some(q) }
    }
}

/// The key of a node mode, pressed with the pointer over the drawing (picture 23).
fn key_mode(ctx: &egui::Context) -> Option<NodeMode> {
    use egui::Key;
    ctx.input(|i| {
        if i.modifiers.command || i.modifiers.alt {
            return None;
        }
        for (k, m) in [
            (Key::I, NodeMode::Insert),
            (Key::D, NodeMode::DeleteNode),
            (Key::S, NodeMode::Smooth),
            (Key::C, NodeMode::Corner),
            (Key::B, NodeMode::Break),
            (Key::L, NodeMode::CurveToLine),
            (Key::A, NodeMode::Align),
        ] {
            if i.key_pressed(k) {
                return Some(m);
            }
        }
        if i.key_pressed(Key::M) {
            return Some(NodeMode::Select);
        }
        None
    })
}

/// Modifica nodi on the canvas: click a shape to show its nodes; drag a node, a handle or a line
/// (a line bends into a curve through the pointer); the node toolbar's mode or its key acts on
/// what is under the pointer.
pub fn canvas_nodes(app: &mut RayEtch, resp: &egui::Response, _painter: &egui::Painter, xf: &Xf, hover: Option<Pos2>, tol: f64) {
    let ctx = resp.ctx.clone();
    let world_at = |p: Pos2| xf.to_world(p);
    // keys act where the pointer is (D deletes a node, or the line under it)
    if !ctx.egui_wants_keyboard_input()
        && let (Some(m), Some(h)) = (key_mode(&ctx), hover)
    {
        let w = world_at(h);
        if ctx.input(|i| i.key_pressed(egui::Key::M)) {
            // M: a node in the middle of the line under the pointer
            midpoint_node(app, w, xf, tol);
        } else if m == NodeMode::DeleteNode {
            // D: the node under the pointer, else the line under it
            if !app.node_action(NodeMode::DeleteNode, w, xf, tol) {
                app.node_action(NodeMode::DeleteLine, w, xf, tol);
            }
        } else {
            // S smooths the node, or turns the line into a curve
            app.node_action(m, w, xf, tol);
        }
    }

    let Some((id, paths)) = app.node_curves() else {
        if resp.clicked()
            && let Some(p) = resp.interact_pointer_pos().map(world_at)
        {
            pick_shape(app, p, tol);
        }
        app.status = tr("Modifica nodi: fai clic su una forma per vederne i nodi").into();
        return;
    };
    let Some(s) = app.doc.find(id).cloned() else { return };
    let to_screen = |p: P2| xf.to_screen(s.to_world(p));
    let to_local = |p: P2| s.to_local(p);

    // a drag starts where the button went down (egui reports it once the pointer has moved a little)
    if resp.drag_started_by(egui::PointerButton::Primary)
        && app.node_edit.mode == NodeMode::Select
        && let Some(pos) = ctx.input(|i| i.pointer.press_origin()).or(resp.interact_pointer_pos())
    {
        let g = hit(&paths, &to_screen, app.node_edit.picked, pos, world_at(pos), tol, &to_local);
        if let Some(g) = g {
            app.checkpoint_now();
            app.node_edit.grab = Some(g);
            app.node_edit.dragging = true;
            if let Grab::Node(pi, ni) = g {
                app.node_edit.picked = Some((pi, ni));
            }
        }
    }
    if app.node_edit.dragging
        && resp.dragged_by(egui::PointerButton::Primary)
        && let (Some(g), Some(pos)) = (app.node_edit.grab, resp.interact_pointer_pos())
    {
        let l = to_local(world_at(pos));
        let mut paths = paths.clone();
        match g {
            Grab::Node(pi, ni) => {
                let n = &mut paths[pi].nodes[ni];
                let (dx, dy) = (l[0] - n.p[0], l[1] - n.p[1]);
                n.p = l;
                // the handles go with the node
                n.h_in = n.h_in.map(|h| [h[0] + dx, h[1] + dy]);
                n.h_out = n.h_out.map(|h| [h[0] + dx, h[1] + dy]);
            }
            Grab::HandleIn(pi, ni) => move_handle(&mut paths[pi].nodes[ni], false, l),
            Grab::HandleOut(pi, ni) => move_handle(&mut paths[pi].nodes[ni], true, l),
            Grab::Segment(pi, i, t) => {
                // bend the line so the spot grabbed at t passes through the pointer
                line_to_curve(&mut paths[pi], i);
                let (p0, c1, c2, p3, _) = paths[pi].segment(i);
                let q = cubic(p0, c1, c2, p3, t);
                let d = [l[0] - q[0], l[1] - q[1]];
                let u = 1.0 - t;
                let (w1, w2) = (3.0 * u * u * t, 3.0 * u * t * t);
                let den = (w1 * w1 + w2 * w2).max(1e-9);
                let (k1, k2) = (w1 / den, w2 / den);
                let n = paths[pi].nodes.len();
                let j = (i + 1) % n;
                paths[pi].nodes[i].h_out = Some([c1[0] + d[0] * k1, c1[1] + d[1] * k1]);
                paths[pi].nodes[j].h_in = Some([c2[0] + d[0] * k2, c2[1] + d[1] * k2]);
                paths[pi].nodes[i].smooth = false;
                paths[pi].nodes[j].smooth = false;
            }
        }
        app.set_node_curves(id, paths);
    }
    if resp.drag_stopped_by(egui::PointerButton::Primary) {
        app.node_edit.dragging = false;
        app.node_edit.grab = None;
    }
    if resp.double_clicked() && app.node_edit.mode == NodeMode::Select {
        // a new node where the outline was double-clicked
        if let Some(p) = resp.interact_pointer_pos().map(world_at) {
            app.node_action(NodeMode::Insert, p, xf, tol);
        }
    } else if resp.clicked()
        && let Some(pos) = resp.interact_pointer_pos()
    {
        let w = world_at(pos);
        if app.node_edit.mode != NodeMode::Select {
            app.node_action(app.node_edit.mode, w, xf, tol);
        } else {
            match hit(&paths, &to_screen, app.node_edit.picked, pos, w, tol, &to_local) {
                Some(Grab::Node(pi, ni)) => app.node_edit.picked = Some((pi, ni)),
                Some(_) => {}
                None => pick_shape(app, w, tol),
            }
        }
    }

    app.status = tr("Modifica nodi: trascina nodi, maniglie o linee · tasti S L C D I M B A (vedi la barra a sinistra)").into();
}

/// The edited shape's nodes and the picked node's handles, drawn over the shapes.
pub fn draw_nodes(app: &RayEtch, painter: &egui::Painter, xf: &Xf) {
    let Some((id, paths)) = app.node_curves() else { return };
    let Some(s) = app.doc.find(id) else { return };
    let to_screen = |p: P2| xf.to_screen(s.to_world(p));
    let accent = Color32::from_rgb(255, 140, 40);
    let handle_col = Color32::from_rgb(60, 160, 255);
    if let Some((pi, ni)) = app.node_edit.picked
        && let Some(p) = paths.get(pi)
        && let Some(n) = p.nodes.get(ni)
    {
        let mut show = vec![(n.p, n.h_in), (n.p, n.h_out)];
        // the neighbours' handles on the curves next to it
        let len = p.nodes.len();
        if ni > 0 || p.closed {
            let a = p.nodes[(ni + len - 1) % len];
            show.push((a.p, a.h_out));
        }
        if ni + 1 < len || p.closed {
            let b = p.nodes[(ni + 1) % len];
            show.push((b.p, b.h_in));
        }
        for (at, h) in show {
            if let Some(h) = h {
                painter.line_segment([to_screen(at), to_screen(h)], Stroke::new(1.0, handle_col));
                painter.circle_filled(to_screen(h), 3.5, handle_col);
            }
        }
    }
    for (pi, p) in paths.iter().enumerate() {
        for (ni, n) in p.nodes.iter().enumerate() {
            let c = to_screen(n.p);
            let r = egui::Rect::from_center_size(c, egui::vec2(7.0, 7.0));
            let picked = app.node_edit.picked == Some((pi, ni));
            if n.smooth {
                if picked {
                    painter.circle_filled(c, 4.0, accent);
                } else {
                    painter.circle_filled(c, 4.0, Color32::WHITE);
                    painter.circle_stroke(c, 4.0, Stroke::new(1.0, accent));
                }
            } else if picked {
                painter.rect_filled(r, 0.0, accent);
            } else {
                painter.rect_filled(r, 0.0, Color32::WHITE);
                painter.rect_stroke(r, 0.0, Stroke::new(1.0, accent), egui::StrokeKind::Middle);
            }
        }
    }
}

fn pick_shape(app: &mut RayEtch, p: P2, tol: f64) {
    let hit = crate::canvas::hit_test(app, p, tol).filter(|id| app.doc.shapes.iter().any(|s| s.id == *id && !matches!(s.geom, Geometry::Image { .. })));
    app.node_edit.shape = hit;
    app.node_edit.picked = None;
    app.node_edit.dragging = false;
    app.selection = hit.into_iter().collect();
}

/// M: a node in the middle of the line or curve under the pointer (picture 23).
fn midpoint_node(app: &mut RayEtch, world: P2, xf: &Xf, tol: f64) {
    let Some((id, mut paths)) = app.node_curves() else { return };
    let Some(s) = app.doc.find(id).cloned() else { return };
    let to_screen = |p: P2| xf.to_screen(s.to_world(p));
    let to_local = |p: P2| s.to_local(p);
    if let Some(Grab::Segment(pi, i, _)) = hit(&paths, &to_screen, None, xf.to_screen(world), world, tol, &to_local) {
        app.checkpoint_now();
        let ni = paths[pi].split(i, 0.5);
        app.set_node_curves(id, paths);
        app.node_edit.picked = Some((pi, ni));
    }
}

/// The node toolbar beside the tools while Modifica nodi is on (pictures 24-32).
pub fn node_toolbar(app: &mut RayEtch, ui: &mut egui::Ui) {
    if app.tool != Tool::Nodes {
        return;
    }
    // it floats over the drawing beside the tool bar: the drawing stays where it is
    let at = app.tools_rect.map(|r| egui::pos2(r.right() + 4.0, r.top() + 8.0)).unwrap_or(egui::pos2(6.0, 120.0));
    let pal = crate::theme::p();
    egui::Area::new(egui::Id::unique("node_tools")).order(egui::Order::Middle).fixed_pos(at).show(ui.ctx(), |ui| {
        egui::Frame::new()
            .fill(pal.bg)
            .stroke(Stroke::new(1.0, pal.line))
            .corner_radius(6)
            .shadow(egui::epaint::Shadow { offset: [0, 2], blur: 8, spread: 0, color: Color32::from_black_alpha(60) })
            .inner_margin(egui::Margin::symmetric(4, 6))
            .show(ui, |ui| {
        ui.vertical_centered(|ui| {
            ui.spacing_mut().item_spacing.y = 3.0;
            for m in NodeMode::ALL {
                let (rect, resp) = ui.allocate_exact_size(egui::vec2(34.0, 32.0), egui::Sense::click());
                let active = app.node_edit.mode == m;
                let p = ui.painter();
                if active {
                    p.rect_filled(rect, 6.0, Color32::from_rgb(120, 52, 18));
                    p.rect_stroke(rect, 6.0, Stroke::new(1.0, crate::theme::ACCENT), egui::StrokeKind::Inside);
                } else if resp.hovered() {
                    p.rect_filled(rect, 5.0, crate::theme::p().btn_hover);
                }
                let col = if active { Color32::WHITE } else { crate::theme::p().icon };
                paint_mode_icon(p, rect.center() - egui::vec2(1.5, 1.5), m, col);
                // the key that does the same, small in the corner
                if let Some(k) = m.key() {
                    let dim = if active { Color32::from_white_alpha(200) } else { crate::theme::p().text_dim };
                    p.text(rect.right_bottom() - egui::vec2(3.0, 1.0), egui::Align2::RIGHT_BOTTOM, k, egui::FontId::proportional(8.5), dim);
                }
                if resp.on_hover_text(m.tip()).clicked() {
                    app.node_edit.mode = m;
                }
                // groups: pick / nodes / node kind / line kind / align
                if matches!(m, NodeMode::Select | NodeMode::DeleteLine | NodeMode::Break | NodeMode::CurveToLine) {
                    ui.add_space(2.0);
                    let (r, _) = ui.allocate_exact_size(egui::vec2(24.0, 1.0), egui::Sense::hover());
                    ui.painter().rect_filled(r, 0.0, crate::theme::p().line);
                    ui.add_space(2.0);
                }
            }
        });
            });
    });
}

fn paint_mode_icon(p: &egui::Painter, c: Pos2, m: NodeMode, col: Color32) {
    let red = Color32::from_rgb(220, 50, 40);
    let o = |x: f32, y: f32| c + egui::vec2(x, y);
    let st = Stroke::new(1.6, col);
    // a short S curve like the original's icons
    let curve = |p: &egui::Painter| {
        let pts: Vec<Pos2> = (0..=12)
            .map(|k| {
                let t = k as f32 / 12.0;
                o(-5.0 + 6.0 * (t * std::f32::consts::PI).sin() * 0.6, -9.0 + 18.0 * t)
            })
            .collect();
        p.add(egui::Shape::line(pts, st));
    };
    match m {
        NodeMode::Select => {
            let pts = vec![o(-5.0, -9.0), o(-5.0, 7.0), o(-1.0, 3.0), o(2.0, 9.0), o(4.0, 8.0), o(1.0, 2.0), o(6.0, 2.0)];
            p.add(egui::Shape::closed_line(pts, st));
        }
        NodeMode::Insert | NodeMode::DeleteNode => {
            curve(p);
            p.circle_filled(o(-1.5, 0.0), 2.5, red);
            let sign = if m == NodeMode::Insert { "+" } else { "−" };
            p.text(o(6.0, -5.0), egui::Align2::CENTER_CENTER, sign, egui::FontId::proportional(13.0), if m == NodeMode::Insert { Color32::from_rgb(60, 190, 80) } else { red });
        }
        NodeMode::DeleteLine => {
            curve(p);
            p.line_segment([o(-4.0, -3.0), o(3.0, 4.0)], Stroke::new(2.0, red));
            p.line_segment([o(-4.0, 4.0), o(3.0, -3.0)], Stroke::new(2.0, red));
        }
        NodeMode::Smooth => {
            let pts: Vec<Pos2> = (0..=12).map(|k| {
                let t = k as f32 / 12.0;
                o(-8.0 + 16.0 * t, 6.0 - 12.0 * (t * std::f32::consts::PI * 0.5).sin())
            }).collect();
            p.add(egui::Shape::line(pts, st));
        }
        NodeMode::Corner => {
            p.add(egui::Shape::line(vec![o(-8.0, -6.0), o(3.0, 2.0), o(5.0, 9.0)], st));
            p.circle_filled(o(3.0, 2.0), 2.5, red);
        }
        NodeMode::Break => {
            curve(p);
            p.add(egui::Shape::line(vec![o(0.0, -9.0), o(5.0, 0.0), o(0.0, 9.0)], st));
            p.circle_filled(o(1.5, 0.0), 2.5, red);
        }
        NodeMode::LineToCurve => {
            let pts: Vec<Pos2> = (0..=12).map(|k| {
                let t = k as f32 / 12.0;
                o(-6.0 + 12.0 * t, 8.0 - 16.0 * t + 5.0 * (t * std::f32::consts::PI).sin())
            }).collect();
            p.add(egui::Shape::line(pts, st));
            p.line_segment([o(-6.0, 8.0), o(6.0, -8.0)], Stroke::new(1.0, col.gamma_multiply(0.6)));
        }
        NodeMode::CurveToLine => {
            p.line_segment([o(-6.0, 8.0), o(6.0, -8.0)], st);
            let pts: Vec<Pos2> = (0..=12).map(|k| {
                let t = k as f32 / 12.0;
                o(-6.0 + 12.0 * t, 8.0 - 16.0 * t + 5.0 * (t * std::f32::consts::PI).sin())
            }).collect();
            p.add(egui::Shape::line(pts, Stroke::new(1.0, col.gamma_multiply(0.6))));
        }
        NodeMode::Align => {
            p.rect_stroke(egui::Rect::from_center_size(o(0.0, 1.0), egui::vec2(13.0, 13.0)), 0.0, st, egui::StrokeKind::Middle);
            p.line_segment([o(-8.0, -7.0), o(8.0, -5.0)], Stroke::new(1.0, col));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// An ellipse as four curves stays on the ellipse; splitting keeps the shape; smoothing a
    /// corner gives it opposite handles; a line bent into a curve still starts and ends in place.
    #[test]
    fn curves_split_smooth_and_flatten() {
        let e = curves_of(&Geometry::Ellipse { rx: 20.0, ry: 10.0 });
        let f = e[0].flatten();
        for q in &f.pts {
            let r = (q[0] / 20.0).powi(2) + (q[1] / 10.0).powi(2);
            assert!((r - 1.0).abs() < 0.002, "{q:?} off the ellipse ({r})");
        }
        let mut p = e[0].clone();
        let before = p.flatten();
        let ni = p.split(0, 0.5);
        assert_eq!(ni, 1);
        let after = p.flatten();
        let n = before.pts.len();
        let far = after
            .pts
            .iter()
            .map(|q| (0..n).map(|i| crate::model::dist_seg(*q, before.pts[i], before.pts[(i + 1) % n])).fold(f64::INFINITY, f64::min))
            .fold(0.0, f64::max);
        assert!(far < 0.05, "split moved the outline by {far}");
        let mut sq = curves_of(&Geometry::Rect { w: 10.0, h: 10.0, radius: 0.0 })[0].clone();
        smooth_node(&mut sq, 0);
        let n = sq.nodes[0];
        let (a, b) = (n.h_in.unwrap(), n.h_out.unwrap());
        let cross = (a[0] - n.p[0]) * (b[1] - n.p[1]) - (a[1] - n.p[1]) * (b[0] - n.p[0]);
        assert!(cross.abs() < 1e-9 && n.smooth, "handles on one line");
        // a node inserted on a straight side lands exactly where clicked
        let mut r = curves_of(&Geometry::Rect { w: 100.0, h: 40.0, radius: 0.0 })[0].clone();
        let (t, q, _) = r.nearest_on(0, [-30.0, -20.5]);
        let ni = r.split(0, t);
        assert!(dist(r.nodes[ni].p, [-30.0, -20.0]) < 1e-9 && dist(q, [-30.0, -20.0]) < 1e-9, "{:?}", r.nodes[ni].p);
        line_to_curve(&mut sq, 1);
        let (p0, _, _, p3, curved) = sq.segment(1);
        assert!(curved && p0 == sq.nodes[1].p && p3 == sq.nodes[2].p);
    }
}
