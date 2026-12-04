//! "Traccia immagine" (reference pictures 43 and 44): a large preview of the picture with what
//! will be traced shown in magenta, and the original's controls:
//! - Taglio esterno and Soglia: the pixels traced are those at least as bright as Taglio esterno
//!   and darker than Soglia, so a band of greys can be traced on its own.
//! - Traccia trasparenza: trace the picture's shape, everything that isn't the white background
//!   (RayEtch keeps pictures as grey on white, so the background stands for the transparent part).
//! - Traccia della linea centrale: single lines along the middle of the strokes (thinning), for
//!   engraving or cutting a drawing with one pass instead of its outline.
//! - Traccia schizzo: pixels darker than their surroundings (a local threshold), so the pencil
//!   lines of a sketch with uneven shading come out clean.
//! - Elimina l'immagine dopo la traccia.
//! - Ignora meno di (pixels), Smussatura (rounds the pixel steps) and Ottimizza (drops points that
//!   bend the line less than this many pixels).
//! - Dissolvenza immagine (fades the picture behind the trace), Mostra punti (the traced lines'
//!   points) and Cancella limite. Dragging on the preview draws a limit: only what lies inside is
//!   traced.
//!
//! The preview works on a copy of at most PREVIEW_PIXELS pixels; OK traces the picture's own
//! pixels. The settings are kept for the next use.

use crate::app::RayEtch;
use crate::i18n::{tr, trf};
use crate::model::{Geometry, P2, Polyline, Shape};
use eframe::egui::{self, Color32, Pos2, Rect, Sense, Stroke, pos2, vec2};

/// Pixels of the working copy the preview is made from.
const PREVIEW_PIXELS: usize = 1_000_000;
/// The preview's box in the window (points).
const PREVIEW_BOX: egui::Vec2 = egui::Vec2::new(1060.0, 520.0);
/// Most points drawn by Mostra punti.
const MAX_SHOWN_POINTS: usize = 80_000;
/// Pixels at or above this grey are the background for Traccia trasparenza.
const BACKGROUND: u8 = 250;
/// The traced pixels in the preview, as the original shows them.
const TRACE_COLOR: Color32 = Color32::from_rgb(255, 0, 255);

/// The window's settings, kept between uses (the original keeps them too).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TraceParams {
    pub cutoff: u8,
    pub threshold: u8,
    pub transparency: bool,
    pub centerline: bool,
    pub sketch: bool,
    pub delete_after: bool,
    pub ignore: u32,
    pub smoothing: f64,
    pub optimize: f64,
}

impl Default for TraceParams {
    /// Reference picture 43: Ignora meno di 2, Smussatura 1.000, Ottimizza 0.2.
    fn default() -> Self {
        TraceParams { cutoff: 0, threshold: 128, transparency: false, centerline: false, sketch: false, delete_after: false, ignore: 2, smoothing: 1.0, optimize: 0.2 }
    }
}

/// A grey picture to trace: `w` × `h` pixels, and its transparency when it has one.
struct Gray {
    w: usize,
    h: usize,
    px: Vec<u8>,
    alpha: Option<Vec<u8>>,
}

impl Gray {
    /// A copy at most `max` pixels, each the mean of the pixels it covers.
    fn shrunk(&self, max: usize) -> (Gray, f64) {
        let f = ((self.w * self.h) as f64 / max as f64).sqrt().max(1.0);
        if f <= 1.0 {
            return (Gray { w: self.w, h: self.h, px: self.px.clone(), alpha: self.alpha.clone() }, 1.0);
        }
        let (nw, nh) = (((self.w as f64 / f).round() as usize).max(1), ((self.h as f64 / f).round() as usize).max(1));
        let mut px = Vec::with_capacity(nw * nh);
        let mut alpha: Option<Vec<u8>> = self.alpha.as_ref().map(|_| Vec::with_capacity(nw * nh));
        for y in 0..nh {
            let (y0, y1) = ((y as f64 * f) as usize, (((y + 1) as f64 * f) as usize).clamp(1, self.h));
            for x in 0..nw {
                let (x0, x1) = ((x as f64 * f) as usize, (((x + 1) as f64 * f) as usize).clamp(1, self.w));
                let (mut sum, mut asum, mut n) = (0u32, 0u32, 0u32);
                for yy in y0..y1.max(y0 + 1).min(self.h) {
                    for xx in x0..x1.max(x0 + 1).min(self.w) {
                        sum += self.px[yy * self.w + xx] as u32;
                        asum += self.alpha.as_ref().map_or(255, |a| a[yy * self.w + xx] as u32);
                        n += 1;
                    }
                }
                px.push((sum / n.max(1)) as u8);
                if let Some(a) = alpha.as_mut() {
                    a.push((asum / n.max(1)) as u8);
                }
            }
        }
        (Gray { w: nw, h: nh, px, alpha }, self.w as f64 / nw as f64)
    }
}

/// Which pixels are traced. `limit` is the part of the picture (0..1) to trace, if any.
fn mask(g: &Gray, p: &TraceParams, limit: Option<Rect>) -> Vec<bool> {
    let (w, h) = (g.w, g.h);
    let mut m = vec![false; w * h];
    // Traccia schizzo: darker than the mean of the square around it by a margin set by Soglia
    let local = if p.sketch && !p.transparency { Some(box_mean(&g.px, w, h, (w.max(h) / 150).max(3))) } else { None };
    let margin = (255.0 - p.threshold as f64) / 12.0;
    for y in 0..h {
        for x in 0..w {
            if let Some(l) = limit
                && !l.contains(pos2((x as f32 + 0.5) / w as f32, (y as f32 + 0.5) / h as f32))
            {
                continue;
            }
            let v = g.px[y * w + x];
            m[y * w + x] = if p.transparency {
                // the picture's own transparency when it has one, else what isn't white background
                match &g.alpha {
                    Some(a) => a[y * w + x] >= crate::model::SOLID_ALPHA,
                    None => v < BACKGROUND,
                }
            } else if let Some(l) = &local {
                (v as f64) < l[y * w + x] - margin && v < BACKGROUND
            } else {
                v >= p.cutoff && v < p.threshold
            };
        }
    }
    if p.centerline {
        thin(&mut m, w, h);
    }
    m
}

/// Mean of the (2r+1)² square around each pixel, by a summed-area table.
fn box_mean(px: &[u8], w: usize, h: usize, r: usize) -> Vec<f64> {
    let mut sat = vec![0u64; (w + 1) * (h + 1)];
    for y in 0..h {
        let mut row = 0u64;
        for x in 0..w {
            row += px[y * w + x] as u64;
            sat[(y + 1) * (w + 1) + x + 1] = sat[y * (w + 1) + x + 1] + row;
        }
    }
    let mut out = vec![0.0; w * h];
    for y in 0..h {
        let (y0, y1) = (y.saturating_sub(r), (y + r + 1).min(h));
        for x in 0..w {
            let (x0, x1) = (x.saturating_sub(r), (x + r + 1).min(w));
            let s = sat[y1 * (w + 1) + x1] + sat[y0 * (w + 1) + x0] - sat[y0 * (w + 1) + x1] - sat[y1 * (w + 1) + x0];
            out[y * w + x] = s as f64 / ((y1 - y0) * (x1 - x0)) as f64;
        }
    }
    out
}

/// Zhang–Suen thinning: the traced strokes reduced to one-pixel lines along their middle.
fn thin(m: &mut [bool], w: usize, h: usize) {
    if w < 3 || h < 3 {
        return;
    }
    let at = |m: &[bool], x: isize, y: isize| x >= 0 && y >= 0 && (x as usize) < w && (y as usize) < h && m[y as usize * w + x as usize];
    loop {
        let mut changed = false;
        for step in 0..2 {
            let mut gone = Vec::new();
            for y in 0..h as isize {
                for x in 0..w as isize {
                    if !at(m, x, y) {
                        continue;
                    }
                    // neighbours p2..p9 clockwise from the top
                    let n = [at(m, x, y - 1), at(m, x + 1, y - 1), at(m, x + 1, y), at(m, x + 1, y + 1), at(m, x, y + 1), at(m, x - 1, y + 1), at(m, x - 1, y), at(m, x - 1, y - 1)];
                    let b = n.iter().filter(|v| **v).count();
                    if !(2..=6).contains(&b) {
                        continue;
                    }
                    let a = (0..8).filter(|i| !n[*i] && n[(i + 1) % 8]).count();
                    if a != 1 {
                        continue;
                    }
                    let ok = if step == 0 { !(n[0] && n[2] && n[4]) && !(n[2] && n[4] && n[6]) } else { !(n[0] && n[2] && n[6]) && !(n[0] && n[4] && n[6]) };
                    if ok {
                        gone.push(y as usize * w + x as usize);
                    }
                }
            }
            changed |= !gone.is_empty();
            for i in gone {
                m[i] = false;
            }
        }
        if !changed {
            break;
        }
    }
}

/// One traced line in pixel units (x right, y down).
struct TracedLine {
    pts: Vec<(f64, f64)>,
    closed: bool,
}

/// The one-pixel lines of a thinned mask, chained into polylines through pixel centres.
fn chain_skeleton(m: &[bool], w: usize, h: usize) -> Vec<TracedLine> {
    let on = |x: isize, y: isize| x >= 0 && y >= 0 && (x as usize) < w && (y as usize) < h && m[y as usize * w + x as usize];
    let nbrs = |x: isize, y: isize| -> Vec<(isize, isize)> {
        let mut v = Vec::new();
        for (dx, dy) in [(0, -1), (1, 0), (0, 1), (-1, 0), (1, -1), (1, 1), (-1, 1), (-1, -1)] {
            if on(x + dx, y + dy) {
                v.push((x + dx, y + dy));
            }
        }
        v
    };
    let mut used = std::collections::HashSet::new();
    let key = |a: (isize, isize), b: (isize, isize)| if a <= b { (a, b) } else { (b, a) };
    let mut lines = Vec::new();
    let walk = |start: (isize, isize), next: (isize, isize), used: &mut std::collections::HashSet<((isize, isize), (isize, isize))>| -> Vec<(isize, isize)> {
        let mut path = vec![start, next];
        used.insert(key(start, next));
        let mut cur = next;
        loop {
            let n = nbrs(cur.0, cur.1);
            if n.len() != 2 {
                break;
            }
            let Some(&nx) = n.iter().find(|q| !used.contains(&key(cur, **q))) else { break };
            used.insert(key(cur, nx));
            path.push(nx);
            cur = nx;
            if cur == start {
                break;
            }
        }
        path
    };
    // from the ends and the crossings first
    for y in 0..h as isize {
        for x in 0..w as isize {
            if !on(x, y) {
                continue;
            }
            let n = nbrs(x, y);
            if n.len() == 2 {
                continue;
            }
            for q in n {
                if !used.contains(&key((x, y), q)) {
                    let p = walk((x, y), q, &mut used);
                    lines.push(TracedLine { pts: p.iter().map(|(a, b)| (*a as f64 + 0.5, *b as f64 + 0.5)).collect(), closed: false });
                }
            }
        }
    }
    // what is left are rings
    for y in 0..h as isize {
        for x in 0..w as isize {
            if !on(x, y) {
                continue;
            }
            for q in nbrs(x, y) {
                if !used.contains(&key((x, y), q)) {
                    let p = walk((x, y), q, &mut used);
                    let closed = p.first() == p.last();
                    lines.push(TracedLine { pts: p.iter().map(|(a, b)| (*a as f64 + 0.5, *b as f64 + 0.5)).collect(), closed });
                }
            }
        }
    }
    lines
}

/// Round the pixel steps: `amount` 0..2, each pass moves every point toward its neighbours' middle.
fn smooth(pts: &mut Vec<(f64, f64)>, closed: bool, amount: f64) {
    if amount <= 0.0 || pts.len() < 3 {
        return;
    }
    let passes = amount.ceil() as usize;
    for k in 0..passes {
        let t = if k + 1 == passes && amount.fract() > 0.0 { amount.fract() } else { 1.0 } * 0.5;
        let n = pts.len();
        let src = pts.clone();
        for i in 0..n {
            if !closed && (i == 0 || i + 1 == n) {
                continue;
            }
            let (a, b, c) = (src[(i + n - 1) % n], src[i], src[(i + 1) % n]);
            let mid = ((a.0 + c.0) / 2.0, (a.1 + c.1) / 2.0);
            pts[i] = (b.0 + t * (mid.0 - b.0), b.1 + t * (mid.1 - b.1));
        }
    }
}

/// Trace `g` with these settings: closed outlines, or open centre lines.
fn trace(g: &Gray, p: &TraceParams, limit: Option<Rect>) -> Vec<TracedLine> {
    let m = mask(g, p, limit);
    let mut lines: Vec<TracedLine> = if p.centerline {
        chain_skeleton(&m, g.w, g.h).into_iter().filter(|l| l.pts.len() as u32 > p.ignore.max(1)).collect()
    } else {
        let dark = |c: isize, r: isize| c >= 0 && r >= 0 && (c as usize) < g.w && (r as usize) < g.h && m[r as usize * g.w + c as usize];
        crate::editops::trace_loops(g.w, g.h, &dark)
            .into_iter()
            .filter(|lp| {
                // the loop's area in pixels (shoelace), to leave out specks
                let n = lp.len();
                let a: f64 = (0..n).map(|i| lp[i].0 * lp[(i + 1) % n].1 - lp[(i + 1) % n].0 * lp[i].1).sum::<f64>().abs() / 2.0;
                a >= p.ignore as f64
            })
            .map(|pts| TracedLine { pts, closed: true })
            .collect()
    };
    for l in lines.iter_mut() {
        smooth(&mut l.pts, l.closed, p.smoothing.clamp(0.0, 2.0));
        let pl = Polyline { pts: l.pts.iter().map(|(x, y)| [*x, *y]).collect(), closed: l.closed };
        l.pts = crate::editops::simplify(&pl, p.optimize.max(0.0)).pts.into_iter().map(|q| (q[0], q[1])).collect();
    }
    lines.retain(|l| l.pts.len() >= 2);
    lines
}

struct Preview {
    key: u64,
    tex: egui::TextureHandle,
    /// Mostra punti: the traced lines' points, in the picture's 0..1 coordinates
    points: Option<Vec<Pos2>>,
    lines: usize,
}

pub struct TraceWin {
    pub image: u64,
    p: TraceParams,
    fade: bool,
    show_points: bool,
    limit: Option<Rect>,
    drag_from: Option<Pos2>,
    preview: Option<Preview>,
    /// the working copy (its scale to the picture's pixels)
    small: Option<(Gray, f64)>,
}

impl TraceWin {
    pub fn new(ctx: &egui::Context, image: u64) -> TraceWin {
        let p = ctx.data(|d| d.get_temp::<TraceParams>(egui::Id::unique("trace_params"))).unwrap_or_default();
        TraceWin { image, p, fade: false, show_points: false, limit: None, drag_from: None, preview: None, small: None }
    }
}

fn picture(s: &Shape) -> Option<Gray> {
    let Geometry::Image { px_w, px_h, .. } = &s.geom else { return None };
    Some(Gray { w: *px_w as usize, h: *px_h as usize, px: s.shown_gray().into_owned(), alpha: s.image_alpha().map(|a| a.to_vec()) })
}

/// Trace the picture with these settings and add the lines as one shape on the current layer,
/// selected; the picture goes when asked. Returns how many lines.
pub fn apply(app: &mut RayEtch, image: u64, p: &TraceParams, limit: Option<Rect>) -> usize {
    let Some(s) = app.doc.find(image).cloned() else { return 0 };
    let Geometry::Image { w, h, .. } = &s.geom else { return 0 };
    let Some(g) = picture(&s) else { return 0 };
    let lines = trace(&g, p, limit);
    if lines.is_empty() {
        app.status = tr("Niente da tracciare con questa soglia.").into();
        return 0;
    }
    let (kx, ky) = (*w / g.w as f64, *h / g.h as f64);
    let paths: Vec<Polyline> = lines
        .iter()
        .map(|l| Polyline { pts: l.pts.iter().map(|(x, y)| -> P2 { s.to_world([-*w / 2.0 + x * kx, *h / 2.0 - y * ky]) }).collect(), closed: l.closed })
        .collect();
    let n = paths.len();
    app.checkpoint_now();
    let nid = app.doc.add_shape(Shape::new(0, Geometry::Path { subpaths: paths }, app.current_layer, 0.0, 0.0));
    if p.delete_after {
        app.doc.shapes.retain(|x| x.id != image);
    }
    app.selection = vec![nid];
    app.dirty = true;
    app.status = trf("Immagine tracciata: {} contorni", &[&n]);
    n
}

/// Draw the window; Some(it) while it stays open.
pub fn show(app: &mut RayEtch, ctx: &egui::Context, mut w: TraceWin) -> Option<TraceWin> {
    let Some(shape) = app.doc.find(w.image).cloned() else { return None };
    if w.small.is_none() {
        let g = picture(&shape)?;
        w.small = Some(g.shrunk(PREVIEW_PIXELS));
    }
    // the preview, made again only when a setting that shows in it changed
    let key = {
        use std::hash::{Hash, Hasher};
        let mut hs = std::collections::hash_map::DefaultHasher::new();
        format!("{:?}{:?}{}{}", w.p, w.limit, w.fade, w.show_points).hash(&mut hs);
        hs.finish()
    };
    if w.preview.as_ref().is_none_or(|p| p.key != key) {
        let (g, f) = w.small.as_ref().unwrap();
        let m = mask(g, &w.p, w.limit);
        let mut px = Vec::with_capacity(g.w * g.h);
        for (i, v) in g.px.iter().enumerate() {
            px.push(if m[i] {
                TRACE_COLOR
            } else {
                // Dissolvenza immagine: the picture faded toward white behind the trace
                let v = if w.fade { 255 - ((255 - *v as u32) / 4) as u8 } else { *v };
                Color32::from_gray(v)
            });
        }
        let tex = ctx.load_texture("trace_preview", egui::ColorImage::new([g.w, g.h], px), egui::TextureOptions::NEAREST);
        // the lines and their points, on the working copy (Ignora meno di scaled to it)
        let mut small_p = w.p;
        small_p.ignore = ((w.p.ignore as f64) / (f * f)).round() as u32;
        let (points, lines) = if w.show_points {
            let lines = trace(g, &small_p, w.limit);
            let mut pts = Vec::new();
            for l in &lines {
                for (x, y) in &l.pts {
                    if pts.len() < MAX_SHOWN_POINTS {
                        pts.push(pos2(*x as f32 / g.w as f32, *y as f32 / g.h as f32));
                    }
                }
            }
            (Some(pts), lines.len())
        } else {
            (None, 0)
        };
        w.preview = Some(Preview { key, tex, points, lines });
    }
    let mut open = true;
    let mut action: Option<bool> = None;
    let px_size = match &shape.geom {
        Geometry::Image { px_w, px_h, .. } => (*px_w, *px_h),
        _ => (0, 0),
    };
    crate::theme::centered(ctx, "trace_image", egui::Window::new(tr("Traccia immagine")).open(&mut open).resizable(false).collapsible(false)).show(ctx, |ui| {
        ui.set_width(PREVIEW_BOX.x);
        // ---- the preview; dragging on it draws the limit
        let (area, resp) = ui.allocate_exact_size(PREVIEW_BOX, Sense::drag());
        if let Some(p) = &w.preview {
            let s = p.tex.size_vec2();
            let k = (PREVIEW_BOX.x / s.x).min(PREVIEW_BOX.y / s.y);
            let r = Rect::from_center_size(area.center(), s * k);
            let painter = ui.painter_at(area);
            painter.rect_filled(r, 10.0, Color32::WHITE);
            egui::Image::new((p.tex.id(), s * k)).corner_radius(10.0).paint_at(ui, r);
            let to_screen = |u: Pos2| pos2(r.min.x + u.x * r.width(), r.min.y + u.y * r.height());
            let to_uv = |q: Pos2| pos2(((q.x - r.min.x) / r.width()).clamp(0.0, 1.0), ((q.y - r.min.y) / r.height()).clamp(0.0, 1.0));
            if let Some(pts) = &p.points {
                for q in pts {
                    painter.circle_filled(to_screen(*q), 1.3, Color32::from_rgb(0, 170, 60));
                }
            }
            if resp.drag_started()
                && let Some(q) = resp.interact_pointer_pos()
            {
                w.drag_from = Some(to_uv(q));
            }
            let mut shown_limit = w.limit;
            if let (Some(a), Some(q)) = (w.drag_from, resp.interact_pointer_pos()) {
                let lim = Rect::from_two_pos(a, to_uv(q));
                shown_limit = Some(lim);
                if resp.drag_stopped() {
                    w.drag_from = None;
                    if lim.width() > 0.01 && lim.height() > 0.01 {
                        w.limit = Some(lim);
                    }
                }
            }
            if let Some(l) = shown_limit {
                let sr = Rect::from_two_pos(to_screen(l.min), to_screen(l.max));
                let c = [sr.left_top(), sr.right_top(), sr.right_bottom(), sr.left_bottom(), sr.left_top()];
                painter.extend(egui::Shape::dashed_line(&c, Stroke::new(1.5, crate::theme::ACCENT), 5.0, 3.0));
            }
            if resp.hovered() {
                ui.ctx().set_cursor_icon(egui::CursorIcon::Crosshair);
            }
            let info = if p.points.is_some() { trf("{} x {} · {} linee", &[&px_size.0, &px_size.1, &p.lines]) } else { format!("{} x {}", px_size.0, px_size.1) };
            ui.label(egui::RichText::new(info).small().color(crate::theme::p().text_dim));
        }
        ui.separator();
        // ---- the settings, as the original lays them out
        let mut changed = false;
        egui::Grid::new("trace_grid").num_columns(5).spacing(vec2(10.0, 6.0)).show(ui, |ui| {
            ui.spacing_mut().interact_size.x = 56.0;
            ui.spacing_mut().slider_width = 360.0;
            let bands = !w.p.transparency && !w.p.sketch;
            ui.label(tr("Taglio esterno"));
            changed |= ui.add_enabled(bands, crate::i18n::dv(&mut w.p.cutoff).range(0..=255)).changed();
            changed |= ui.add_enabled(bands, egui::Slider::new(&mut w.p.cutoff, 0..=255).show_value(false)).changed();
            changed |= crate::panels::switch(ui, &mut w.p.transparency, tr("Traccia trasparenza")).changed();
            changed |= crate::panels::switch(ui, &mut w.p.centerline, tr("Traccia della linea centrale")).changed();
            ui.end_row();
            ui.label(tr("Soglia"));
            changed |= ui.add_enabled(!w.p.transparency, crate::i18n::dv(&mut w.p.threshold).range(0..=255)).changed();
            changed |= ui.add_enabled(!w.p.transparency, egui::Slider::new(&mut w.p.threshold, 0..=255).show_value(false)).changed();
            changed |= crate::panels::switch(ui, &mut w.p.sketch, tr("Traccia schizzo")).changed();
            changed |= crate::panels::switch(ui, &mut w.p.delete_after, tr("Elimina l'immagine dopo la traccia")).changed();
            ui.end_row();
        });
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            ui.spacing_mut().interact_size.x = 56.0;
            ui.label(tr("Ignora meno di"));
            changed |= ui.add(crate::i18n::dv(&mut w.p.ignore).range(0..=100000)).on_hover_text(tr("Le parti più piccole di questi pixel non vengono tracciate")).changed();
            ui.add_space(8.0);
            ui.label(tr("Smussatura"));
            changed |= ui.add(crate::i18n::dv(&mut w.p.smoothing).speed(0.01).range(0.0..=2.0).fixed_decimals(3)).on_hover_text(tr("Arrotonda i gradini dei pixel")).changed();
            ui.label(tr("Ottimizza"));
            changed |= ui.add(crate::i18n::dv(&mut w.p.optimize).speed(0.01).range(0.0..=10.0).fixed_decimals(1)).on_hover_text(tr("Toglie i punti che spostano la linea meno di questi pixel")).changed();
            ui.add_space(8.0);
            if ui.add(egui::Button::selectable(w.fade, tr("Dissolvenza immagine"))).clicked() {
                w.fade = !w.fade;
            }
            if ui.add(egui::Button::selectable(w.show_points, tr("Mostra punti"))).clicked() {
                w.show_points = !w.show_points;
            }
            if ui.add_enabled(w.limit.is_some(), egui::Button::new(tr("Cancella limite"))).on_hover_text(tr("Trascina sull'anteprima per tracciare solo una parte")).clicked() {
                w.limit = None;
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.add(egui::Button::new(egui::RichText::new(tr("OK")).strong()).min_size(vec2(90.0, 26.0))).clicked() {
                    action = Some(true);
                }
                if ui.add(egui::Button::new(crate::i18n::cancel()).min_size(vec2(90.0, 26.0))).clicked() {
                    action = Some(false);
                }
            });
        });
        if changed {
            ui.ctx().data_mut(|d| d.insert_temp(egui::Id::unique("trace_params"), w.p));
        }
    });
    if !open && action.is_none() {
        action = Some(false);
    }
    match action {
        Some(true) => {
            apply(app, w.image, &w.p, w.limit);
            None
        }
        Some(false) => None,
        None => Some(w),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A black ring on white: outlines give two loops; the centre line gives one line.
    fn ring() -> Gray {
        let (w, h) = (40usize, 40usize);
        let mut px = vec![255u8; w * h];
        for y in 0..h {
            for x in 0..w {
                let d = (((x as f64 - 19.5).powi(2) + (y as f64 - 19.5).powi(2)) as f64).sqrt();
                if (10.0..15.0).contains(&d) {
                    px[y * w + x] = 0;
                }
            }
        }
        Gray { w, h, px, alpha: None }
    }

    #[test]
    fn outlines_and_centre_line() {
        let g = ring();
        let p = TraceParams::default();
        let outlines = trace(&g, &p, None);
        assert_eq!(outlines.len(), 2, "outer and inner edge");
        assert!(outlines.iter().all(|l| l.closed));
        let c = trace(&g, &TraceParams { centerline: true, ..p }, None);
        assert!(!c.is_empty());
        // the centre line runs near radius 12.5
        let pts: Vec<&(f64, f64)> = c.iter().flat_map(|l| l.pts.iter()).collect();
        let mean: f64 = pts.iter().map(|(x, y)| ((x - 20.0).powi(2) + (y - 20.0).powi(2)).sqrt()).sum::<f64>() / pts.len() as f64;
        assert!((mean - 12.5).abs() < 1.5, "mean radius {mean}");
    }

    /// With a transparency, Traccia trasparenza follows it: a solid white square on a clear
    /// background is traced although it is as white as the background.
    #[test]
    fn transparency_follows_the_alpha() {
        let (w, h) = (20usize, 20usize);
        let px = vec![255u8; w * h];
        let alpha: Vec<u8> = (0..w * h).map(|i| if (5..15).contains(&(i % w)) && (5..15).contains(&(i / w)) { 255 } else { 0 }).collect();
        let g = Gray { w, h, px, alpha: Some(alpha) };
        let t = trace(&g, &TraceParams { transparency: true, smoothing: 0.0, ..Default::default() }, None);
        assert_eq!(t.len(), 1);
    }

    #[test]
    fn band_limit_and_transparency() {
        let g = ring();
        // a band that holds no grey of the ring traces nothing
        assert!(trace(&g, &TraceParams { cutoff: 100, threshold: 200, ..Default::default() }, None).is_empty());
        // a limit over the left half only: just the left part is traced
        let left = trace(&g, &TraceParams::default(), Some(Rect::from_min_max(pos2(0.0, 0.0), pos2(0.5, 1.0))));
        assert!(left.iter().flat_map(|l| l.pts.iter()).all(|(x, _)| *x <= 20.5));
        // transparency traces everything not white: the same ring
        assert_eq!(trace(&g, &TraceParams { transparency: true, ..Default::default() }, None).len(), 2);
    }
}
