//! The Strumenti menu (reference picture 28): drawing tools with the Disegna forma submenu,
//! node editing, weld and the boolean operations, cut shapes, the image tools, text on a path,
//! crop image, resize slots, 4- and 16-point warp and the tangent circle.

use crate::app::{RayEtch, Tool};
use crate::canvas::Xf;
use crate::combine::{CombineOp, combine};
use crate::filemenu::FileRow;
use crate::i18n::{tr, trf};
use crate::model::{BBox, Geometry, P2, Polyline, Shape, dist_seg, point_in_rings};
use eframe::egui::{self, Color32, Pos2, Stroke};

/// Node handles: grab distance in screen pixels (estimated).
const NODE_GRAB_PX: f32 = 7.0;
/// Warp: outlines are cut into pieces no longer than this before bending, mm (estimated).
const WARP_STEP_MM: f64 = 0.5;

/// Node editing: the shape and the node picked / being dragged.
#[derive(Clone, Debug, Default)]
pub struct NodeEdit {
    pub shape: Option<u64>,
    pub picked: Option<(usize, usize)>,
    pub dragging: bool,
    /// the node toolbar's mode (curves.rs)
    pub mode: crate::curves::NodeMode,
    /// what a drag moves
    pub grab: Option<crate::curves::Grab>,
}

/// A warp in progress: the shapes as they were (world outlines), their box, and the control
/// points (n × n, row by row from the bottom left).
#[derive(Clone, Debug)]
pub struct Warp {
    pub n: usize,
    pub bbox: BBox,
    pub orig: Vec<(u64, Vec<Polyline>)>,
    pub ctrl: Vec<P2>,
    pub drag: Option<usize>,
}

/// The tangent circle tool: the lines picked so far (two points each).
#[derive(Clone, Debug, Default)]
pub struct Tangent {
    pub lines: Vec<(P2, P2)>,
}

/// "Ridimensiona le fessure" (reference picture 60): the old and the new material thickness, the
/// tolerance, and what is set to the new thickness.
#[derive(Clone, Debug)]
pub struct SlotDialog {
    pub old: f64,
    pub new: f64,
    pub tol: f64,
    pub adjust: SlotAdjust,
}

impl Default for SlotDialog {
    fn default() -> Self {
        SlotDialog { old: 3.0, new: 3.2, tol: 0.1, adjust: SlotAdjust::Width }
    }
}

/// "Regola:" in the window (picture 60): what of a joint follows the material's thickness.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum SlotAdjust {
    /// "Profondità della fessura": notches as deep as the old material get the new depth
    Depth,
    /// "Larghezza della fessura": notches and slots as wide as the old material get the new width
    Width,
    /// "Altezza linguetta": tabs (fingers) as tall as the old material get the new height
    TabHeight,
}

/// The Strumenti menu, in the original's order and words.
pub fn rows(app_tool: Tool, has_sel: bool, image_sel: bool) -> Vec<FileRow> {
    use FileRow::*;
    let mac = cfg!(target_os = "macos");
    let (cmd, alt, alt_shift) = if mac { ("⌘", "⌥", "⌥⇧") } else { ("Ctrl+", "Alt+", "Alt+Maiusc+") };
    let k = |a: &str, b: &str| -> &'static str { Box::leak(format!("{a}{b}").into_boxed_str()) };
    let it = |id: &str, label: &str, keys: &'static str, on: bool| Item(id.into(), label.into(), crate::hotkeys::label(id, keys), on);
    let shapes: Vec<FileRow> = crate::app::SHAPE_TOOLS
        .iter()
        .map(|t| {
            let check = if *t == app_tool { "✓ " } else { "    " };
            let keys = match t {
                Tool::Rect => crate::hotkeys::label("tool_rect", k(cmd, "R")),
                Tool::Ellipse => crate::hotkeys::label("tool_ellipse", k(cmd, "E")),
                _ => "",
            };
            it(&crate::panels::tool_menu_id(*t), &format!("{check}{}", crate::panels::tool_it(*t)), keys, true)
        })
        .collect();
    vec![
        it(&crate::panels::tool_menu_id(Tool::Select), tr("Seleziona"), "", true),
        it(&crate::panels::tool_menu_id(Tool::Line), tr("Disegna linee"), crate::hotkeys::label("tool_line", k(cmd, "L")), true),
        Sub(tr("Disegna forma").into(), shapes),
        it("tool_nodes", tr("Modifica nodi"), k(cmd, "<"), true),
        it(&crate::panels::tool_menu_id(Tool::Trim), tr("Regola forme"), crate::hotkeys::label("tool_trim", k(cmd, "K")), true),
        it(&crate::panels::tool_menu_id(Tool::Tabs), tr("Aggiungi linguette"), crate::hotkeys::label("tool_tabs", k(cmd, "⇥")), true),
        it(&crate::panels::tool_menu_id(Tool::Text), tr("Modifica testo"), crate::hotkeys::label("tool_text", k(cmd, "T")), true),
        it(&crate::panels::tool_menu_id(Tool::Measure), tr("Misura"), k(alt, "M"), true),
        it(&crate::panels::tool_menu_id(Tool::Barcode), tr("Crea codice a barre"), "", true),
        it("offset", tr("Forme offset"), k(alt, "O"), has_sel),
        it("weld", tr("Salda forme"), k(cmd, "W"), has_sel),
        it("bool_union", tr("Unione booleana"), k(alt, "+"), has_sel),
        it("bool_subtract", tr("Funzione Booleana Sottrazione"), k(alt, "−"), has_sel),
        it("bool_intersect", tr("Intersezione booleana"), k(alt_shift, "8"), has_sel),
        it("combine_assist", tr("Assistente booleano"), k(cmd, "B"), has_sel),
        Sep,
        it("cut_shapes", tr("Forme di taglio"), k(alt_shift, "C"), has_sel),
        it("img_adjust", tr("Regola Immagine"), k(alt, "I"), image_sel),
        it("img_trace", tr("Traccia immagine"), k(alt, "T"), image_sel),
        it("trace_files", tr("Traccia immagine multi-file  (Labs)"), "", true),
        it("text_on_path", tr("Applica tracciato al testo"), "", has_sel),
        it("img_mask", tr("Applica maschera all'immagine"), "", image_sel),
        it("img_crop", tr("Ritaglia immagine"), "", image_sel),
        it("resize_slots", tr("Ridimensiona le fessure nella selezione"), "", has_sel),
        it("warp4", tr("Selezione distorsione (4 punti)"), "", has_sel),
        it("warp16", tr("Selezione deformazione (16 punti)"), "", has_sel),
        it("tangent_circle", tr("Genera cerchio tangente"), "", true),
    ]
}

/// Cut each outline into pieces no longer than `step`, so bending keeps it smooth.
pub fn densify(pl: &Polyline, step: f64) -> Polyline {
    let n = pl.pts.len();
    if n < 2 {
        return pl.clone();
    }
    let segs = if pl.closed { n } else { n - 1 };
    let mut pts = Vec::new();
    for i in 0..segs {
        let (a, b) = (pl.pts[i], pl.pts[(i + 1) % n]);
        let k = ((a[0] - b[0]).hypot(a[1] - b[1]) / step).ceil().max(1.0) as usize;
        for j in 0..k {
            let t = j as f64 / k as f64;
            pts.push([a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t]);
        }
    }
    if !pl.closed {
        pts.push(pl.pts[n - 1]);
    }
    Polyline { pts, closed: pl.closed }
}

fn bernstein(n: usize, i: usize, t: f64) -> f64 {
    let c = (0..i).fold(1.0, |acc, k| acc * (n - k) as f64 / (k + 1) as f64);
    c * t.powi(i as i32) * (1.0 - t).powi((n - i) as i32)
}

/// Where the warp sends `p`: a Bézier patch over the box (2 × 2 points: bilinear; 4 × 4: bicubic).
fn warp_point(w: &Warp, p: P2) -> P2 {
    let (u, v) = ((p[0] - w.bbox.min[0]) / w.bbox.w().max(1e-9), (p[1] - w.bbox.min[1]) / w.bbox.h().max(1e-9));
    let d = w.n - 1;
    let mut out = [0.0, 0.0];
    for j in 0..w.n {
        let bv = bernstein(d, j, v);
        for i in 0..w.n {
            let b = bernstein(d, i, u) * bv;
            let c = w.ctrl[j * w.n + i];
            out[0] += b * c[0];
            out[1] += b * c[1];
        }
    }
    out
}

pub fn world_path_shape(s: &mut Shape, paths: Vec<Polyline>) {
    s.geom = Geometry::Path { subpaths: paths };
    s.tx = 0.0;
    s.ty = 0.0;
    s.sx = 1.0;
    s.sy = 1.0;
    s.rot = 0.0;
    s.tabs.clear();
    s.barcode = None;
}

fn closest_on_line(a: P2, b: P2, p: P2) -> P2 {
    let d = [b[0] - a[0], b[1] - a[1]];
    let l2 = d[0] * d[0] + d[1] * d[1];
    let t = if l2 > 0.0 { ((p[0] - a[0]) * d[0] + (p[1] - a[1]) * d[1]) / l2 } else { 0.0 };
    [a[0] + d[0] * t, a[1] + d[1] * t]
}

/// Distance from `p` to the infinite line through a and b.
fn line_dist(a: P2, b: P2, p: P2) -> f64 {
    let q = closest_on_line(a, b, p);
    (p[0] - q[0]).hypot(p[1] - q[1])
}

/// The circle tangent to two lines whose centre is nearest the pointer: on the bisector of the
/// angle the pointer is in, at the pointer's projection onto it. (centre, radius)
fn tangent_circle(l1: (P2, P2), l2: (P2, P2), p: P2) -> Option<(P2, f64)> {
    let (a, b) = l1;
    let (c, d) = l2;
    let r = [b[0] - a[0], b[1] - a[1]];
    let s = [d[0] - c[0], d[1] - c[1]];
    let den = r[0] * s[1] - r[1] * s[0];
    if den.abs() < 1e-9 {
        // parallel lines: the circle between them, centred across from the pointer
        let w = line_dist(a, b, c);
        let m = closest_on_line(a, b, p);
        let n = closest_on_line(c, d, p);
        let centre = [(m[0] + n[0]) / 2.0, (m[1] + n[1]) / 2.0];
        return (w > 1e-6).then_some((centre, w / 2.0));
    }
    let t = ((c[0] - a[0]) * s[1] - (c[1] - a[1]) * s[0]) / den;
    let x = [a[0] + r[0] * t, a[1] + r[1] * t];
    let unit = |v: [f64; 2]| {
        let l = v[0].hypot(v[1]);
        [v[0] / l, v[1] / l]
    };
    let (u1, u2) = (unit(r), unit(s));
    let q = [p[0] - x[0], p[1] - x[1]];
    // pick each line's direction pointing to the pointer's side, the bisector between them
    let s1 = if q[0] * u1[0] + q[1] * u1[1] >= 0.0 { 1.0 } else { -1.0 };
    let s2 = if q[0] * u2[0] + q[1] * u2[1] >= 0.0 { 1.0 } else { -1.0 };
    let bis = unit([u1[0] * s1 + u2[0] * s2, u1[1] * s1 + u2[1] * s2]);
    let k = (q[0] * bis[0] + q[1] * bis[1]).max(0.0);
    let centre = [x[0] + bis[0] * k, x[1] + bis[1] * k];
    let rad = line_dist(a, b, centre);
    (rad > 1e-6).then_some((centre, rad))
}

impl RayEtch {
    fn sel_items_paths(&self) -> Vec<(Vec<u64>, Vec<Polyline>)> {
        self.selection_items()
            .into_iter()
            .map(|ids| {
                let paths = self.doc.shapes.iter().filter(|s| ids.contains(&s.id)).flat_map(|s| s.world_paths()).collect();
                (ids, paths)
            })
            .collect()
    }

    /// "Salda forme" (⌘W): every selected shape merged into one outline (union of all).
    pub fn weld(&mut self) {
        let items = self.sel_items_paths();
        if items.is_empty() {
            return;
        }
        let mut acc: Vec<Polyline> = Vec::new();
        for (_, paths) in &items {
            // each shape's own holes count (even-odd), then everything is joined
            let own: Vec<Polyline> = combine(paths, &[], CombineOp::Union).into_iter().flatten().collect();
            acc = combine(&acc, &own, CombineOp::Union).into_iter().flatten().collect();
        }
        if acc.is_empty() {
            self.status = tr("Niente da saldare: servono forme chiuse.").into();
            return;
        }
        let layer = self.doc.shapes.iter().find(|s| self.selection.contains(&s.id)).map(|s| s.layer).unwrap_or(self.current_layer);
        self.checkpoint_now();
        let sel = self.selection.clone();
        self.doc.shapes.retain(|s| !sel.contains(&s.id));
        let id = self.doc.add_shape(Shape::new(0, Geometry::Path { subpaths: acc }, layer, 0.0, 0.0));
        self.selection = vec![id];
        self.dirty = true;
        self.status = tr("Forme saldate").into();
    }

    /// "Forme di taglio" (⌥⇧C): the last selected closed shape cuts the others into the parts
    /// inside and outside it; the cutting shape goes.
    pub fn cut_shapes(&mut self) {
        let items = self.sel_items_paths();
        if items.len() < 2 {
            self.status = tr("Seleziona le forme da tagliare e, per ultima, la forma che taglia.").into();
            return;
        }
        let (cutter_ids, cutter) = items.last().cloned().unwrap();
        self.checkpoint_now();
        let mut ids = Vec::new();
        for (oids, paths) in &items[..items.len() - 1] {
            let layer = self.doc.shapes.iter().find(|s| oids.contains(&s.id)).map(|s| s.layer).unwrap_or(self.current_layer);
            let mut parts = combine(paths, &cutter, CombineOp::Intersect);
            parts.extend(combine(paths, &cutter, CombineOp::Subtract));
            if parts.is_empty() {
                continue;
            }
            self.doc.shapes.retain(|s| !oids.contains(&s.id));
            for p in parts {
                ids.push(self.doc.add_shape(Shape::new(0, Geometry::Path { subpaths: p }, layer, 0.0, 0.0)));
            }
        }
        self.doc.shapes.retain(|s| !cutter_ids.contains(&s.id));
        self.selection = ids;
        self.dirty = true;
        self.status = trf("Forme tagliate: {} parti", &[&self.selection.len()]);
    }

    /// "Applica tracciato al testo": a selected text's letters set along a selected outline,
    /// each turned to follow it, starting at the outline's first point.
    pub fn text_on_path(&mut self) {
        let sel = self.selected_shapes();
        let Some(t) = sel.iter().find(|s| matches!(s.geom, Geometry::Text { .. })) else {
            self.status = tr("Seleziona un testo e il tracciato da seguire.").into();
            return;
        };
        let Some(path_shape) = sel.iter().find(|s| s.id != t.id && !matches!(s.geom, Geometry::Text { .. } | Geometry::Image { .. })) else {
            self.status = tr("Seleziona anche il tracciato da seguire.").into();
            return;
        };
        let path_id = path_shape.id;
        let Some(path) = path_shape.world_paths().into_iter().next() else {
            self.status = tr("Seleziona anche il tracciato da seguire.").into();
            return;
        };
        // the text stays a text (editable, its options kept) and follows a copy of the path; the
        // path itself stays where it is, as in the original
        let mut t = (*t).clone();
        if let Geometry::Text { size, style, .. } = &mut t.geom {
            *size *= t.sy.abs().max(1e-6);
            style.path = Some(path);
            style.path_offset = 0.0;
            style.path_id = Some(path_id);
        }
        t.tx = 0.0;
        t.ty = 0.0;
        t.sx = 1.0;
        t.sy = 1.0;
        t.rot = 0.0;
        t.geom.rebuild_text();
        if t.geom.local_paths().is_empty() {
            self.status = tr("Il tracciato è troppo corto per il testo.").into();
            return;
        }
        self.checkpoint_now();
        let tid = t.id;
        // text and path become one object: grouped, so they are picked, moved and turned together
        let g = self.doc.alloc_id();
        let mut t = t;
        t.groups.push(g);
        if let Some(s) = self.doc.find_mut(tid) {
            *s = t;
        }
        if let Some(p) = self.doc.find_mut(path_id) {
            p.groups.push(g);
        }
        self.selection = vec![tid, path_id];
        self.dirty = true;
        self.status = tr("Testo applicato al tracciato: testo e tracciato ora sono uniti (Offset nella barra del testo lo fa scorrere)").into();
    }

    /// Texts on a path follow the shape their path came from: when that shape is edited on its
    /// own (its nodes, its size), the text is set along it again. The path is kept in the text's
    /// own coordinates, so moving or turning the two together changes nothing. A path shape that
    /// is gone leaves the text on its last path.
    pub fn sync_path_texts(&mut self) {
        let mut updates: Vec<(u64, Polyline)> = Vec::new();
        let mut lost: Vec<u64> = Vec::new();
        for t in &self.doc.shapes {
            let Geometry::Text { style, .. } = &t.geom else { continue };
            let Some(pid) = style.path_id else { continue };
            let Some(p) = self.doc.find(pid) else {
                lost.push(t.id);
                continue;
            };
            let Some(world) = p.world_paths().into_iter().next() else { continue };
            let local = Polyline { pts: world.pts.iter().map(|q| t.to_local(*q)).collect(), closed: world.closed };
            let same = style.path.as_ref().is_some_and(|old| old.closed == local.closed && old.pts.len() == local.pts.len() && old.pts.iter().zip(&local.pts).all(|(a, b)| (a[0] - b[0]).abs() < 1e-6 && (a[1] - b[1]).abs() < 1e-6));
            if !same {
                updates.push((t.id, local));
            }
        }
        for id in lost {
            if let Some(Geometry::Text { style, .. }) = self.doc.find_mut(id).map(|s| &mut s.geom) {
                style.path_id = None;
            }
        }
        for (id, path) in updates {
            if let Some(s) = self.doc.find_mut(id) {
                if let Geometry::Text { style, .. } = &mut s.geom {
                    style.path = Some(path);
                }
                s.geom.rebuild_text();
            }
        }
    }

    /// "Ritaglia immagine": a picture cut to the selected closed shape's box, white outside it.
    pub fn crop_image(&mut self) {
        let sel = self.selected_shapes();
        let Some(img) = sel.iter().find(|s| matches!(s.geom, Geometry::Image { .. })).cloned() else { return };
        let rings: Vec<Polyline> = sel.iter().filter(|s| !matches!(s.geom, Geometry::Image { .. })).flat_map(|s| s.world_paths()).filter(|p| p.closed).collect();
        if rings.is_empty() || img.rot.abs() > 1e-9 {
            self.status = tr("Seleziona l'immagine (non ruotata) e una forma chiusa con cui ritagliarla.").into();
            return;
        }
        let Geometry::Image { w, h, px_w, px_h, gray } = &img.geom else { return };
        let mut b = BBox::empty();
        for r in &rings {
            for p in &r.pts {
                b.add(*p);
            }
        }
        // the box in the picture's pixels
        let to_px = |p: P2| {
            let l = img.to_local(p);
            ((l[0] / w + 0.5) * *px_w as f64, (0.5 - l[1] / h) * *px_h as f64)
        };
        let (a, c) = (to_px([b.min[0], b.max[1]]), to_px([b.max[0], b.min[1]]));
        let (x0, x1) = (a.0.min(c.0).floor().max(0.0) as usize, (a.0.max(c.0).ceil() as usize).min(*px_w as usize));
        let (y0, y1) = (a.1.min(c.1).floor().max(0.0) as usize, (a.1.max(c.1).ceil() as usize).min(*px_h as usize));
        if x1 <= x0 || y1 <= y0 {
            self.status = tr("La forma non copre l'immagine.").into();
            return;
        }
        let (nw, nh) = (x1 - x0, y1 - y0);
        let (kx, ky) = (*w / *px_w as f64, *h / *px_h as f64);
        let mut ng = Vec::with_capacity(nw * nh);
        let mut na = Vec::with_capacity(nw * nh);
        let old_alpha = img.image_alpha();
        for r in y0..y1 {
            for c in x0..x1 {
                let l = [-*w / 2.0 + (c as f64 + 0.5) * kx, *h / 2.0 - (r as f64 + 0.5) * ky];
                let i = r * *px_w as usize + c;
                let inside = point_in_rings(img.to_world(l), &rings);
                ng.push(if inside { gray[i] } else { 255 });
                // outside the shape the picture is clear (empty), not white
                na.push(if inside { old_alpha.map_or(255, |a| a[i]) } else { 0 });
            }
        }
        // the new picture's centre, in world mm
        let lc = [-*w / 2.0 + (x0 + x1) as f64 / 2.0 * kx, *h / 2.0 - (y0 + y1) as f64 / 2.0 * ky];
        let wc = img.to_world(lc);
        self.checkpoint_now();
        if let Some(s) = self.doc.shapes.iter_mut().find(|s| s.id == img.id) {
            s.geom = Geometry::Image { w: nw as f64 * kx, h: nh as f64 * ky, px_w: nw as u32, px_h: nh as u32, gray: ng };
            s.alpha = Some(na);
            s.tx = wc[0];
            s.ty = wc[1];
        }
        self.textures.remove(&img.id);
        self.texture_keys.remove(&img.id);
        self.selection = vec![img.id];
        self.dirty = true;
        self.status = tr("Immagine ritagliata").into();
    }

    /// "Ridimensiona le fessure": the joints of the selection that match the old material's
    /// thickness take the new one (slot_edit).
    pub fn resize_slots(&mut self, d: &SlotDialog) -> usize {
        self.checkpoint_now();
        let sel = self.selection.clone();
        let mut n = 0;
        for s in self.doc.shapes.iter_mut().filter(|s| sel.contains(&s.id) && slot_unsupported(s).is_none()) {
            let mut paths = slot_paths(s);
            let mut changed = false;
            for k in 0..paths.len() {
                if let Some(e) = slot_edit(&paths, k, d) {
                    paths[k].pts = e.pts;
                    changed = true;
                    n += e.count;
                }
            }
            if changed {
                world_path_shape(s, paths);
            }
        }
        if n == 0 {
            self.undo.pop();
        }
        self.dirty |= n > 0;
        self.status = trf("Fessure ridimensionate: {}", &[&n]);
        n
    }

    /// "Traccia immagine multi-file (Labs)": several pictures chosen at once, each traced and
    /// added side by side (threshold 128, specks under 4 pixels left out: estimated).
    pub fn trace_files(&mut self) {
        let Some(files) = rfd::FileDialog::new().add_filter(tr("Immagini"), crate::formats::IMAGE_EXTS).pick_files() else { return };
        let mut x = 10.0;
        let mut done = 0;
        for f in files {
            let Ok(mut img) = crate::import::import_image(&f) else { continue };
            let b = img.bbox();
            img.tx = x + b.w() / 2.0;
            img.ty = 10.0 + b.h() / 2.0;
            img.layer = self.current_layer;
            let id = self.doc.add_shape(img);
            let n = self.trace_image(id, 128, 4);
            self.doc.shapes.retain(|s| s.id != id);
            if n > 0 {
                done += 1;
            }
            x += b.w() + 5.0;
        }
        self.status = trf("Immagini tracciate: {}", &[&done]);
    }

    /// Start a 4- or 16-point warp on the selection.
    pub fn start_warp(&mut self, n: usize) {
        let shapes: Vec<Shape> = self.selected_shapes().into_iter().filter(|s| !matches!(s.geom, Geometry::Image { .. })).collect();
        let mut b = BBox::empty();
        for s in &shapes {
            b.union(&s.bbox());
        }
        if shapes.is_empty() || !b.is_valid() || b.w() < 1e-6 || b.h() < 1e-6 {
            self.status = tr("Seleziona le forme vettoriali da deformare.").into();
            return;
        }
        self.checkpoint_now();
        let orig = shapes.iter().map(|s| (s.id, s.world_paths().iter().map(|p| densify(p, WARP_STEP_MM)).collect())).collect();
        let ctrl = (0..n * n).map(|k| {
            let (i, j) = (k % n, k / n);
            [b.min[0] + b.w() * i as f64 / (n - 1) as f64, b.min[1] + b.h() * j as f64 / (n - 1) as f64]
        }).collect();
        self.warp = Some(Warp { n, bbox: b, orig, ctrl, drag: None });
        self.tool = Tool::Warp;
        self.status = tr("Trascina i punti per deformare la selezione · Invio applica · Esc annulla").into();
    }

    fn apply_warp(&mut self) {
        let Some(w) = self.warp.clone() else { return };
        for (id, paths) in &w.orig {
            let bent: Vec<Polyline> = paths.iter().map(|p| Polyline { pts: p.pts.iter().map(|q| warp_point(&w, *q)).collect(), closed: p.closed }).collect();
            if let Some(s) = self.doc.shapes.iter_mut().find(|s| s.id == *id) {
                world_path_shape(s, bent);
            }
        }
        self.dirty = true;
    }

    /// End the warp: keep it (Invio, another tool) or put the shapes back (Esc).
    pub fn finish_warp(&mut self, keep: bool) {
        if self.warp.take().is_some() && !keep {
            if let Some(d) = self.undo.pop() {
                self.doc = d;
            }
        }
        if self.tool == Tool::Warp {
            self.tool = Tool::Select;
        }
    }

}

/// The warp on the canvas: drag the control points; the shapes follow.
pub fn canvas_warp(app: &mut RayEtch, resp: &egui::Response, xf: &Xf) {
    let Some(w) = app.warp.as_ref() else {
        app.tool = Tool::Select;
        return;
    };
    if resp.drag_started_by(egui::PointerButton::Primary) {
        // the point under where the button went down: by the time a drag is recognised the pointer
        // has moved on, and a quick drag missed its point (the person, 12 December 2026)
        let origin = resp.ctx.input(|i| i.pointer.press_origin()).or(resp.interact_pointer_pos());
        if let Some(pos) = origin {
            let pick = w.ctrl.iter().enumerate().map(|(k, c)| (k, xf.to_screen(*c).distance(pos))).filter(|(_, d)| *d <= NODE_GRAB_PX + 2.0).min_by(|a, b| a.1.total_cmp(&b.1)).map(|(k, _)| k);
            if let Some(wm) = app.warp.as_mut() {
                wm.drag = pick;
            }
        }
    }
    if resp.dragged_by(egui::PointerButton::Primary) {
        if let (Some(pos), Some(wm)) = (resp.interact_pointer_pos(), app.warp.as_mut()) {
            if let Some(i) = wm.drag {
                wm.ctrl[i] = xf.to_world(pos);
                app.apply_warp();
            }
        }
    }
    if resp.drag_stopped_by(egui::PointerButton::Primary) {
        if let Some(wm) = app.warp.as_mut() {
            wm.drag = None;
        }
    }
}

/// The warp's control points over the shapes (reference pictures 58 and 59, the person): grey
/// lines joining neighbouring points and a filled blue dot on each. Drawn after the shapes; drawn
/// with the tool's input, the work area painted over them and no point showed (the person,
/// 12 December 2026).
pub fn draw_warp(app: &RayEtch, painter: &egui::Painter, xf: &Xf) {
    let Some(w) = app.warp.as_ref() else { return };
    let n = w.n;
    let line = Stroke::new(1.0, Color32::from_gray(160));
    for j in 0..n {
        for i in 0..n {
            let c = xf.to_screen(w.ctrl[j * n + i]);
            if i + 1 < n {
                painter.line_segment([c, xf.to_screen(w.ctrl[j * n + i + 1])], line);
            }
            if j + 1 < n {
                painter.line_segment([c, xf.to_screen(w.ctrl[(j + 1) * n + i])], line);
            }
        }
    }
    let dot = Color32::from_rgb(40, 150, 255);
    for (k, c) in w.ctrl.iter().enumerate() {
        let r = if w.drag == Some(k) { WARP_DOT_PX + 1.5 } else { WARP_DOT_PX };
        painter.circle_filled(xf.to_screen(*c), r, dot);
    }
}

/// Radius of a warp control point on screen, px (matched to reference pictures 58 and 59).
const WARP_DOT_PX: f32 = 5.0;

/// The tangent circle's picked lines and the circle under the pointer, drawn over the shapes
/// (drawn with the tool's input, the work area covered them).
pub fn draw_tangent(app: &RayEtch, painter: &egui::Painter, xf: &Xf, hover: Option<Pos2>) {
    let col = Color32::from_rgb(255, 60, 200);
    for (a, b) in &app.tangent.lines {
        painter.line_segment([xf.to_screen(*a), xf.to_screen(*b)], Stroke::new(3.0, col));
    }
    if let ([l1, l2], Some(p)) = (app.tangent.lines.as_slice(), hover.map(|h| xf.to_world(h)))
        && let Some((c, r)) = tangent_circle(*l1, *l2, p)
    {
        painter.circle_stroke(xf.to_screen(c), (r as f32) * xf.zoom, Stroke::new(1.5, col));
    }
}

/// "Genera cerchio tangente" on the canvas: click two straight pieces of outline, then click
/// where the circle should sit; it touches both lines.
pub fn canvas_tangent(app: &mut RayEtch, resp: &egui::Response, xf: &Xf, hover: Option<Pos2>, tol: f64) {
    let raw = hover.map(|h| xf.to_world(h));
    let preview = match (app.tangent.lines.as_slice(), raw) {
        ([l1, l2], Some(p)) => tangent_circle(*l1, *l2, p),
        _ => None,
    };
    if resp.clicked() {
        if let Some(p) = raw {
            if app.tangent.lines.len() < 2 {
                // the straight piece under the pointer
                let mut best: Option<((P2, P2), f64)> = None;
                for s in app.doc.shapes.iter().filter(|s| !matches!(s.geom, Geometry::Image { .. })) {
                    for pl in s.world_paths() {
                        let n = pl.pts.len();
                        let segs = if pl.closed { n } else { n.saturating_sub(1) };
                        for i in 0..segs {
                            let (a, b) = (pl.pts[i], pl.pts[(i + 1) % n]);
                            let d = dist_seg(p, a, b);
                            if d <= tol && best.is_none_or(|x| d < x.1) {
                                best = Some(((a, b), d));
                            }
                        }
                    }
                }
                if let Some((l, _)) = best {
                    app.tangent.lines.push(l);
                }
            } else if let Some((c, r)) = preview {
                app.checkpoint_now();
                let id = app.doc.add_shape(Shape::new(0, Geometry::Ellipse { rx: r, ry: r }, app.current_layer, c[0], c[1]));
                app.selection = vec![id];
                app.tangent.lines.clear();
                app.dirty = true;
            }
        }
    }
    app.status = match app.tangent.lines.len() {
        0 => tr("Cerchio tangente: fai clic sulla prima linea"),
        1 => tr("Cerchio tangente: fai clic sulla seconda linea"),
        _ => tr("Cerchio tangente: fai clic dove mettere il cerchio"),
    }
    .into();
}

/// What "Ridimensiona le fessure" does to outline `k` of `paths` (the others tell whether it is a
/// hole): its new corners, the edges of the joints found (for the preview) and how many.
pub struct SlotEdit {
    pub pts: Vec<P2>,
    pub edges: Vec<[P2; 2]>,
    pub count: usize,
}

/// The joints of one outline that match the old thickness, set to the new one (RayEtch's own
/// reading of picture 60's three choices; the original's code isn't decoded):
/// - a slot cut out on its own (a closed outline of four square corners), with "Larghezza della
///   fessura", gets the new width on its narrow side, about its middle;
/// - on any other outline, a notch or a tab is three straight edges in a U: two parallel sides
///   with a bottom (or top) square to them. A notch goes into the material, a tab sticks out.
///   "Larghezza della fessura" moves a notch's sides apart (or together), about its middle;
///   "Profondità della fessura" moves its bottom so the sides are the new length; "Altezza
///   linguetta" moves a tab's top the same way.
/// How square a corner must be to count (|cos| of the angle; 0.01 ≈ 0.6°) and how parallel the
/// two sides of a joint (cos ≥ 0.995 ≈ 5.7°): drawings from other programs are rarely exact
/// (RayEtch's own; it was 0.06° and 2.6°).
pub const SQUARE_TOL: f64 = 0.01;
pub const PARALLEL_TOL: f64 = 0.995;
/// Points closer than this to the line through their neighbours are dropped before joints are
/// looked for, mm.
pub const COLLINEAR_TOL: f64 = 0.005;

/// An outline without repeated points and without points in the middle of a straight side: a
/// drawing from another program often splits a side in two or more pieces (or keeps it as a
/// flattened curve), and a joint's side then wasn't one edge, so the joint wasn't found (the
/// person's tree, 25 December 2026: its tab under the trunk).
pub fn clean_ring(p: &Polyline) -> Polyline {
    let mut pts: Vec<P2> = Vec::with_capacity(p.pts.len());
    for q in &p.pts {
        if pts.last().is_none_or(|l: &P2| (l[0] - q[0]).hypot(l[1] - q[1]) > 1e-6) {
            pts.push(*q);
        }
    }
    if p.closed && pts.len() > 1 && (pts[0][0] - pts[pts.len() - 1][0]).hypot(pts[0][1] - pts[pts.len() - 1][1]) <= 1e-6 {
        pts.pop();
    }
    if !p.closed || pts.len() < 4 {
        return Polyline { pts, closed: p.closed };
    }
    loop {
        let n = pts.len();
        if n <= 3 {
            break;
        }
        let mut removed = false;
        let mut i = 0;
        while i < pts.len() && pts.len() > 3 {
            let n = pts.len();
            let (a, b, c) = (pts[(i + n - 1) % n], pts[i], pts[(i + 1) % n]);
            let (vx, vy) = (c[0] - a[0], c[1] - a[1]);
            let l2 = vx * vx + vy * vy;
            let t = if l2 > 0.0 { ((b[0] - a[0]) * vx + (b[1] - a[1]) * vy) / l2 } else { -1.0 };
            if (0.0..=1.0).contains(&t) && crate::model::dist_seg(b, a, c) <= COLLINEAR_TOL {
                pts.remove(i);
                removed = true;
            } else {
                i += 1;
            }
        }
        if !removed {
            break;
        }
    }
    Polyline { pts, closed: true }
}

/// A shape's outlines in page coordinates, cleaned for finding joints.
pub fn slot_paths(s: &Shape) -> Vec<Polyline> {
    s.world_paths().iter().map(clean_ring).collect()
}

pub fn slot_edit(paths: &[Polyline], k: usize, d: &SlotDialog) -> Option<SlotEdit> {
    let p = &paths[k];
    let n = p.pts.len();
    if !p.closed || n < 4 {
        return None;
    }
    let pts = &p.pts;
    let sub = |a: P2, b: P2| [b[0] - a[0], b[1] - a[1]];
    let len = |v: P2| v[0].hypot(v[1]);
    let dot = |a: P2, b: P2| a[0] * b[0] + a[1] * b[1];
    let cross = |a: P2, b: P2| a[0] * b[1] - a[1] * b[0];
    let ring_edges = || (0..n).map(|i| [pts[i], pts[(i + 1) % n]]).collect::<Vec<_>>();
    if n == 4 {
        if d.adjust != SlotAdjust::Width {
            return None;
        }
        return resized_slot(p, d.old, d.new, d.tol).map(|pts| SlotEdit { pts, edges: ring_edges(), count: 1 });
    }
    // which side the material is on: inside an outer outline, outside a hole
    let area: f64 = (0..n).map(|i| cross(pts[i], pts[(i + 1) % n])).sum::<f64>() / 2.0;
    let hole = paths.iter().enumerate().filter(|(j, o)| *j != k && o.closed && point_in_ring(pts[0], &o.pts)).count() % 2 == 1;
    let orient = if (area > 0.0) != hole { 1.0 } else { -1.0 };
    let e = |i: usize| sub(pts[i % n], pts[(i + 1) % n]);
    let mut moved = vec![[0.0f64; 2]; n];
    let mut edges = Vec::new();
    let mut count = 0;
    for i in 0..n {
        let (a, b, c) = (e(i), e(i + 1), e(i + 2));
        let (la, lb, lc) = (len(a), len(b), len(c));
        if la < 1e-9 || lb < 1e-9 || lc < 1e-9 {
            continue;
        }
        let square = |u: P2, v: P2, lu: f64, lv: f64| dot(u, v).abs() <= SQUARE_TOL * lu * lv;
        if !square(a, b, la, lb) || !square(b, c, lb, lc) || dot(a, c) > -PARALLEL_TOL * la * lc {
            continue;
        }
        // material on the left (orient > 0 after the flip): both turns right = a notch into it,
        // both left = a tab out of it
        let (t1, t2) = (cross(a, b) * orient, cross(b, c) * orient);
        let notch = t1 < 0.0 && t2 < 0.0;
        let tab = t1 > 0.0 && t2 > 0.0;
        let sides_match = (la - d.old).abs() <= d.tol && (lc - d.old).abs() <= d.tol;
        let (i0, i1, i2, i3) = (i % n, (i + 1) % n, (i + 2) % n, (i + 3) % n);
        let mut add = |idx: usize, v: P2, f: f64| {
            moved[idx][0] += v[0] * f;
            moved[idx][1] += v[1] * f;
        };
        let hit = match d.adjust {
            SlotAdjust::Width if notch && (lb - d.old).abs() <= d.tol => {
                // the sides go apart about the middle; the edges beside them stay in line
                let u = [b[0] / lb, b[1] / lb];
                let g = (d.new - lb) / 2.0;
                add(i0, u, -g);
                add(i1, u, -g);
                add(i2, u, g);
                add(i3, u, g);
                true
            }
            SlotAdjust::Depth if notch && sides_match => {
                let u = [a[0] / la, a[1] / la];
                add(i1, u, d.new - la);
                add(i2, u, d.new - la);
                true
            }
            SlotAdjust::TabHeight if tab && sides_match => {
                let u = [a[0] / la, a[1] / la];
                add(i1, u, d.new - la);
                add(i2, u, d.new - la);
                true
            }
            _ => false,
        };
        if hit {
            edges.extend([[pts[i0], pts[i1]], [pts[i1], pts[i2]], [pts[i2], pts[i3]]]);
            count += 1;
        }
    }
    (count > 0).then(|| SlotEdit { pts: (0..n).map(|i| [pts[i][0] + moved[i][0], pts[i][1] + moved[i][1]]).collect(), edges, count })
}

fn point_in_ring(p: P2, r: &[P2]) -> bool {
    let n = r.len();
    let mut inside = false;
    for i in 0..n {
        let (a, b) = (r[i], r[(i + 1) % n]);
        if (a[1] > p[1]) != (b[1] > p[1]) && p[0] < a[0] + (p[1] - a[1]) / (b[1] - a[1]) * (b[0] - a[0]) {
            inside = !inside;
        }
    }
    inside
}

/// A slot cut out on its own: a closed outline of four square corners whose narrow side is
/// `width` ± `tol`. Gives its corners with the narrow side set to `new_width` about the middle
/// (the long side stays), or None.
fn resized_slot(p: &Polyline, width: f64, new_width: f64, tol: f64) -> Option<Vec<P2>> {
    if !p.closed || p.pts.len() != 4 {
        return None;
    }
    let e: Vec<P2> = (0..4).map(|i| [p.pts[(i + 1) % 4][0] - p.pts[i][0], p.pts[(i + 1) % 4][1] - p.pts[i][1]]).collect();
    let len = |v: P2| v[0].hypot(v[1]);
    let square = (0..4).all(|i| (e[i][0] * e[(i + 1) % 4][0] + e[i][1] * e[(i + 1) % 4][1]).abs() <= SQUARE_TOL * len(e[i]) * len(e[(i + 1) % 4]));
    if !square {
        return None;
    }
    // the narrow side: edges 0/2 or 1/3
    let k = if len(e[0]) <= len(e[1]) { 0 } else { 1 };
    let cur = len(e[k]);
    if (cur - width).abs() > tol || cur < 1e-9 {
        return None;
    }
    let u = [e[k][0] / cur, e[k][1] / cur];
    let grow = (new_width - cur) / 2.0;
    // corners at the start of edge k move back along it, the others forward
    let back = [k, (k + 3) % 4];
    Some((0..4).map(|i| {
        let sgn = if back.contains(&i) { -1.0 } else { 1.0 };
        [p.pts[i][0] + u[0] * grow * sgn, p.pts[i][1] + u[1] * grow * sgn]
    }).collect())
}

/// What the window's numbers would change in the selection: per changed outline, its edges found
/// and its new corners; and how many joints.
fn slot_preview(app: &RayEtch, d: &SlotDialog) -> (Vec<(Vec<[P2; 2]>, Vec<P2>)>, usize) {
    let mut out = Vec::new();
    let mut count = 0;
    for s in app.doc.shapes.iter().filter(|s| app.selection.contains(&s.id) && slot_unsupported(s).is_none()) {
        let paths = slot_paths(s);
        for k in 0..paths.len() {
            if let Some(e) = slot_edit(&paths, k, d) {
                count += e.count;
                out.push((e.edges, e.pts));
            }
        }
    }
    (out, count)
}

/// The joints of one outline whatever their size, for telling why none matches: (the size the
/// chosen "Regola" compares with the old thickness, the joint's edges).
pub fn slot_candidates(paths: &[Polyline], k: usize, adjust: SlotAdjust) -> Vec<(f64, Vec<[P2; 2]>)> {
    let p = &paths[k];
    let n = p.pts.len();
    let mut out = Vec::new();
    if !p.closed || n < 4 {
        return out;
    }
    let pts = &p.pts;
    let sub = |a: P2, b: P2| [b[0] - a[0], b[1] - a[1]];
    let len = |v: P2| v[0].hypot(v[1]);
    let dot = |a: P2, b: P2| a[0] * b[0] + a[1] * b[1];
    let cross = |a: P2, b: P2| a[0] * b[1] - a[1] * b[0];
    let square = |u: P2, v: P2| dot(u, v).abs() <= SQUARE_TOL * len(u) * len(v);
    if n == 4 {
        if adjust == SlotAdjust::Width {
            let e: Vec<P2> = (0..4).map(|i| sub(pts[i], pts[(i + 1) % 4])).collect();
            if (0..4).all(|i| square(e[i], e[(i + 1) % 4])) {
                let w = len(e[0]).min(len(e[1]));
                out.push((w, (0..4).map(|i| [pts[i], pts[(i + 1) % 4]]).collect()));
            }
        }
        return out;
    }
    let area: f64 = (0..n).map(|i| cross(pts[i], pts[(i + 1) % n])).sum::<f64>() / 2.0;
    let hole = paths.iter().enumerate().filter(|(j, o)| *j != k && o.closed && point_in_ring(pts[0], &o.pts)).count() % 2 == 1;
    let orient = if (area > 0.0) != hole { 1.0 } else { -1.0 };
    let e = |i: usize| sub(pts[i % n], pts[(i + 1) % n]);
    for i in 0..n {
        let (a, b, c) = (e(i), e(i + 1), e(i + 2));
        let (la, lb, lc) = (len(a), len(b), len(c));
        if la < 1e-9 || lb < 1e-9 || lc < 1e-9 || !square(a, b) || !square(b, c) || dot(a, c) > -PARALLEL_TOL * la * lc {
            continue;
        }
        let (t1, t2) = (cross(a, b) * orient, cross(b, c) * orient);
        let notch = t1 < 0.0 && t2 < 0.0;
        let tab = t1 > 0.0 && t2 > 0.0;
        let size = match adjust {
            SlotAdjust::Width if notch => lb,
            SlotAdjust::Depth if notch => la.min(lc),
            SlotAdjust::TabHeight if tab => la.min(lc),
            _ => continue,
        };
        let (i0, i1, i2, i3) = (i % n, (i + 1) % n, (i + 2) % n, (i + 3) % n);
        out.push((size, vec![[pts[i0], pts[i1]], [pts[i1], pts[i2]], [pts[i2], pts[i3]]]));
    }
    out
}

/// Why a selected shape can't be searched for joints, as the original tells it
/// (SlotResizerDialog::SetShapes 0x1008bdb90): grouped, not a path or rectangle, or not closed.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum SlotUnsupported {
    Grouped,
    NotPath,
    Open,
}

pub fn slot_unsupported(s: &Shape) -> Option<SlotUnsupported> {
    if !s.groups.is_empty() {
        return Some(SlotUnsupported::Grouped);
    }
    if !matches!(s.geom, Geometry::Path { .. } | Geometry::Curves { .. } | Geometry::Rect { .. }) {
        return Some(SlotUnsupported::NotPath);
    }
    if s.world_paths().iter().any(|p| !p.closed) {
        return Some(SlotUnsupported::Open);
    }
    None
}

/// "La selezione contiene questi elementi non supportati:" and one line for each kind found
/// (the original's text, shown in the window whenever there are any); empty when none.
pub fn slot_unsupported_text(app: &RayEtch) -> String {
    let kinds: Vec<SlotUnsupported> = app.doc.shapes.iter().filter(|s| app.selection.contains(&s.id)).filter_map(slot_unsupported).collect();
    if kinds.is_empty() {
        return String::new();
    }
    let mut t = tr("La selezione contiene questi elementi non supportati:").to_string();
    for (k, line) in [
        (SlotUnsupported::Grouped, tr("- Forme raggruppate (separale prima)")),
        (SlotUnsupported::NotPath, tr("- Forme che non sono tracciati o rettangoli (convertile in tracciato)")),
        (SlotUnsupported::Open, tr("- Forme non chiuse")),
    ] {
        if kinds.contains(&k) {
            t.push('\n');
            t.push_str(line);
        }
    }
    t
}

/// Why the numbers find nothing in the selection, said in the window (the original colours the
/// joints it can't take; RayEtch also says it in words, the person 21 December 2026).
pub fn slot_reason(app: &RayEtch, d: &SlotDialog) -> String {
    if app.selection.is_empty() {
        return tr("Seleziona le forme con le fessure.").into();
    }
    if app.doc.shapes.iter().filter(|s| app.selection.contains(&s.id)).all(|s| slot_unsupported(s).is_some()) {
        return tr("Nessuna delle forme selezionate può essere controllata: vedi i motivi qui sopra.").into();
    }
    let mut sizes: Vec<f64> = Vec::new();
    for s in app.doc.shapes.iter().filter(|s| app.selection.contains(&s.id) && slot_unsupported(s).is_none()) {
        let paths = slot_paths(s);
        for k in 0..paths.len() {
            sizes.extend(slot_candidates(&paths, k, d.adjust).into_iter().map(|c| c.0));
        }
    }
    if sizes.is_empty() {
        return match d.adjust {
            SlotAdjust::TabHeight => tr("Nessuna linguetta trovata: servono tre lati dritti ad angolo retto che sporgono dal pezzo."),
            _ => tr("Nessuna fessura trovata: servono tre lati dritti ad angolo retto che entrano nel pezzo (o un'asola rettangolare)."),
        }
        .into();
    }
    sizes.sort_by(|a, b| a.total_cmp(b));
    sizes.dedup_by(|a, b| (*a - *b).abs() < 0.0005);
    let n = |v: f64| format!("{v:.3}").replace('.', &crate::i18n::decimal_char().to_string());
    let list: Vec<String> = sizes.iter().take(5).map(|v| n(*v)).collect();
    let what = match d.adjust {
        SlotAdjust::Width => tr("larghe"),
        SlotAdjust::Depth => tr("profonde"),
        SlotAdjust::TabHeight => tr("alte"),
    };
    trf("Trovate fessure {} {} mm, ma nessuna è {} ± {} mm: scegli un lato sul disegno o cambia la tolleranza.", &[&what, &list.join(" / "), &n(d.old), &n(d.tol)])
}

/// While the window is open, the straight line under the pointer is shown like the Misura tool's
/// (thick, with its length); a click puts that length into "Spessore del vecchio materiale".
/// True while the pointer is on one (the tools then leave the click alone).
pub fn canvas_slot_pick(app: &mut RayEtch, resp: &egui::Response, painter: &egui::Painter, xf: &Xf, hover: Option<Pos2>, tol: f64) -> bool {
    app.slot_hover = None;
    let Some(h) = hover else { return false };
    let p = xf.to_world(h);
    // a little more reach than a click on a shape, so a thin side is easy to catch
    let Some((id, i)) = crate::measure::hit_prim(app, p, tol * 1.5) else { return false };
    let Some(s) = app.doc.shapes.iter().find(|s| s.id == id) else { return false };
    let prims = crate::measure::prims(s);
    let Some(pr) = prims.get(i) else { return false };
    if pr.curve || pr.pts.len() < 2 {
        return false;
    }
    let (a, b) = (pr.pts[0], *pr.pts.last().unwrap());
    let l = (b[0] - a[0]).hypot(b[1] - a[1]);
    let _ = (painter, xf);
    // drawn over the shapes by draw_slot_preview
    app.slot_hover = Some((a, b, l, h));
    resp.ctx.request_repaint();
    resp.ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
    if resp.clicked() {
        if let Some(d) = app.slot_dialog.as_mut() {
            d.old = (l * 1000.0).round() / 1000.0;
        }
        app.status = trf("Spessore del vecchio materiale: {} mm (dal lato scelto)", &[&format!("{l:.3}").replace('.', &crate::i18n::decimal_char().to_string())]);
    }
    true
}

/// While the window is open, what it would change shows on the drawing (the person, 12 December
/// 2026: the original previews it): the edges of each joint found in magenta, and the outline
/// as it will be dashed in blue, following the numbers as they change.
pub fn draw_slot_preview(app: &RayEtch, painter: &egui::Painter, xf: &Xf) {
    let Some(d) = app.slot_dialog.as_ref() else { return };
    let col = Color32::from_rgb(255, 60, 200);
    // the side under the pointer, last so nothing covers it: bright green on a dark edge, its
    // ends marked, and its length beside the pointer
    if let Some((a, b, l, h)) = app.slot_hover {
        let lit = Color32::from_rgb(57, 255, 20);
        let (sa, sb) = (xf.to_screen(a), xf.to_screen(b));
        painter.line_segment([sa, sb], Stroke::new(8.0, Color32::from_black_alpha(180)));
        painter.line_segment([sa, sb], Stroke::new(5.0, lit));
        for q in [sa, sb] {
            painter.circle(q, 5.0, lit, Stroke::new(1.5, Color32::BLACK));
        }
        let text = format!("{} mm", format!("{l:.3}").replace('.', &crate::i18n::decimal_char().to_string()));
        let at = h + egui::vec2(16.0, -22.0);
        let galley = painter.layout_no_wrap(text, egui::FontId::proportional(15.0), Color32::BLACK);
        let r = egui::Rect::from_min_size(at, galley.size()).expand(5.0);
        painter.rect_filled(r, 4.0, lit);
        painter.galley(at, galley, Color32::BLACK);
    }
    // the joints of the selection that don't match, in orange, so it shows which ones and why
    let (_, found) = slot_preview(app, d);
    if found == 0 {
        let other = Color32::from_rgb(255, 150, 30);
        for s in app.doc.shapes.iter().filter(|s| app.selection.contains(&s.id) && slot_unsupported(s).is_none()) {
            let paths = slot_paths(s);
            for k in 0..paths.len() {
                for (_, edges) in slot_candidates(&paths, k, d.adjust) {
                    for [a, b] in edges {
                        painter.line_segment([xf.to_screen(a), xf.to_screen(b)], Stroke::new(2.5, other));
                    }
                }
            }
        }
    }
    for (edges, new) in slot_preview(app, d).0 {
        for [a, b] in edges {
            painter.line_segment([xf.to_screen(a), xf.to_screen(b)], Stroke::new(3.0, col));
        }
        let ring: Vec<Pos2> = new.iter().chain(new.first()).map(|p| xf.to_screen(*p)).collect();
        painter.add(egui::Shape::dashed_line(&ring, Stroke::new(1.5, Color32::from_rgb(0, 150, 255)), 5.0, 3.0));
    }
}

/// The "Ridimensiona le fessure" window, laid out like the original's (reference picture 60).
pub fn slot_window(app: &mut RayEtch, ctx: &egui::Context) {
    let Some(mut d) = app.slot_dialog.take() else { return };
    let mut open = true;
    // Some(true) OK, Some(false) Annulla; `apply` = Applica (the window stays)
    let mut act: Option<bool> = None;
    let mut apply = false;
    // laid out like the original's (reference picture 60), placed at the top right of the
    // drawing area so it covers the middle of the drawing less (the person, 25 December 2026)
    let area = app.canvas_rect;
    let win = egui::Window::new(tr("Ridimensiona le fessure")).id(egui::Id::unique("slots_window")).open(&mut open).resizable(false).collapsible(false);
    let win = match area {
        Some(r) => win.pivot(egui::Align2::RIGHT_TOP).default_pos(egui::pos2(r.max.x - 12.0, r.min.y + 12.0)),
        None => win,
    };
    win.show(ctx, |ui| {
        egui::Grid::new("slots").num_columns(2).spacing(egui::vec2(10.0, 6.0)).show(ui, |ui| {
            let row = |ui: &mut egui::Ui, label: &str, v: &mut f64, max: f64| {
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| ui.label(label));
                ui.add(crate::i18n::dv(v).speed(0.01).range(0.0..=max).fixed_decimals(3).suffix(" mm").update_while_editing(false));
                ui.end_row();
            };
            row(ui, tr("Spessore del vecchio materiale"), &mut d.old, 1000.0);
            row(ui, tr("Spessore del nuovo materiale"), &mut d.new, 1000.0);
            row(ui, tr("Tolleranza:"), &mut d.tol, 10.0);
        });
        ui.add_space(6.0);
        ui.label(tr("Regola:"));
        egui::Frame::group(ui.style()).show(ui, |ui| {
            ui.horizontal(|ui| {
                for (m, l) in [(SlotAdjust::Depth, tr("Profondità della fessura")), (SlotAdjust::Width, tr("Larghezza della fessura")), (SlotAdjust::TabHeight, tr("Altezza linguetta"))] {
                    ui.radio_value(&mut d.adjust, m, l);
                }
            });
        });
        ui.add_space(6.0);
        // how many the numbers find, also shown on the drawing (RayEtch's own)
        let found = slot_preview(app, &d).1;
        ui.label(egui::RichText::new(trf("Fessure trovate: {}", &[&found])).color(if found == 0 { crate::theme::p().text_dim } else { crate::theme::p().text }));
        ui.set_max_width(460.0);
        let unsupported = slot_unsupported_text(app);
        if !unsupported.is_empty() {
            ui.label(egui::RichText::new(unsupported).color(egui::Color32::from_rgb(230, 80, 60)));
        }
        if found == 0 {
            ui.label(egui::RichText::new(slot_reason(app, &d)).color(egui::Color32::from_rgb(255, 150, 30)));
        }
        ui.label(egui::RichText::new(tr("Suggerimento: fai clic su un lato nel disegno per usarne la lunghezza come spessore del vecchio materiale.")).small().color(crate::theme::p().text_dim));
        ui.add_space(8.0);
        // one line high: a right-to-left layout alone took the whole height and stretched the window
        ui.horizontal(|ui| ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if ui.button(tr("OK")).clicked() {
                act = Some(true);
            }
            if ui.button(crate::i18n::cancel()).clicked() {
                act = Some(false);
            }
            if ui.button(tr("Applica")).clicked() {
                apply = true;
            }
        }));
    });
    app.slot_last = d.clone();
    if apply {
        app.resize_slots(&d);
    }
    match act {
        Some(true) => {
            app.resize_slots(&d);
        }
        Some(false) => {}
        None if open => app.slot_dialog = Some(d),
        None => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A tab under a curved outline whose straight sides come split in several points (as from
    /// another program): it is found once the outline is cleaned (the person's tree).
    #[test]
    fn tab_with_split_sides_is_found() {
        // bottom edge from right to left with a 5.8 mm tab hanging down between x 40 and 90,
        // each side in three pieces; the top is an arc of many points
        let mut pts: Vec<P2> = vec![[130.0, 0.0], [110.0, 0.0], [90.0, 0.0], [90.0, -2.0], [90.0, -4.0], [90.0, -5.8], [70.0, -5.8], [55.0, -5.8], [40.0, -5.8], [40.0, -3.0], [40.0, 0.0], [20.0, 0.0], [0.0, 0.0]];
        for k in 0..=36 {
            let a = (180.0 - k as f64 * 5.0).to_radians();
            pts.push([65.0 + 65.0 * a.cos(), 80.0 * a.sin()]);
        }
        let ring = clean_ring(&Polyline { pts, closed: true });
        let d = SlotDialog { old: 5.8, new: 3.2, tol: 0.1, adjust: SlotAdjust::TabHeight };
        let e = slot_edit(&[ring], 0, &d).expect("the tab should be found");
        assert_eq!(e.count, 1);
    }

    /// A panel with a 4 mm notch and a 4 mm tab on its top edge, cut for 4 mm material, set for
    /// 5 mm: each of picture 60's choices changes only its own part.
    #[test]
    fn slots_follow_the_new_thickness() {
        let panel = Polyline {
            pts: vec![[0.0, 0.0], [60.0, 0.0], [60.0, 20.0], [40.0, 20.0], [40.0, 16.0], [36.0, 16.0], [36.0, 20.0], [20.0, 20.0], [20.0, 24.0], [16.0, 24.0], [16.0, 20.0], [0.0, 20.0]],
            closed: true,
        };
        let edit = |adjust| {
            let d = SlotDialog { old: 4.0, new: 5.0, tol: 0.1, adjust };
            slot_edit(std::slice::from_ref(&panel), 0, &d).unwrap()
        };
        let w = edit(SlotAdjust::Width);
        assert_eq!(w.count, 1);
        assert!((w.pts[4][0] - 40.5).abs() < 1e-9 && (w.pts[5][0] - 35.5).abs() < 1e-9, "{:?}", w.pts);
        let d = edit(SlotAdjust::Depth);
        assert_eq!(d.count, 1);
        assert!((d.pts[4][1] - 15.0).abs() < 1e-9 && (d.pts[5][1] - 15.0).abs() < 1e-9);
        let t = edit(SlotAdjust::TabHeight);
        assert_eq!(t.count, 1);
        assert!((t.pts[8][1] - 25.0).abs() < 1e-9 && (t.pts[9][1] - 25.0).abs() < 1e-9);
        // the same panel drawn the other way round finds the same joints
        let mut rev = panel.clone();
        rev.pts.reverse();
        let d = SlotDialog { old: 4.0, new: 5.0, tol: 0.1, adjust: SlotAdjust::TabHeight };
        assert_eq!(slot_edit(&[rev], 0, &d).unwrap().count, 1);
        // a slot cut out on its own only changes with "Larghezza della fessura"
        let slot = Polyline { pts: vec![[0.0, 0.0], [4.0, 0.0], [4.0, 30.0], [0.0, 30.0]], closed: true };
        let d = SlotDialog { old: 4.0, new: 5.0, tol: 0.1, adjust: SlotAdjust::Depth };
        assert!(slot_edit(std::slice::from_ref(&slot), 0, &d).is_none());
        let d = SlotDialog { adjust: SlotAdjust::Width, ..d };
        assert_eq!(slot_edit(&[slot], 0, &d).unwrap().count, 1);
    }

    #[test]
    fn warp_starts_as_identity_and_tangent_circle_touches_both_lines() {
        let mut b = BBox::empty();
        b.add([0.0, 0.0]);
        b.add([10.0, 20.0]);
        for n in [2usize, 4] {
            let ctrl = (0..n * n).map(|k| [10.0 * (k % n) as f64 / (n - 1) as f64, 20.0 * (k / n) as f64 / (n - 1) as f64]).collect();
            let w = Warp { n, bbox: b, orig: Vec::new(), ctrl, drag: None };
            let q = warp_point(&w, [3.0, 7.0]);
            assert!((q[0] - 3.0).abs() < 1e-9 && (q[1] - 7.0).abs() < 1e-9, "{q:?}");
        }
        // the x and y axes; pointer in the first quadrant: centre on the diagonal
        let (c, r) = tangent_circle(([0.0, 0.0], [10.0, 0.0]), ([0.0, 0.0], [0.0, 10.0]), [5.0, 5.0]).unwrap();
        assert!((c[0] - 5.0).abs() < 1e-9 && (c[1] - 5.0).abs() < 1e-9 && (r - 5.0).abs() < 1e-9);
    }

}
