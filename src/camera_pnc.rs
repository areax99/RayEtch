//! Telecamera Stampa e taglia (Labs), after the LightBurn 2.3 "Camera Print and Cut" page the
//! person pointed to: three or more registration marks on a layer of their own (filled circles,
//! filled squares or donuts) are looked for in the camera's picture, and the job is fitted onto
//! the printed sheet (moved and turned; resized evenly; or resized across and down separately).
//!
//! With a head camera RayEtch moves the head over each mark in turn (as the original does); with an
//! overhead camera it looks for every mark in the overlay already laid on the bed. Finding a mark:
//! the darkest (or, for light marks, lightest) blob of about the mark's size near where the mark
//! should be (RayEtch's own method: Otsu threshold, connected pixels, size and nearness).
//!
//! The fit replaces the two-point Stampa e taglia targets (and the other way round).

use crate::app::RayEtch;
use crate::camera::{Mount, Overlay, PlanPurpose};
use crate::i18n::{tr, trf};
use crate::model::*;
use eframe::egui::{self, Color32, RichText, Stroke, vec2};

/// A found mark may be this much bigger or smaller than drawn (the original refuses sheets printed
/// more than about 10 % off).
pub const SIZE_TOL: f64 = 0.15;
/// How far round the expected place a mark is looked for: this many mark sizes, at least SEARCH_MIN_MM.
pub const SEARCH_SIZES: f64 = 2.5;
pub const SEARCH_MIN_MM: f64 = 8.0;
/// "Cerca qui" looks this much further.
pub const SEARCH_HERE_FACTOR: f64 = 2.5;
/// A mark further than this from the fit doesn't match the others (the fit isn't applied by itself).
pub const MATCH_TOL_MM: f64 = 0.5;
/// Marks are "small" (for finding the mark layer by itself) up to this size.
pub const MARK_MAX_MM: f64 = 30.0;
/// Auto picks "resize evenly" when the even scale is further than this from 1, and "resize and
/// stretch" (four marks or more) when that fits this much better.
pub const AUTO_SCALE_TOL: f64 = 0.002;
pub const AUTO_STRETCH_GAIN: f64 = 0.6;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum MarkKind {
    Circle,
    Square,
    Donut,
    Unknown,
}

impl MarkKind {
    pub fn label(self) -> &'static str {
        match self {
            MarkKind::Circle => tr("Cerchio pieno"),
            MarkKind::Square => tr("Quadrato pieno"),
            MarkKind::Donut => tr("Anello"),
            MarkKind::Unknown => tr("Sconosciuto"),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum MarkStatus {
    Waiting,
    Found([f64; 2]),
    NotFound,
    Skipped,
    OutOfReach,
}

#[derive(Clone, Debug)]
pub struct Mark {
    pub id: u64,
    pub kind: MarkKind,
    pub centre: [f64; 2],
    pub size: f64,
    pub status: MarkStatus,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum FitMode {
    Auto,
    KeepSize,
    Even,
    Stretch,
}

#[derive(Default)]
pub struct CamPnc {
    pub layer: Option<usize>,
    /// the layer was picked by the person (kept even before it has marks)
    pub layer_chosen: bool,
    pub light_marks: bool,
    pub mode: Option<FitMode>,
    pub marks: Vec<Mark>,
    pub selected: Option<usize>,
    /// the search under way: the marks still to look for, in order
    pub queue: Vec<usize>,
    pub running: bool,
    /// the last fit: the map, its mode, the distance of each mark from it, max and rms
    pub fit: Option<Fit>,
    pub applied: bool,
    pub message: Option<(String, bool)>,
    pub advanced: bool,
}

#[derive(Clone, Debug)]
pub struct Fit {
    pub m: [f64; 6],
    pub mode: FitMode,
    pub residuals: Vec<(usize, f64)>,
    pub rms: f64,
    pub max: f64,
    pub scale: [f64; 2],
    pub rotation: f64,
}

// ------------------------------------------------------------------ marks in the design

/// What a shape is as a mark, and its size (mm).
pub fn classify(s: &Shape) -> (MarkKind, [f64; 2], f64) {
    let b = s.bbox();
    let c = b.center();
    let size = (b.max[0] - b.min[0]).max(b.max[1] - b.min[1]);
    let paths: Vec<Polyline> = s.world_paths().into_iter().filter(|p| p.closed && p.pts.len() >= 3).collect();
    let kind = match paths.len() {
        1 => shape_of(&paths[0]),
        2 => {
            let c0 = centroid(&paths[0].pts);
            let c1 = centroid(&paths[1].pts);
            if (c0[0] - c1[0]).hypot(c0[1] - c1[1]) < size * 0.05 { MarkKind::Donut } else { MarkKind::Unknown }
        }
        _ => MarkKind::Unknown,
    };
    (kind, c, size)
}

fn centroid(p: &[[f64; 2]]) -> [f64; 2] {
    let n = p.len().max(1) as f64;
    [p.iter().map(|q| q[0]).sum::<f64>() / n, p.iter().map(|q| q[1]).sum::<f64>() / n]
}

fn shape_of(p: &Polyline) -> MarkKind {
    let c = centroid(&p.pts);
    let d: Vec<f64> = p.pts.iter().map(|q| (q[0] - c[0]).hypot(q[1] - c[1])).collect();
    let mean = d.iter().sum::<f64>() / d.len() as f64;
    let var = d.iter().map(|x| (x - mean).powi(2)).sum::<f64>() / d.len() as f64;
    // a circle: every point as far from the middle, and the outline's area that of the circle
    // (a square's four corners alone are also all as far)
    let area = (0..p.pts.len()).map(|i| {
        let (a, b) = (p.pts[i], p.pts[(i + 1) % p.pts.len()]);
        a[0] * b[1] - b[0] * a[1]
    }).sum::<f64>().abs() / 2.0;
    if mean > 0.0 && var.sqrt() / mean < 0.04 && area / (std::f64::consts::PI * mean * mean) > 0.9 {
        return MarkKind::Circle;
    }
    // a square: four corners (points where the outline turns), sides about equal
    let n = p.pts.len();
    let corners: Vec<[f64; 2]> = (0..n)
        .filter(|&i| {
            let (a, b, q) = (p.pts[(i + n - 1) % n], p.pts[i], p.pts[(i + 1) % n]);
            let (u, v) = ([b[0] - a[0], b[1] - a[1]], [q[0] - b[0], q[1] - b[1]]);
            let (lu, lv) = (u[0].hypot(u[1]), v[0].hypot(v[1]));
            lu > 1e-9 && lv > 1e-9 && ((u[0] * v[0] + u[1] * v[1]) / (lu * lv)).abs() < 0.3
        })
        .map(|i| p.pts[i])
        .collect();
    if corners.len() == 4 {
        let s: Vec<f64> = (0..4).map(|i| (corners[i][0] - corners[(i + 1) % 4][0]).hypot(corners[i][1] - corners[(i + 1) % 4][1])).collect();
        let (lo, hi) = (s.iter().cloned().fold(f64::MAX, f64::min), s.iter().cloned().fold(0.0, f64::max));
        if hi > 0.0 && lo / hi > 0.95 {
            return MarkKind::Square;
        }
    }
    MarkKind::Unknown
}

fn mark_shapes(doc: &Document, layer: usize) -> Vec<&Shape> {
    doc.shapes.iter().filter(|s| s.layer == layer && s.barcode.is_none() && !matches!(s.geom, Geometry::Text { .. } | Geometry::Image { .. })).collect()
}

/// The layer that holds only marks: three or more small circles, squares or donuts.
pub fn find_mark_layer(doc: &Document) -> Option<usize> {
    let mut layers: Vec<usize> = doc.shapes.iter().map(|s| s.layer).collect();
    layers.sort();
    layers.dedup();
    layers.into_iter().find(|&l| {
        let shapes = mark_shapes(doc, l);
        shapes.len() >= 3
            && shapes.iter().all(|s| {
                let (k, _, size) = classify(s);
                k != MarkKind::Unknown && size <= MARK_MAX_MM
            })
    })
}

// ------------------------------------------------------------------ finding a mark in the picture

/// Look for a mark of `size` mm near `at` (bed mm) in an overlay: Some(centre) of the blob of the
/// right size closest to `at`, None when there isn't one; Err when the place isn't in the picture.
pub fn find_in_overlay(o: &Overlay, at: [f64; 2], size: f64, light: bool, reach: f64) -> Result<Option<[f64; 2]>, ()> {
    let r = (size * SEARCH_SIZES).max(SEARCH_MIN_MM) * reach;
    let (x0, x1) = (((at[0] - r) * o.k).floor().max(0.0) as usize, (((at[0] + r) * o.k).ceil() as usize).min(o.w));
    let (y0, y1) = ((((o.bed[1] - at[1]) - r) * o.k).floor().max(0.0) as usize, ((((o.bed[1] - at[1]) + r) * o.k).ceil() as usize).min(o.h));
    if x1 <= x0 + 2 || y1 <= y0 + 2 {
        return Err(());
    }
    let (w, h) = (x1 - x0, y1 - y0);
    let mut gray = vec![0u8; w * h];
    let mut seen = 0usize;
    for y in 0..h {
        for x in 0..w {
            let i = ((y + y0) * o.w + x + x0) * 4;
            if o.rgba[i + 3] > 0 {
                seen += 1;
                let g = ((o.rgba[i] as u32 * 299 + o.rgba[i + 1] as u32 * 587 + o.rgba[i + 2] as u32 * 114) / 1000) as u8;
                gray[y * w + x] = if light { 255 - g } else { g };
            } else {
                gray[y * w + x] = 255;
            }
        }
    }
    if seen < w * h / 2 {
        return Err(());
    }
    let t = otsu(&gray);
    let dark: Vec<bool> = gray.iter().map(|g| *g < t).collect();
    // connected dark pixels
    let mut label = vec![0u32; w * h];
    let mut best: Option<([f64; 2], f64)> = None;
    let mut next = 1u32;
    let mut stack = Vec::new();
    for start in 0..w * h {
        if !dark[start] || label[start] != 0 {
            continue;
        }
        let (mut minx, mut maxx, mut miny, mut maxy) = (usize::MAX, 0, usize::MAX, 0);
        let (mut sx, mut sy, mut n) = (0.0, 0.0, 0usize);
        let mut edge = false;
        label[start] = next;
        stack.push(start);
        while let Some(i) = stack.pop() {
            let (x, y) = (i % w, i / w);
            minx = minx.min(x);
            maxx = maxx.max(x);
            miny = miny.min(y);
            maxy = maxy.max(y);
            sx += x as f64;
            sy += y as f64;
            n += 1;
            if x == 0 || y == 0 || x == w - 1 || y == h - 1 {
                edge = true;
            }
            let mut push = |j: usize| {
                if dark[j] && label[j] == 0 {
                    label[j] = next;
                    stack.push(j);
                }
            };
            if x > 0 {
                push(i - 1);
            }
            if x + 1 < w {
                push(i + 1);
            }
            if y > 0 {
                push(i - w);
            }
            if y + 1 < h {
                push(i + w);
            }
        }
        next += 1;
        if edge {
            continue;
        }
        let (bw, bh) = ((maxx - minx + 1) as f64 / o.k, (maxy - miny + 1) as f64 / o.k);
        let got = bw.max(bh);
        if (got - size).abs() > size * SIZE_TOL || bw.min(bh) / got < 0.6 {
            continue;
        }
        // the middle of its box (a donut's pixels are a ring: their mean is its middle too)
        let cx = (x0 as f64 + (minx + maxx) as f64 / 2.0 + 0.5) / o.k;
        let cy = o.bed[1] - (y0 as f64 + (miny + maxy) as f64 / 2.0 + 0.5) / o.k;
        let _ = (sx, sy, n);
        let d = (cx - at[0]).hypot(cy - at[1]);
        if best.is_none_or(|b| d < b.1) {
            best = Some(([cx, cy], d));
        }
    }
    Ok(best.map(|b| b.0))
}

/// Otsu's threshold of a grey picture.
pub fn otsu(g: &[u8]) -> u8 {
    let mut hist = [0usize; 256];
    for v in g {
        hist[*v as usize] += 1;
    }
    let total = g.len() as f64;
    let sum: f64 = hist.iter().enumerate().map(|(i, c)| i as f64 * *c as f64).sum();
    let (mut wb, mut sb, mut best, mut t) = (0.0, 0.0, -1.0, 128u8);
    for (i, c) in hist.iter().enumerate() {
        wb += *c as f64;
        if wb == 0.0 {
            continue;
        }
        let wf = total - wb;
        if wf == 0.0 {
            break;
        }
        sb += i as f64 * *c as f64;
        let (mb, mf) = (sb / wb, (sum - sb) / wf);
        let between = wb * wf * (mb - mf).powi(2);
        if between > best {
            best = between;
            t = (i as u8).saturating_add(1);
        }
    }
    t
}

// ------------------------------------------------------------------ fitting

/// Least squares fit of design points onto found points.
pub fn fit(pairs: &[([f64; 2], [f64; 2])], mode: FitMode) -> Option<[f64; 6]> {
    let n = pairs.len();
    if n < 2 {
        return None;
    }
    let nf = n as f64;
    let (dm, lm) = (centroid(&pairs.iter().map(|p| p.0).collect::<Vec<_>>()), centroid(&pairs.iter().map(|p| p.1).collect::<Vec<_>>()));
    match mode {
        FitMode::Stretch => {
            if n < 3 {
                return None;
            }
            // x' = a x + b y + c, y' = d x + e y + f, about the centroids
            let (mut sxx, mut sxy, mut syy) = (0.0, 0.0, 0.0);
            let (mut sxu, mut syu, mut sxv, mut syv) = (0.0, 0.0, 0.0, 0.0);
            for (d, l) in pairs {
                let (x, y, u, v) = (d[0] - dm[0], d[1] - dm[1], l[0] - lm[0], l[1] - lm[1]);
                sxx += x * x;
                sxy += x * y;
                syy += y * y;
                sxu += x * u;
                syu += y * u;
                sxv += x * v;
                syv += y * v;
            }
            let det = sxx * syy - sxy * sxy;
            if det.abs() < 1e-9 {
                return None;
            }
            let a = (sxu * syy - syu * sxy) / det;
            let b = (syu * sxx - sxu * sxy) / det;
            let d = (sxv * syy - syv * sxy) / det;
            let e = (syv * sxx - sxv * sxy) / det;
            Some([a, b, lm[0] - a * dm[0] - b * dm[1], d, e, lm[1] - d * dm[0] - e * dm[1]])
        }
        _ => {
            // turn (and even scale) about the centroids
            let (mut sc, mut ss, mut sd) = (0.0, 0.0, 0.0);
            for (d, l) in pairs {
                let (x, y, u, v) = (d[0] - dm[0], d[1] - dm[1], l[0] - lm[0], l[1] - lm[1]);
                sc += x * u + y * v;
                ss += x * v - y * u;
                sd += x * x + y * y;
            }
            if sd < 1e-12 {
                return None;
            }
            let ang = ss.atan2(sc);
            let s = if mode == FitMode::KeepSize { 1.0 } else { (sc * sc + ss * ss).sqrt() / sd };
            let (c, sn) = (ang.cos() * s, ang.sin() * s);
            let _ = nf;
            Some([c, -sn, lm[0] - c * dm[0] + sn * dm[1], sn, c, lm[1] - sn * dm[0] - c * dm[1]])
        }
    }
}

pub fn map(m: &[f64; 6], p: [f64; 2]) -> [f64; 2] {
    [m[0] * p[0] + m[1] * p[1] + m[2], m[3] * p[0] + m[4] * p[1] + m[5]]
}

fn residuals(m: &[f64; 6], pairs: &[(usize, [f64; 2], [f64; 2])]) -> Vec<(usize, f64)> {
    pairs.iter().map(|(i, d, l)| {
        let q = map(m, *d);
        (*i, (q[0] - l[0]).hypot(q[1] - l[1]))
    }).collect()
}

fn rms(r: &[(usize, f64)]) -> f64 {
    (r.iter().map(|x| x.1 * x.1).sum::<f64>() / r.len().max(1) as f64).sqrt()
}

/// The fit for the found marks in the chosen mode (Auto picks one).
pub fn best_fit(marks: &[Mark], mode: FitMode) -> Option<Fit> {
    let pairs: Vec<(usize, [f64; 2], [f64; 2])> = marks.iter().enumerate().filter_map(|(i, m)| if let MarkStatus::Found(p) = m.status { Some((i, m.centre, p)) } else { None }).collect();
    if pairs.len() < 3 {
        return None;
    }
    let pp: Vec<([f64; 2], [f64; 2])> = pairs.iter().map(|p| (p.1, p.2)).collect();
    let try_mode = |md: FitMode| fit(&pp, md).map(|m| {
        let r = residuals(&m, &pairs);
        (m, md, rms(&r), r)
    });
    let chosen = match mode {
        FitMode::Auto => {
            let even = try_mode(FitMode::Even)?;
            let scale = (even.0[0] * even.0[0] + even.0[3] * even.0[3]).sqrt();
            let mut pick = if (scale - 1.0).abs() <= AUTO_SCALE_TOL { try_mode(FitMode::KeepSize)? } else { even.clone() };
            if pairs.len() >= 4
                && let Some(st) = try_mode(FitMode::Stretch)
                && st.2 < even.2 * AUTO_STRETCH_GAIN
            {
                pick = st;
            }
            pick
        }
        md => try_mode(md)?,
    };
    let (m, md, rms_v, r) = chosen;
    let max = r.iter().map(|x| x.1).fold(0.0, f64::max);
    let sx = (m[0] * m[0] + m[3] * m[3]).sqrt();
    let sy = (m[1] * m[1] + m[4] * m[4]).sqrt();
    Some(Fit { m, mode: md, residuals: r, rms: rms_v, max, scale: [sx, sy], rotation: m[3].atan2(m[0]).to_degrees() })
}

fn collinear(marks: &[Mark]) -> bool {
    let p: Vec<[f64; 2]> = marks.iter().filter(|m| m.status != MarkStatus::Skipped).map(|m| m.centre).collect();
    if p.len() < 3 {
        return true;
    }
    let span = p.iter().flat_map(|a| p.iter().map(move |b| (a[0] - b[0]).hypot(a[1] - b[1]))).fold(0.0, f64::max);
    let n = p.len();
    let mut best = 0.0f64;
    for i in 0..n {
        for j in 0..n {
            for k in 0..n {
                best = best.max(((p[j][0] - p[i][0]) * (p[k][1] - p[i][1]) - (p[j][1] - p[i][1]) * (p[k][0] - p[i][0])).abs());
            }
        }
    }
    best < 0.01 * span * span
}

// ------------------------------------------------------------------ the app's side

impl RayEtch {
    /// The marks of the chosen layer (the layer found by itself when none is chosen or it has none).
    pub fn cam_pnc_refresh(&mut self) {
        let p = &mut self.camera.pnc;
        if !p.layer_chosen && (p.layer.is_none() || p.layer.is_some_and(|l| mark_shapes(&self.doc, l).is_empty())) {
            p.layer = find_mark_layer(&self.doc);
        }
        let Some(l) = p.layer else {
            p.marks.clear();
            return;
        };
        let shapes = mark_shapes(&self.doc, l);
        let ids: Vec<u64> = shapes.iter().map(|s| s.id).collect();
        let same = p.marks.len() == ids.len() && p.marks.iter().zip(&ids).all(|(m, id)| m.id == *id);
        if same {
            // the places may have moved
            for (m, s) in p.marks.iter_mut().zip(&shapes) {
                let (k, c, size) = classify(s);
                if (m.centre[0] - c[0]).abs() > 1e-6 || (m.centre[1] - c[1]).abs() > 1e-6 || m.kind != k {
                    *m = Mark { id: s.id, kind: k, centre: c, size, status: MarkStatus::Waiting };
                }
            }
            return;
        }
        // numbered as read: top row first, left to right
        let mut v: Vec<Mark> = shapes.iter().map(|s| {
            let (k, c, size) = classify(s);
            Mark { id: s.id, kind: k, centre: c, size, status: MarkStatus::Waiting }
        }).collect();
        let row = v.iter().map(|m| m.size).fold(0.0, f64::max).max(1.0) * 2.0;
        v.sort_by(|a, b| ((b.centre[1] / row).round()).total_cmp(&(a.centre[1] / row).round()).then(a.centre[0].total_cmp(&b.centre[0])));
        p.marks = v;
        p.fit = None;
        p.selected = None;
    }

    /// What stops a search, for the person (red), or None.
    pub fn cam_pnc_problem(&self) -> Option<String> {
        let p = &self.camera.pnc;
        let cam = self.cam_pnc_camera();
        if cam.is_none() {
            return Some(tr("Serve una telecamera pronta, allineata e inclusa nella sovrapposizione").into());
        }
        let Some(l) = p.layer else { return Some(tr("Metti i segni su un livello tutto loro e scegli quel livello").into()) };
        if p.marks.is_empty() {
            return Some(trf("Nessun segno sul livello {}", &[&crate::model::layer_name(l)]));
        }
        if p.marks.len() < 3 {
            return Some(tr("Servono almeno 3 segni").into());
        }
        if let Some(m) = p.marks.iter().position(|m| m.kind == MarkKind::Unknown) {
            return Some(trf("Il segno {} non è riconosciuto: usa cerchi pieni, quadrati pieni o anelli", &[&(m + 1).to_string()]));
        }
        if collinear(&p.marks) {
            return Some(tr("I segni sono in linea: sposta almeno un segno fuori dalla linea").into());
        }
        if cam.is_some_and(|(_, m)| m == Mount::Head) && self.connected.is_none() {
            return Some(tr("Collega prima il laser").into());
        }
        None
    }

    /// The camera the search uses: a head camera when there is one, otherwise the overhead one.
    pub fn cam_pnc_camera(&self) -> Option<(u64, Mount)> {
        if let Some(id) = self.head_camera() {
            return Some((id, Mount::Head));
        }
        self.camera.confs.iter().find(|c| c.mount == Mount::Overhead && c.include && c.alignment.is_some()).map(|c| (c.id, Mount::Overhead))
    }

    /// Where a mark should be on the bed: through the fit of the marks found so far, else as drawn.
    fn cam_pnc_expected(&self, i: usize) -> [f64; 2] {
        let p = &self.camera.pnc;
        let m = &p.marks[i];
        let found: Vec<([f64; 2], [f64; 2])> = p.marks.iter().filter_map(|k| if let MarkStatus::Found(f) = k.status { Some((k.centre, f)) } else { None }).collect();
        if found.len() >= 2
            && let Some(f) = fit(&found, FitMode::Even)
        {
            return map(&f, m.centre);
        }
        if let [(d, l)] = found.as_slice() {
            return [m.centre[0] + l[0] - d[0], m.centre[1] + l[1] - d[1]];
        }
        m.centre
    }

    /// Trova segni: start with the selected mark (or the first) and go through the rest.
    pub fn cam_pnc_find(&mut self) {
        if let Some(e) = self.cam_pnc_problem() {
            self.camera.pnc.message = Some((e, true));
            return;
        }
        // a new search clears the two-point targets and any fit
        self.pnc.a = None;
        self.pnc.b = None;
        self.pnc.fit = None;
        self.pnc.affine = None;
        let p = &mut self.camera.pnc;
        p.applied = false;
        p.fit = None;
        for m in &mut p.marks {
            if m.status != MarkStatus::Skipped {
                m.status = MarkStatus::Waiting;
            }
        }
        let first = p.selected.unwrap_or(0);
        let n = p.marks.len();
        p.queue = (0..n).map(|k| (first + k) % n).filter(|&i| p.marks[i].status != MarkStatus::Skipped).collect();
        p.running = true;
        p.message = None;
        self.cam_pnc_next();
    }

    fn cam_pnc_next(&mut self) {
        let Some(&i) = self.camera.pnc.queue.first() else {
            self.camera.pnc.running = false;
            self.cam_pnc_finish();
            return;
        };
        let Some((cam, mount)) = self.cam_pnc_camera() else { return };
        match mount {
            Mount::Head => {
                // the first mark: the person parked the head over it; the others: go there
                let first = !self.camera.pnc.marks.iter().any(|m| matches!(m.status, MarkStatus::Found(_)));
                let at = self.cam_pnc_expected(i);
                let conf = self.camera.conf(cam).cloned();
                let off = conf.zip(self.camera.latest(cam)).and_then(|(c, f)| {
                    let f = crate::camera::prepare(&f, &c);
                    crate::camera::head_view(&c, f.w, f.h).map(|v| v.1)
                });
                let stop = match (first, self.head_design()) {
                    (true, Some(h)) => h,
                    _ => [at[0] - off.map(|o| o[0]).unwrap_or(0.0), at[1] - off.map(|o| o[1]).unwrap_or(0.0)],
                };
                self.camera_run_plan(cam, vec![stop], PlanPurpose::Mark(i));
            }
            Mount::Overhead => {
                // one fresh picture, then every mark is looked for in it
                if self.camera.overlays[0].is_none() || !self.camera.pnc.marks.iter().any(|m| m.status != MarkStatus::Waiting) {
                    let seq = self.camera.latest(cam).map(|f| f.seq).unwrap_or(0);
                    self.camera.pending.push((cam, seq));
                    self.camera.pnc.message = Some((tr("Acquisizione in corso…").into(), false));
                    return;
                }
                self.cam_pnc_look(i);
            }
        }
    }

    /// Each frame while searching with the overhead camera: once the picture is in, look.
    pub fn cam_pnc_tick(&mut self) {
        if !self.camera.pnc.running || self.camera.plan.is_some() {
            return;
        }
        if self.cam_pnc_camera().is_some_and(|c| c.1 == Mount::Overhead) && self.camera.pending.is_empty() && let Some(&i) = self.camera.pnc.queue.first() {
            self.cam_pnc_look(i);
        }
    }

    /// Look for mark `i` in the overlay the search's camera fills.
    pub fn cam_pnc_look(&mut self, i: usize) {
        self.cam_pnc_look_reach(i, 1.0);
    }

    fn cam_pnc_look_reach(&mut self, i: usize, reach: f64) {
        let Some((_, mount)) = self.cam_pnc_camera() else { return };
        let at = self.cam_pnc_expected(i);
        let (size, light) = (self.camera.pnc.marks[i].size, self.camera.pnc.light_marks);
        let got = match &self.camera.overlays[mount.index()] {
            Some(o) => find_in_overlay(o, at, size, light, reach),
            None => Err(()),
        };
        let p = &mut self.camera.pnc;
        match got {
            Ok(Some(c)) => {
                p.marks[i].status = MarkStatus::Found(c);
                p.queue.retain(|&k| k != i);
                p.message = None;
                if p.running {
                    self.cam_pnc_next();
                } else {
                    self.cam_pnc_finish();
                }
            }
            Ok(None) => self.cam_pnc_mark_failed(i),
            Err(()) => {
                p.marks[i].status = MarkStatus::OutOfReach;
                p.running = false;
                p.message = Some((trf("Il segno {} è fuori portata della telecamera", &[&(i + 1).to_string()]), true));
            }
        }
    }

    pub fn cam_pnc_mark_failed(&mut self, i: usize) {
        let p = &mut self.camera.pnc;
        if let Some(m) = p.marks.get_mut(i) {
            m.status = MarkStatus::NotFound;
        }
        p.running = false;
        p.message = Some((trf("Segno {} non trovato", &[&(i + 1).to_string()]), true));
    }

    /// Cerca qui: look again for the mark that wasn't found, further round, where the camera is now.
    pub fn cam_pnc_search_here(&mut self) {
        let Some(i) = self.camera.pnc.marks.iter().position(|m| matches!(m.status, MarkStatus::NotFound | MarkStatus::OutOfReach)) else { return };
        if let Some((cam, Mount::Head)) = self.cam_pnc_camera() {
            // a picture where the head is now, then the wider look
            if let Some(h) = self.head_design() {
                self.camera.pnc.running = true;
                self.camera_run_plan(cam, vec![h], PlanPurpose::Mark(i));
                return;
            }
        }
        self.camera.pnc.running = true;
        self.cam_pnc_look_reach(i, SEARCH_HERE_FACTOR);
    }

    /// Salta: leave the missing mark out and go on (three marks must remain).
    pub fn cam_pnc_skip(&mut self) {
        let Some(i) = self.camera.pnc.marks.iter().position(|m| matches!(m.status, MarkStatus::NotFound | MarkStatus::OutOfReach)) else { return };
        let left = self.camera.pnc.marks.iter().filter(|m| m.status != MarkStatus::Skipped).count();
        if left <= 3 {
            self.camera.pnc.message = Some((tr("Servono almeno 3 segni").into(), true));
            return;
        }
        self.camera.pnc.marks[i].status = MarkStatus::Skipped;
        self.camera.pnc.queue.retain(|&k| k != i);
        self.camera.pnc.running = true;
        self.cam_pnc_next();
    }

    pub fn cam_pnc_stop(&mut self) {
        self.camera.pnc.running = false;
        self.camera.pnc.queue.clear();
        self.camera_stop_plan();
    }

    /// Every mark looked for: fit, and apply it when every mark matches.
    fn cam_pnc_finish(&mut self) {
        let mode = self.camera.pnc.mode.unwrap_or(FitMode::Auto);
        let f = best_fit(&self.camera.pnc.marks, mode);
        let p = &mut self.camera.pnc;
        let Some(f) = f else {
            p.message = Some((tr("Servono almeno 3 segni").into(), true));
            return;
        };
        let found = f.residuals.len();
        let bad = f.residuals.iter().filter(|r| r.1 > MATCH_TOL_MM).max_by(|a, b| a.1.total_cmp(&b.1)).copied();
        let total = p.marks.iter().filter(|m| m.status != MarkStatus::Skipped).count();
        p.fit = Some(f.clone());
        match bad {
            Some((i, d)) => {
                p.message = Some((trf("Il segno {} non corrisponde agli altri: è spostato di {} mm", &[&(i + 1).to_string(), &format!("{d:.2}")]), true));
            }
            None if found == total => {
                self.cam_pnc_apply();
                self.camera.pnc.message = Some((trf("Trovati tutti i {} segni. L'allineamento è applicato.", &[&found.to_string()]), false));
            }
            None => {
                p.message = Some((trf("Trovati {} segni su {}: controlla e premi Applica", &[&found.to_string(), &total.to_string()]), false));
            }
        }
    }

    pub fn cam_pnc_apply(&mut self) {
        let Some(f) = self.camera.pnc.fit.clone() else { return };
        self.pnc.a = None;
        self.pnc.b = None;
        self.pnc.affine = Some(f.m);
        self.pnc.fit = Some(true);
        self.camera.pnc.applied = true;
        self.status = tr("Stampa e taglia con la telecamera attivo").into();
    }

    pub fn cam_pnc_reset(&mut self) {
        self.pnc.affine = None;
        if self.pnc.a.is_none() {
            self.pnc.fit = None;
        }
        let p = &mut self.camera.pnc;
        p.applied = false;
        p.fit = None;
        p.running = false;
        p.queue.clear();
        p.message = None;
        for m in &mut p.marks {
            m.status = MarkStatus::Waiting;
        }
    }

    /// Sposta laser al segno: the head (not firing) to where the camera found the selected mark.
    pub fn cam_pnc_goto(&mut self) {
        let Some(i) = self.camera.pnc.selected else { return };
        if let Some(MarkStatus::Found(p)) = self.camera.pnc.marks.get(i).map(|m| m.status) {
            let m = crate::lasertools::machine_to_design(self, p);
            self.jog_to_laser_point(m);
        }
    }
}

fn mode_label(m: FitMode) -> &'static str {
    match m {
        FitMode::Auto => tr("Automatico (consigliato)"),
        FitMode::KeepSize => tr("Mantieni le dimensioni"),
        FitMode::Even => tr("Ridimensiona uniformemente"),
        FitMode::Stretch => tr("Ridimensiona e stira"),
    }
}

fn mode_done(m: FitMode) -> &'static str {
    match m {
        FitMode::Auto | FitMode::Even => tr("ridimensionato uniformemente"),
        FitMode::KeepSize => tr("dimensioni mantenute"),
        FitMode::Stretch => tr("ridimensionato e stirato"),
    }
}

// ------------------------------------------------------------------ the panel and the canvas

pub fn panel(app: &mut RayEtch, ui: &mut egui::Ui) {
    app.cam_pnc_refresh();
    let dim = crate::theme::p().text_dim;
    let red = Color32::from_rgb(220, 80, 80);
    let orange = Color32::from_rgb(220, 150, 60);
    if app.camera.pnc.applied {
        egui::Frame::new().fill(Color32::from_rgb(40, 120, 60)).corner_radius(4).inner_margin(egui::Margin::same(6)).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                ui.label(RichText::new(tr("Stampa e taglia è attivo")).color(Color32::WHITE).strong());
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.button(tr("Reimposta")).clicked() {
                        app.cam_pnc_reset();
                    }
                });
            });
        });
        ui.add_space(4.0);
    }
    // the mark layer
    ui.horizontal(|ui| {
        ui.label(tr("Livello dei segni"));
        let cur = app.camera.pnc.layer.map(crate::model::layer_name).unwrap_or_else(|| tr("(nessuno)").into());
        let mut used: Vec<usize> = app.doc.shapes.iter().map(|s| s.layer).collect();
        used.sort();
        used.dedup();
        egui::ComboBox::from_id_salt("pnc_layer").selected_text(cur).show_ui(ui, |ui| {
            for l in used {
                if ui.selectable_label(app.camera.pnc.layer == Some(l), crate::model::layer_name(l)).clicked() {
                    app.camera.pnc.layer = Some(l);
                    app.camera.pnc.layer_chosen = true;
                    app.camera.pnc.marks.clear();
                }
            }
        });
    });
    // the mark layer's output goes off so the marks aren't cut
    if let Some(l) = app.camera.pnc.layer
        && l < app.doc.layers.len()
        && app.doc.layers[l].output
    {
        ui.horizontal_wrapped(|ui| {
            ui.label(RichText::new(trf("Il livello {} è impostato per l'uscita: i segni verrebbero tagliati", &[&crate::model::layer_name(l)])).color(orange));
            if ui.small_button(tr("Disattiva uscita")).clicked() {
                app.checkpoint_now();
                app.doc.layers[l].output = false;
                app.dirty = true;
            }
        });
    }
    ui.checkbox(&mut app.camera.pnc.light_marks, tr("Segni chiari su materiale scuro"));
    ui.add_space(4.0);
    // the list
    let marks = app.camera.pnc.marks.clone();
    let fit = app.camera.pnc.fit.clone();
    egui::Grid::new("pnc_marks").num_columns(5).striped(true).spacing([10.0, 2.0]).show(ui, |ui| {
        for h in ["#", tr("Segno"), "X", "Y", tr("Stato")] {
            ui.label(RichText::new(h).strong());
        }
        ui.end_row();
        for (i, m) in marks.iter().enumerate() {
            let sel = app.camera.pnc.selected == Some(i);
            if ui.selectable_label(sel, format!("{}", i + 1)).clicked() {
                app.camera.pnc.selected = if sel { None } else { Some(i) };
                app.selection = vec![m.id];
            }
            ui.label(format!("{} {:.1} mm", m.kind.label(), m.size));
            ui.label(format!("{:.2}", m.centre[0]));
            ui.label(format!("{:.2}", m.centre[1]));
            let (t, c) = match m.status {
                MarkStatus::Waiting => ("—".to_string(), dim),
                MarkStatus::Found(_) => {
                    let off = fit.as_ref().and_then(|f| f.residuals.iter().find(|r| r.0 == i)).map(|r| r.1);
                    (match off {
                        Some(d) => trf("Trovato ({} mm)", &[&format!("{d:.2}")]),
                        None => tr("Trovato").into(),
                    }, Color32::from_rgb(60, 190, 90))
                }
                MarkStatus::NotFound => (tr("Non trovato").into(), red),
                MarkStatus::Skipped => (tr("Saltato").into(), dim),
                MarkStatus::OutOfReach => (tr("Fuori portata").into(), orange),
            };
            let r = ui.label(RichText::new(t).color(c));
            if let MarkStatus::Found(p) = m.status {
                r.on_hover_text(trf("Trovato in X {} Y {}", &[&format!("{:.2}", p[0]), &format!("{:.2}", p[1])]));
            }
            ui.end_row();
        }
    });
    ui.add_space(4.0);
    if let Some(e) = app.cam_pnc_problem() {
        ui.label(RichText::new(e).color(red));
    } else if !app.camera.pnc.running && !app.camera.pnc.applied {
        let first = app.camera.pnc.selected.unwrap_or(0) + 1;
        if app.cam_pnc_camera().is_some_and(|c| c.1 == Mount::Head) {
            ui.label(RichText::new(trf("Porta la testa sopra il segno {}", &[&first.to_string()])).color(Color32::from_rgb(230, 200, 40)));
        }
    }
    ui.horizontal_wrapped(|ui| {
        let running = app.camera.pnc.running;
        if ui.add_enabled(!running && app.cam_pnc_problem().is_none(), egui::Button::new(tr("Trova segni"))).clicked() {
            app.cam_pnc_find();
        }
        let missing = app.camera.pnc.marks.iter().any(|m| matches!(m.status, MarkStatus::NotFound | MarkStatus::OutOfReach));
        if ui.add_enabled(!running && missing, egui::Button::new(tr("Cerca qui"))).clicked() {
            app.cam_pnc_search_here();
        }
        if ui.add_enabled(!running && missing, egui::Button::new(tr("Salta"))).clicked() {
            app.cam_pnc_skip();
        }
        if ui.add_enabled(running, egui::Button::new(tr("Ferma"))).clicked() {
            app.cam_pnc_stop();
        }
    });
    ui.add_space(4.0);
    ui.label(RichText::new(tr("Adatta il lavoro al foglio")).strong());
    let mut mode = app.camera.pnc.mode.unwrap_or(FitMode::Auto);
    let before = mode;
    egui::ComboBox::from_id_salt("pnc_mode").selected_text(mode_label(mode)).show_ui(ui, |ui| {
        for m in [FitMode::Auto, FitMode::KeepSize, FitMode::Even, FitMode::Stretch] {
            ui.selectable_value(&mut mode, m, mode_label(m));
        }
    });
    if mode != before {
        app.camera.pnc.mode = Some(mode);
        if app.camera.pnc.fit.is_some() {
            app.camera.pnc.fit = best_fit(&app.camera.pnc.marks, mode);
            if app.camera.pnc.applied {
                app.cam_pnc_apply();
            }
        }
    }
    if let Some(f) = &app.camera.pnc.fit {
        ui.label(trf("{} segni allineati entro {} mm, {}", &[&f.residuals.len().to_string(), &format!("{:.2}", f.max), &mode_done(f.mode)]));
    }
    if let Some((m, bad)) = &app.camera.pnc.message {
        ui.label(RichText::new(m).color(if *bad { red } else { Color32::from_rgb(60, 190, 90) }));
    }
    ui.horizontal_wrapped(|ui| {
        if ui.add_enabled(app.camera.pnc.fit.is_some() && !app.camera.pnc.applied, egui::Button::new(tr("Applica"))).clicked() {
            app.cam_pnc_apply();
        }
        let found_sel = app.camera.pnc.selected.and_then(|i| app.camera.pnc.marks.get(i)).is_some_and(|m| matches!(m.status, MarkStatus::Found(_)));
        if ui.add_enabled(app.camera.pnc.applied && found_sel && app.connected.is_some(), egui::Button::new(tr("Sposta laser al segno"))).clicked() {
            app.cam_pnc_goto();
        }
        if ui.button(tr("Reimposta")).clicked() {
            app.cam_pnc_reset();
        }
        ui.toggle_value(&mut app.camera.pnc.advanced, tr("Avanzate"));
    });
    if app.camera.pnc.advanced
        && let Some(f) = &app.camera.pnc.fit
    {
        egui::Frame::new().fill(crate::theme::p().field).corner_radius(4).inner_margin(egui::Margin::same(6)).show(ui, |ui| {
            ui.label(trf("Errore complessivo (RMS): {} mm", &[&format!("{:.3}", f.rms)]));
            ui.label(trf("Scala: X {} %, Y {} %", &[&format!("{:.3}", f.scale[0] * 100.0), &format!("{:.3}", f.scale[1] * 100.0)]));
            ui.label(trf("Rotazione: {}°", &[&format!("{:.3}", f.rotation)]));
            for (i, d) in &f.residuals {
                ui.label(trf("Segno {}: {} mm dall'allineamento", &[&(i + 1).to_string(), &format!("{d:.3}")]));
            }
        });
    }
    // Vista telecamera: the overlay round the selected mark
    if let Some(i) = app.camera.pnc.selected
        && let Some(m) = app.camera.pnc.marks.get(i).cloned()
        && let Some((_, mount)) = app.cam_pnc_camera()
        && let Some(o) = &app.camera.overlays[mount.index()]
        && let Some(t) = &o.tex
    {
        ui.add_space(4.0);
        ui.label(RichText::new(tr("Vista telecamera")).strong());
        let at = match m.status {
            MarkStatus::Found(p) => p,
            _ => m.centre,
        };
        let r = (m.size * SEARCH_SIZES).max(SEARCH_MIN_MM);
        let uv = egui::Rect::from_min_max(egui::pos2(((at[0] - r) / o.bed[0]) as f32, ((o.bed[1] - at[1] - r) / o.bed[1]) as f32), egui::pos2(((at[0] + r) / o.bed[0]) as f32, ((o.bed[1] - at[1] + r) / o.bed[1]) as f32));
        let side = ui.available_width().min(220.0);
        let (rect, _) = ui.allocate_exact_size(vec2(side, side), egui::Sense::hover());
        ui.painter().image(t.id(), rect, uv, Color32::WHITE);
        if let MarkStatus::Found(_) = m.status {
            let px = (m.size / (2.0 * r)) as f32 * side;
            ui.painter().circle_stroke(rect.center(), px / 2.0, Stroke::new(2.0, Color32::from_rgb(60, 220, 90)));
        }
        if ui.add_enabled(app.camera.pnc.fit.is_some() || matches!(m.status, MarkStatus::Waiting | MarkStatus::NotFound), egui::Button::new(tr("Trova segno nella vista"))).clicked() {
            app.cam_pnc_look(i);
        }
    }
    if !app.camera.pnc.marks.is_empty() {
        ui.add_space(4.0);
        ui.label(RichText::new(tr("Stampa al 100 %. Quattro segni vicino agli angoli del foglio danno l'allineamento migliore.")).color(dim));
    }
}

/// While the panel is open: every mark outlined in orange with its number (green once fitted).
pub fn draw_marks(app: &RayEtch, painter: &egui::Painter, xf: &crate::canvas::Xf) {
    let p = &app.camera.pnc;
    for (i, m) in p.marks.iter().enumerate() {
        let used = p.applied && p.fit.as_ref().is_some_and(|f| f.residuals.iter().any(|r| r.0 == i));
        let col = if used { Color32::from_rgb(60, 200, 90) } else { Color32::from_rgb(240, 140, 30) };
        let sel = p.selected == Some(i);
        let c = xf.to_screen(m.centre);
        let r = (m.size / 2.0) as f32 * xf.zoom + 3.0;
        let st = Stroke::new(if sel { 3.0 } else { 1.5 }, col);
        match m.kind {
            MarkKind::Square => {
                painter.rect_stroke(egui::Rect::from_center_size(c, vec2(r * 2.0, r * 2.0)), 0.0, st, egui::StrokeKind::Outside);
            }
            _ => {
                painter.circle_stroke(c, r, st);
            }
        }
        if sel {
            painter.circle_filled(c, r, col.gamma_multiply(0.25));
        }
        painter.text(c + vec2(r + 3.0, -r - 3.0), egui::Align2::LEFT_BOTTOM, format!("{}", i + 1), egui::FontId::proportional(13.0), col);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fits_recover_turn_scale_and_stretch() {
        let design = [[10.0, 10.0], [190.0, 12.0], [185.0, 140.0], [12.0, 138.0]];
        let truth = [1.01 * 0.9998, -0.02, 5.0, 0.02, 1.01 * 0.9998, -3.0];
        let marks: Vec<Mark> = design.iter().enumerate().map(|(i, d)| Mark { id: i as u64, kind: MarkKind::Circle, centre: *d, size: 5.0, status: MarkStatus::Found(map(&truth, *d)) }).collect();
        let f = best_fit(&marks, FitMode::Auto).unwrap();
        assert!(f.max < 1e-6, "{f:?}");
        assert_eq!(f.mode, FitMode::Even);
        let stretch = [1.02, 0.0, 1.0, 0.0, 0.98, 2.0];
        let marks2: Vec<Mark> = marks.iter().map(|m| Mark { status: MarkStatus::Found(map(&stretch, m.centre)), ..m.clone() }).collect();
        assert_eq!(best_fit(&marks2, FitMode::Auto).unwrap().mode, FitMode::Stretch);
        let keep = [0.0f64.cos(), 0.0, 3.0, 0.0, 1.0, 4.0];
        let marks3: Vec<Mark> = marks.iter().map(|m| Mark { status: MarkStatus::Found(map(&keep, m.centre)), ..m.clone() }).collect();
        assert_eq!(best_fit(&marks3, FitMode::Auto).unwrap().mode, FitMode::KeepSize);
    }

    #[test]
    fn a_dark_dot_is_found_in_the_overlay() {
        let mut o = Overlay::new(100.0, 100.0, 1000);
        let k = o.k;
        for y in 0..o.h {
            for x in 0..o.w {
                let (bx, by) = ((x as f64 + 0.5) / k, 100.0 - (y as f64 + 0.5) / k);
                let dark = (bx - 42.0).hypot(by - 61.0) < 2.5;
                let i = (y * o.w + x) * 4;
                let v = if dark { 20 } else { 230 };
                o.rgba[i..i + 4].copy_from_slice(&[v, v, v, 255]);
            }
        }
        let c = find_in_overlay(&o, [40.0, 60.0], 5.0, false, 1.0).unwrap().unwrap();
        assert!((c[0] - 42.0).abs() < 0.2 && (c[1] - 61.0).abs() < 0.2, "{c:?}");
        assert!(find_in_overlay(&o, [40.0, 60.0], 12.0, false, 1.0).unwrap().is_none());
        assert!(otsu(&[10, 10, 10, 200, 200, 200]) > 10);
    }

    #[test]
    fn circles_squares_and_donuts_are_told_apart() {
        let ring = |r: f64, c: [f64; 2]| Polyline { pts: (0..64).map(|i| { let t = i as f64 / 64.0 * std::f64::consts::TAU; [c[0] + r * t.cos(), c[1] + r * t.sin()] }).collect(), closed: true };
        let circle = Shape::new(0, Geometry::Path { subpaths: vec![ring(2.5, [10.0, 10.0])] }, 3, 0.0, 0.0);
        assert_eq!(classify(&circle).0, MarkKind::Circle);
        let donut = Shape::new(0, Geometry::Path { subpaths: vec![ring(2.5, [10.0, 10.0]), ring(1.5, [10.0, 10.0])] }, 3, 0.0, 0.0);
        assert_eq!(classify(&donut).0, MarkKind::Donut);
        let sq = Shape::new(0, Geometry::Path { subpaths: vec![Polyline { pts: vec![[0.0, 0.0], [5.0, 0.0], [5.0, 5.0], [0.0, 5.0]], closed: true }] }, 3, 0.0, 0.0);
        let (k, c, s) = classify(&sq);
        assert_eq!(k, MarkKind::Square);
        assert_eq!((c, s), ([2.5, 2.5], 5.0));
    }
}
