//! The design canvas: workspace grid, rulers, shapes, selection and drawing tools.

use crate::app::{RayEtch, Drag, RightTab, Tool};
use crate::model::*;
use eframe::egui::{self, Color32, Pos2, Rect, Sense, Stroke, StrokeKind, Vec2, pos2, vec2};

const RULER: f32 = 20.0;

pub struct Xf {
    pub origin: Pos2,
    pub zoom: f32,
}

impl Xf {
    pub fn to_screen(&self, p: P2) -> Pos2 {
        pos2(self.origin.x + p[0] as f32 * self.zoom, self.origin.y - p[1] as f32 * self.zoom)
    }
    pub fn to_world(&self, s: Pos2) -> P2 {
        [((s.x - self.origin.x) / self.zoom) as f64, ((self.origin.y - s.y) / self.zoom) as f64]
    }
}

pub fn layer_color(i: usize) -> Color32 {
    let c = PALETTE[i.min(LAYER_COUNT - 1)];
    Color32::from_rgb(c[0], c[1], c[2])
}

/// Colour used to draw a layer on the canvas (layer 00 is black: drawn light on the dark theme).
pub fn display_color(i: usize) -> Color32 {
    // test cells (past the palette) are made with the 00 material setting
    if i == 0 || i >= LAYER_COUNT { crate::theme::p().layer0 } else { layer_color(i) }
}

/// Small-square rule from the original (EditWindow::drawGrid 0x1009fd344): the big squares are
/// "Visualizza spaziatura griglia" wide (GridSpacing, 10 mm) at every zoom; their tenths (eighths in
/// inches) stay hidden while a big square is at most 80 px wide on screen, then fade in from the page
/// colour towards halfway to the big-square grey, reached when t = (px - 60) / 120 = 1.
pub const GRID_MINOR_HIDE_PX: f32 = 80.0;
pub const GRID_FADE_START_PX: f32 = 60.0;
pub const GRID_FADE_RANGE_PX: f32 = 120.0;
/// Light theme: page 248 (GRID_MINOR_BASE), big squares 224 (GridShade default, Preferences ctor
/// 0x10098b514); the dark theme fades between its own page and big-square colours the same way.
#[allow(dead_code)]
pub const GRID_MINOR_BASE: f32 = 248.0;
#[allow(dead_code)]
pub const GRID_SHADE: f32 = 224.0;
/// RayEtch's own guard: when big squares would be closer than this on screen, every tenth is drawn.
pub const GRID_MIN_MAJOR_PX: f32 = 4.0;

fn minor_grid_color(major_px: f32) -> Option<Color32> {
    if major_px <= GRID_MINOR_HIDE_PX {
        return None;
    }
    let t = ((major_px - GRID_FADE_START_PX) / GRID_FADE_RANGE_PX).min(1.0);
    let pal = crate::theme::p();
    let (bg, big) = (pal.canvas_ws, pal.grid_major);
    let ch = |a: u8, b: u8| {
        let full = (a as f32 + b as f32) / 2.0;
        (a as f32 + (full - a as f32) * t).round() as u8
    };
    Some(Color32::from_rgb(ch(bg.r(), big.r()), ch(bg.g(), big.g()), ch(bg.b(), big.b())))
}

/// "Contrasto griglia" (Impostazioni > Unità e Griglie): Basso keeps the theme's grid colours,
/// Medio and Alto move them a quarter and a half of the way from the page towards the ink.
fn grid_contrast(app: &RayEtch, c: Color32) -> Color32 {
    use crate::prefs::GridContrast;
    let k = match app.prefs.grid_contrast {
        GridContrast::Low => return c,
        GridContrast::Medium => 0.25,
        GridContrast::High => 0.5,
    };
    let ink = crate::theme::p().ink;
    let mix = |a: u8, b: u8| (a as f32 + (b as f32 - a as f32) * k).round() as u8;
    Color32::from_rgb(mix(c.r(), ink.r()), mix(c.g(), ink.g()), mix(c.b(), ink.b()))
}

fn nice_step(zoom: f32) -> f64 {
    // grid step in mm so that lines are at least ~8px apart
    for s in [1.0, 2.0, 5.0, 10.0, 20.0, 50.0, 100.0, 200.0, 500.0] {
        if s as f32 * zoom >= 8.0 {
            return s;
        }
    }
    1000.0
}

/// MainWindow::on_actionZoom_In_triggered (0x100c571a8)
pub const ZOOM_IN_FACTOR: f32 = 1.25;
/// MainWindow::on_actionZoom_Out_triggered (0x100c571b8)
pub const ZOOM_OUT_FACTOR: f32 = 0.8;
/// EditWindow::ZoomRelative / ZoomTo clamp (0x1009fbe00, 0x1009fc1e4)
pub const ZOOM_MIN: f32 = 0.001;
pub const ZOOM_MAX: f32 = 5000.0;
/// EditWindow::ZoomTo fit margin (0x1009fc1e4)
pub const ZOOM_FIT_MARGIN: f32 = 0.96;

/// Toolbar/menu zoom: scales about the view centre (EditWindow::ZoomRelative(float)).
pub fn zoom_relative(app: &mut RayEtch, factor: f32) {
    let c = app.view.last_area / 2.0;
    let wx = (c.x - app.view.offset.x) / app.view.zoom;
    let wy = (app.view.offset.y - c.y) / app.view.zoom;
    let nz = (app.view.zoom * factor).clamp(ZOOM_MIN, ZOOM_MAX);
    app.view.zoom = nz;
    app.view.auto_fit = false;
    app.view.offset = vec2(c.x - wx * nz, c.y + wy * nz);
}

pub fn fit_view(app: &mut RayEtch, area: Rect) {
    let w = (app.doc.device.width as f32).max(1.0);
    let h = (app.doc.device.height as f32).max(1.0);
    let zoom = ((area.width() / w).min(area.height() / h) * ZOOM_FIT_MARGIN).clamp(ZOOM_MIN, ZOOM_MAX);
    app.view.zoom = zoom;
    let ox = (area.width() - w * zoom) / 2.0;
    let oy = (area.height() + h * zoom) / 2.0;
    app.view.offset = vec2(ox, oy);
}

/// The rotate handle sits this many screen pixels outside each corner, across and down
/// (SelectionTool::Draw 0x100779234, handle type 4: ±8.0 on both axes).
pub(crate) const ROTATE_HANDLE_OFFSET_PX: f32 = 8.0;
/// How close (screen pixels) the pointer must be to a rotate handle to grab it. The original uses
/// 8 px (SelectionTool::Update, nearest handle / gViewScale < 8.0); RayEtch allows 14 so the arrow
/// is easy to catch, as the person had trouble grabbing it (estimated).
pub(crate) const ROTATE_GRAB_PX: f32 = 14.0;

/// Screen point of the rotate handle at a corner, pushed outward from the selection's middle.
pub(crate) fn rotate_handle_pos(corner: Pos2, mid: Pos2) -> Pos2 {
    let d = corner - mid;
    corner + vec2(d.x.signum(), d.y.signum()) * ROTATE_HANDLE_OFFSET_PX
}

/// The key that shows the rotate arrows: R, held over the drawing on every system (Alt opens the
/// window's menu on Windows, Shift keeps proportions there, Ctrl/Cmd scales from the centre). On
/// macOS Shift does it too, as before. Not while a text box takes the keys.
pub fn rotate_key_held(ctx: &egui::Context, mods: &egui::Modifiers) -> bool {
    let r = !ctx.egui_wants_keyboard_input() && !mods.command && ctx.input(|i| i.key_down(egui::Key::R));
    r || (cfg!(target_os = "macos") && mods.shift)
}

/// Start turning the selection when `p0` is on one of its rotate arrows; true when it was.
fn grab_rotate_arrow(app: &mut RayEtch, sel_box: &BBox, xf: &Xf, p0: P2, frame: u64) -> bool {
    let pivot = sel_box.center();
    let mid = xf.to_screen(pivot);
    for hp in handle_points(sel_box).iter().step_by(2) {
        if (rotate_handle_pos(xf.to_screen(*hp), mid) - xf.to_screen(p0)).length() < ROTATE_GRAB_PX {
            app.checkpoint(frame);
            let start = (p0[1] - pivot[1]).atan2(p0[0] - pivot[0]);
            app.drag = Drag::Rotate { orig: app.movable_shapes(), pivot, start, deg: 0.0 };
            return true;
        }
    }
    false
}

/// Degrees shown as -180..180 (0x10077793c..0x100777960).
fn wrap_degrees(d: f64) -> f64 {
    let d = if d <= -180.0 { d + 360.0 } else { d };
    if d > 180.0 { d - 360.0 } else { d }
}

/// A curved double arrow round a corner, its middle on the rotate handle point.
fn draw_rotate_arrow(painter: &egui::Painter, corner: Pos2, handle: Pos2) {
    let out = handle - corner;
    let r = out.length();
    let base = out.y.atan2(out.x);
    let span = std::f32::consts::FRAC_PI_4 * 1.3;
    let at = |t: f32| corner + vec2(t.cos(), t.sin()) * r;
    let pts: Vec<Pos2> = (0..=12).map(|i| at(base - span + 2.0 * span * i as f32 / 12.0)).collect();
    painter.add(egui::Shape::line(pts.clone(), Stroke::new(4.0, Color32::from_black_alpha(140))));
    painter.add(egui::Shape::line(pts, Stroke::new(2.0, crate::theme::ACCENT)));
    for (t, sgn) in [(base - span, -1.0f32), (base + span, 1.0)] {
        let tip = at(t);
        let tangent = vec2(-t.sin(), t.cos()) * sgn;
        let normal = vec2(t.cos(), t.sin());
        let back = tip - tangent * 5.0;
        painter.add(egui::Shape::convex_polygon(vec![tip + tangent * 1.5, back + normal * 4.0, back - normal * 4.0], crate::theme::ACCENT, Stroke::NONE));
    }
}

fn handle_points(b: &BBox) -> [P2; 8] {
    let c = b.center();
    [
        [b.min[0], b.max[1]],
        [c[0], b.max[1]],
        [b.max[0], b.max[1]],
        [b.max[0], c[1]],
        [b.max[0], b.min[1]],
        [c[0], b.min[1]],
        [b.min[0], b.min[1]],
        [b.min[0], c[1]],
    ]
}

/// Top-most shape under a point: outlines first, then the smallest closed shape containing it.
pub fn hit_test(app: &RayEtch, p: P2, tol: f64) -> Option<u64> {
    for s in app.doc.shapes.iter().rev() {
        if !app.doc.cut_of(s).show {
            continue;
        }
        let b = s.bbox();
        if p[0] < b.min[0] - tol || p[0] > b.max[0] + tol || p[1] < b.min[1] - tol || p[1] > b.max[1] + tol {
            continue;
        }
        if matches!(s.geom, Geometry::Image { .. }) {
            continue;
        }
        for pl in s.world_paths() {
            let n = pl.pts.len();
            for i in 0..n {
                if i + 1 == n && !pl.closed {
                    break;
                }
                if dist_seg(p, pl.pts[i], pl.pts[(i + 1) % n]) <= tol {
                    return Some(s.id);
                }
            }
        }
    }
    let mut best: Option<(u64, f64)> = None;
    for s in app.doc.shapes.iter().rev() {
        if !app.doc.cut_of(s).show {
            continue;
        }
        if app.doc.is_live_mask(s) {
            continue;
        }
        let b = s.bbox();
        let inside = if matches!(s.geom, Geometry::Image { .. }) {
            p[0] >= b.min[0] && p[0] <= b.max[0] && p[1] >= b.min[1] && p[1] <= b.max[1]
        } else {
            point_in_rings(p, &s.world_paths())
        };
        if inside {
            let a = b.w() * b.h();
            if best.is_none_or(|(_, ba)| a < ba) {
                best = Some((s.id, a));
            }
        }
    }
    best.map(|b| b.0)
}

/// Where the next line point goes: with Shift held, the pointer is kept on the nearest of
/// horizontal, vertical or 45° from the last point (LineTool::AxisSnap 0x100766010).
fn line_cursor(app: &RayEtch, cursor: Option<P2>, shift: bool) -> Option<P2> {
    let c = cursor?;
    match app.line_pts.last() {
        Some(last) if shift => Some(line_axis_snap(*last, c)),
        _ => Some(c),
    }
}

/// LineTool::AxisSnap (0x100766010): horizontal when |dy| is the smallest miss, vertical when |dx| is,
/// otherwise 45° with both sides set to the longer of |dx| and |dy| (MECHANICS.md, "Linea con Shift").
pub(crate) fn line_axis_snap(a: P2, b: P2) -> P2 {
    let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
    let diag_miss = (dx.abs() - dy.abs()).abs();
    if dy.abs() <= dx.abs() && dy.abs() <= diag_miss {
        [b[0], a[1]]
    } else if dx.abs() <= dy.abs() && dx.abs() <= diag_miss {
        [a[0], b[1]]
    } else {
        let m = dx.abs().max(dy.abs());
        [a[0] + m * dx.signum(), a[1] + m * dy.signum()]
    }
}

pub fn finish_line(app: &mut RayEtch, closed: bool) {
    let pts = std::mem::take(&mut app.line_pts);
    if pts.len() < 2 {
        return;
    }
    let mut b = BBox::empty();
    for p in &pts {
        b.add(*p);
    }
    let c = b.center();
    let local = pts.iter().map(|p| [p[0] - c[0], p[1] - c[1]]).collect();
    let s = Shape::new(0, Geometry::Path { subpaths: vec![Polyline { pts: local, closed }] }, app.current_layer, c[0], c[1]);
    app.checkpoint_now();
    let id = app.doc.add_shape(s);
    app.selection = vec![id];
    // "Passa alla modalità Seleziona dopo aver disegnato una forma"
    if app.prefs.select_after_drawing {
        app.tool = Tool::Select;
    }
}

/// The key that keeps proportions while resizing a selection by a corner, and holds a dragged
/// shape to a 1:1 box (the original keeps the box square with the larger side,
/// BasicShapeTool::Update 0x10075694c). On macOS it is Option, as the person asked. On Windows
/// and Linux it is Shift: there Alt alone opens the window's menu (the person saw it on Windows).
/// Bounds sides at or below this many mm are not scaled (0x38d1b717 = 0.0001, 0x100777f0c).
pub const MIN_SCALE_SIDE: f64 = 0.0001;

pub fn square_held(m: &egui::Modifiers) -> bool {
    if cfg!(target_os = "macos") { m.alt } else { m.shift }
}

/// The far corner of a dragged box; with `square` both sides take the larger one,
/// keeping the drag's direction.
pub fn constrain_corner(a: P2, b: P2, square: bool) -> P2 {
    if !square {
        return b;
    }
    let (w, h) = (b[0] - a[0], b[1] - a[1]);
    let m = w.abs().max(h.abs());
    let sx = if w < 0.0 { -1.0 } else { 1.0 };
    let sy = if h < 0.0 { -1.0 } else { 1.0 };
    [a[0] + m * sx, a[1] + m * sy]
}

/// The two corners of a dragged box (BasicShapeTool::Update 0x10075694c): half sizes are
/// |dx| and |dy| (1:1 → both the larger); with `centred` (Cmd, the original's Ctrl bit
/// 0x4000000) the press point is the centre and the box is twice as large, otherwise it is
/// the corner the drag started from.
/// Fill a shape's closed outlines on screen (even-odd, so holes stay open), one horizontal run
/// every two screen pixels, clipped to the visible canvas.
fn fill_paths(painter: &egui::Painter, xf: &Xf, paths: &[Polyline], fill: Color32, area: Rect) {
    let rings: Vec<Vec<Pos2>> = paths.iter().filter(|p| p.closed && p.pts.len() > 2).map(|p| p.pts.iter().map(|q| xf.to_screen(*q)).collect()).collect();
    if rings.is_empty() {
        return;
    }
    let b = Rect::from_points(&rings.iter().flatten().copied().collect::<Vec<_>>()).intersect(area);
    if !b.is_positive() {
        return;
    }
    let st = Stroke::new(2.0, fill);
    let mut y = b.top() + 1.0;
    let mut xs: Vec<f32> = Vec::new();
    while y < b.bottom() {
        xs.clear();
        for r in &rings {
            for i in 0..r.len() {
                let (p, q) = (r[i], r[(i + 1) % r.len()]);
                if (p.y <= y) != (q.y <= y) {
                    xs.push(p.x + (y - p.y) / (q.y - p.y) * (q.x - p.x));
                }
            }
        }
        xs.sort_by(|a, c| a.total_cmp(c));
        for pair in xs.chunks_exact(2) {
            let (x0, x1) = (pair[0].max(b.left()), pair[1].min(b.right()));
            if x1 > x0 {
                painter.line_segment([pos2(x0, y), pos2(x1, y)], st);
            }
        }
        y += 2.0;
    }
}

/// Side of the selection's square handles in screen pixels, from "Cursori/Nodi"
/// (Impostazioni > Schermo: Normale … Enorme).
fn handle_px(app: &RayEtch) -> f32 {
    const SIZES: [f32; 5] = [7.0, 9.0, 11.0, 13.0, 16.0];
    SIZES[(app.prefs.handle_size as usize).min(4)]
}

/// Most shape corners looked at for "Aggancia agli oggetti", so a huge drawing stays quick.
const SNAP_MAX_POINTS: usize = 50_000;

/// A drawing point after Impostazioni > Unità e Griglie: to a corner or point of a shape within
/// "Distanza snap ad oggetto" screen pixels (Aggancia agli oggetti), else to the nearest
/// "Distanza griglia magnetica" step (Aggancia alla griglia).
fn snap_point(app: &RayEtch, p: P2) -> P2 {
    let pr = &app.prefs;
    if pr.snap_to_objects {
        let reach = pr.snap_object_distance_px.max(0.5) / app.view.zoom as f64;
        let mut best: Option<(f64, P2)> = None;
        let mut seen = 0usize;
        'shapes: for s in &app.doc.shapes {
            if matches!(s.geom, Geometry::Image { .. }) || !s.bbox().is_valid() {
                continue;
            }
            let b = s.bbox();
            if p[0] < b.min[0] - reach || p[0] > b.max[0] + reach || p[1] < b.min[1] - reach || p[1] > b.max[1] + reach {
                continue;
            }
            for pl in s.world_paths() {
                for q in &pl.pts {
                    seen += 1;
                    if seen > SNAP_MAX_POINTS {
                        break 'shapes;
                    }
                    let d = ((q[0] - p[0]).powi(2) + (q[1] - p[1]).powi(2)).sqrt();
                    if d <= reach && best.is_none_or(|(bd, _)| d < bd) {
                        best = Some((d, *q));
                    }
                }
            }
        }
        if let Some((_, q)) = best {
            return q;
        }
    }
    if pr.snap_to_grid {
        let g = pr.snap_grid_distance.max(0.01);
        return [(p[0] / g).round() * g, (p[1] / g).round() * g];
    }
    p
}

/// The character a click on a text lands before (None when it isn't a text).
fn caret_at_point(app: &RayEtch, id: u64, p: P2) -> Option<usize> {
    let s = app.doc.find(id)?;
    let Geometry::Text { text, size, font, style, .. } = &s.geom else { return None };
    let t = if style.upper { text.to_uppercase() } else { text.clone() };
    Some(crate::text::caret_index_at(&t, *size, font, style, s.to_local(p)))
}

pub fn drag_box(start: P2, cur: P2, square: bool, centred: bool) -> (P2, P2) {
    let b = constrain_corner(start, cur, square);
    if centred {
        let (hx, hy) = (b[0] - start[0], b[1] - start[1]);
        ([start[0] - hx, start[1] - hy], b)
    } else {
        (start, b)
    }
}

/// Size of a bar code made by a click instead of a drag, mm (estimated).
const BARCODE_CLICK_MM: f64 = 25.0;

fn create_shape(app: &mut RayEtch, a: P2, b: P2, square: bool, centred: bool) {
    let (a, b) = drag_box(a, b, square, centred);
    let w = b[0] - a[0];
    let h = b[1] - a[1];
    let c = [a[0] + w / 2.0, a[1] + h / 2.0];
    if app.tool == Tool::Barcode {
        // a click without a drag still gets a code, at a starting size (RayEtch's choice)
        let (w, h) = if w.abs() < 1.0 || h.abs() < 1.0 { (BARCODE_CLICK_MM, BARCODE_CLICK_MM) } else { (w.abs(), h.abs()) };
        crate::barcode::create(app, c, w, h);
        return;
    }
    let geom = match app.tool {
        Tool::Rect => {
            if w.abs() < 0.2 || h.abs() < 0.2 {
                return;
            }
            Geometry::Rect { w: w.abs(), h: h.abs(), radius: 0.0 }
        }
        Tool::Ellipse => {
            if w.abs() < 0.2 || h.abs() < 0.2 {
                return;
            }
            Geometry::Ellipse { rx: w.abs() / 2.0, ry: h.abs() / 2.0 }
        }
        Tool::Star | Tool::DualStar => {
            if w.abs() < 0.2 || h.abs() < 0.2 {
                return;
            }
            let middle = (app.tool == Tool::DualStar).then_some(DUAL_STAR_MIDDLE);
            Geometry::Star { points: STAR_POINTS, rx: w.abs() / 2.0, ry: h.abs() / 2.0, inner: STAR_INNER, middle }
        }
        t if t.is_ngon() => {
            if w.abs() < 0.2 || h.abs() < 0.2 {
                return;
            }
            let sides = t.fixed_sides().unwrap_or(app.polygon_sides);
            Geometry::Polygon { sides, r: w.abs() / 2.0, ry: Some(h.abs() / 2.0) }
        }
        _ => return,
    };
    let s = Shape::new(0, geom, app.current_layer, c[0], c[1]);
    app.checkpoint_now();
    let id = app.doc.add_shape(s);
    app.selection = vec![id];
}

fn draw_polyline(painter: &egui::Painter, xf: &Xf, pl: &Polyline, stroke: Stroke, dashed: bool) {
    let mut pts: Vec<Pos2> = pl.pts.iter().map(|p| xf.to_screen(*p)).collect();
    // like the original (EditWindow::drawPathShape 0x100a0216c): a point is skipped when it is less
    // than half a pixel from the last drawn one (|dx| + |dy| < 0.5), and a shape smaller than one
    // pixel each way is drawn as a single dot at its centre
    let near = |a: Pos2, b: Pos2| (a.x - b.x).abs() + (a.y - b.y).abs() < 0.5;
    if let Some(r) = (pts.len() > 1).then(|| Rect::from_points(&pts)) {
        if r.width() <= 1.0 && r.height() <= 1.0 {
            painter.circle_filled(r.center(), stroke.width.max(1.0) * 0.5, stroke.color);
            return;
        }
    }
    pts.dedup_by(|b, a| near(*a, *b));
    if pl.closed {
        while pts.len() > 2 && near(pts[0], *pts.last().unwrap()) {
            pts.pop();
        }
    }
    if pts.len() < 2 {
        return;
    }
    if pl.closed {
        pts.push(pts[0]);
    }
    if dashed {
        painter.extend(egui::Shape::dashed_line(&pts, stroke, 4.0, 3.0));
    } else {
        painter.extend(segments(&pts, stroke));
    }
}

/// A polyline as separate straight pieces. Drawn as one continuous path, egui's line joining
/// dropped some short pieces at sharp corners (lines missing until the shape was selected and
/// drawn dashed); separate pieces are always drawn.
pub fn segments(pts: &[Pos2], stroke: Stroke) -> Vec<egui::Shape> {
    pts.windows(2).map(|w| egui::Shape::line_segment([w[0], w[1]], stroke)).collect()
}

/// What a picture's texture was made from: its pixels' size and its size on the page, so a
/// picture changed in place gets a new texture. The workspace shows the picture as it is (the
/// person's choice); the Anteprima shows it as it will be engraved.
fn picture_key(s: &Shape, masked: bool) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    if let Geometry::Image { w, h: hh, px_w, px_h, .. } = &s.geom {
        (w.to_bits(), hh.to_bits(), px_w, px_h, masked, s.image_alpha().is_some()).hash(&mut h);
        let a = &s.adjust;
        (a.brightness.to_bits(), a.contrast.to_bits(), a.gamma.to_bits(), a.sharpen_radius, a.sharpen_amount.to_bits(), a.denoise).hash(&mut h);
    }
    h.finish()
}

/// How visible the hidden part of a masked picture is while it's selected, so it can be placed
/// under its mask (RayEtch's own).
const MASKED_GHOST_ALPHA: f32 = 0.18;

fn draw_image(app: &mut RayEtch, ctx: &egui::Context, painter: &egui::Painter, xf: &Xf, index: usize, alpha: u8) {
    let s = &app.doc.shapes[index];
    let Geometry::Image { w, h, px_w, px_h, .. } = &s.geom else { return };
    let mask = app.doc.image_mask(s.id);
    let key = picture_key(s, mask.is_some());
    if app.texture_keys.get(&s.id) != Some(&key) {
        app.textures.remove(&s.id);
    }
    // a masked picture's texture has a clear one-pixel border: the mask's quads reach past the
    // picture's edges, and what lies off the picture samples that border and stays empty
    let border = usize::from(mask.is_some());
    let tex = app.textures.entry(s.id).or_insert_with(|| {
        app.texture_keys.insert(s.id, key);
        let (pw, ph) = (*px_w as usize, *px_h as usize);
        let gray = s.shown_gray();
        // a transparent picture shows what is under it where it is clear
        let alpha = s.image_alpha();
        let colour = |i: usize| match alpha {
            Some(a) => Color32::from_rgba_unmultiplied(gray[i], gray[i], gray[i], a[i]),
            None => Color32::from_gray(gray[i]),
        };
        let img = if border == 0 && alpha.is_none() {
            egui::ColorImage::from_gray([pw, ph], &gray)
        } else if border == 0 {
            egui::ColorImage::new([pw, ph], (0..pw * ph).map(colour).collect())
        } else {
            let (bw, bh) = (pw + 2, ph + 2);
            let mut px = vec![Color32::TRANSPARENT; bw * bh];
            for r in 0..ph {
                for c in 0..pw {
                    px[(r + 1) * bw + c + 1] = colour(r * pw + c);
                }
            }
            egui::ColorImage::new([bw, bh], px)
        };
        // mipmaps: a large picture shown small stays smooth instead of grainy
        ctx.load_texture(format!("img{}", s.id), img, egui::TextureOptions { mipmap_mode: Some(egui::TextureFilter::Linear), ..egui::TextureOptions::LINEAR })
    });
    let tex_id = tex.id();
    let (tw, th) = (*px_w as f32 + 2.0 * border as f32, *px_h as f32 + 2.0 * border as f32);
    // a page point's place in the texture
    let uv_of = |p: P2| {
        let l = s.to_local(p);
        let u = (l[0] / w + 0.5) * *px_w as f64 + border as f64;
        let v = (0.5 - l[1] / h) * *px_h as f64 + border as f64;
        pos2(u as f32 / tw, v as f32 / th)
    };
    let hw = w / 2.0;
    let hh = h / 2.0;
    let corners = [[-hw, hh], [hw, hh], [hw, -hh], [-hw, -hh]];
    let whole = |a: u8| {
        let mut mesh = egui::Mesh::with_texture(tex_id);
        for c in corners.iter() {
            let p = s.to_world(*c);
            mesh.vertices.push(egui::epaint::Vertex { pos: xf.to_screen(p), uv: uv_of(p), color: Color32::from_white_alpha(a) });
        }
        mesh.indices.extend([0u32, 1, 2, 0, 2, 3]);
        egui::Shape::mesh(mesh)
    };
    let Some(mask) = mask else {
        painter.add(whole(alpha));
        return;
    };
    // selected: the hidden part faintly, so it can be placed under the mask
    if app.selection.contains(&s.id) {
        painter.add(whole((alpha as f32 * MASKED_GHOST_ALPHA) as u8));
    }
    // only what lies inside the mask; the mask's quads are kept until it changes
    let cache = egui::Id::unique(("image_mask_quads", s.id));
    let mkey = {
        use std::hash::{Hash, Hasher};
        let mut hs = std::collections::hash_map::DefaultHasher::new();
        for p in mask.iter().flat_map(|r| r.pts.iter()) {
            (p[0].to_bits(), p[1].to_bits()).hash(&mut hs);
        }
        hs.finish()
    };
    let quads = match ctx.data(|d| d.get_temp::<(u64, std::sync::Arc<Vec<[P2; 4]>>)>(cache)) {
        Some((k, q)) if k == mkey => q,
        _ => {
            let q = std::sync::Arc::new(crate::model::mask_quads(&mask));
            ctx.data_mut(|d| d.insert_temp(cache, (mkey, q.clone())));
            q
        }
    };
    let mut mesh = egui::Mesh::with_texture(tex_id);
    for q in quads.iter() {
        let base = mesh.vertices.len() as u32;
        for p in q {
            mesh.vertices.push(egui::epaint::Vertex { pos: xf.to_screen(*p), uv: uv_of(*p), color: Color32::from_white_alpha(alpha) });
        }
        mesh.indices.extend([base, base + 1, base + 2, base, base + 2, base + 3]);
    }
    painter.add(egui::Shape::mesh(mesh));
    // a mask the picture keeps itself: its outline while the picture is selected (mask shapes
    // are drawn with the other shapes)
    if app.selection.contains(&s.id) && s.mask.is_some() && !app.doc.shapes.iter().any(|m| m.mask_of == Some(s.id)) {
        let st = Stroke::new(1.0, crate::theme::ACCENT);
        for r in &mask {
            draw_polyline(painter, xf, r, st, true);
        }
    }
}

pub fn canvas(app: &mut RayEtch, ui: &mut egui::Ui) {
    let ctx = ui.ctx().clone();
    let (full, resp) = ui.allocate_exact_size(ui.available_size(), Sense::click_and_drag());
    let area = Rect::from_min_max(full.min + vec2(RULER, RULER), full.max);
    app.canvas_rect = Some(area);
    if app.view.fit_pending || (app.view.auto_fit && area.size() != app.view.last_area) {
        app.view.last_area = area.size();
        fit_view(app, area);
        app.view.fit_pending = false;
        // RAYETCH_CANVAS_ZOOM=4 (for testing): zoom in that much on the middle after fitting
        if app.screenshot.is_some()
            && let Some(z) = std::env::var("RAYETCH_CANVAS_ZOOM").ok().and_then(|z| z.parse::<f32>().ok())
        {
            zoom_relative(app, z);
        }
    }
    let painter = ui.painter_at(full);
    let xf = Xf { origin: area.min + app.view.offset, zoom: app.view.zoom };
    let frame = ctx.cumulative_frame_nr();

    // ---------- input: zoom & pan ----------
    let hover = resp.hover_pos();
    if let Some(hp) = hover {
        let (scroll, zoom_d) = ctx.input(|i| (i.smooth_scroll_delta, i.zoom_delta()));
        let mut factor = zoom_d;
        if scroll.y.abs() > 0.0 {
            // "Inverti il senso dello zoom della rotellina del mouse" (on by default, as before)
            let dir = if app.prefs.invert_wheel_zoom { 1.0 } else { -1.0 };
            factor *= (dir * scroll.y * 0.0025).exp();
        }
        if (factor - 1.0).abs() > 1e-4 {
            let before = xf.to_world(hp);
            let nz = (app.view.zoom * factor).clamp(ZOOM_MIN, ZOOM_MAX);
            app.view.zoom = nz;
            app.view.auto_fit = false;
            // keep the point under the cursor fixed
            app.view.offset = vec2(hp.x - area.min.x - before[0] as f32 * nz, hp.y - area.min.y + before[1] as f32 * nz);
        }
        if scroll.x.abs() > 0.0 && zoom_d == 1.0 {
            app.view.offset.x += scroll.x;
        }
    }
    if resp.dragged_by(egui::PointerButton::Middle) || resp.dragged_by(egui::PointerButton::Secondary) {
        app.view.offset += resp.drag_delta();
        app.view.auto_fit = false;
    }
    let xf = Xf { origin: area.min + app.view.offset, zoom: app.view.zoom };
    let cursor = hover.map(|h| xf.to_world(h));
    // "Tolleranza selezione clic (pixel)" (Impostazioni > Unità e Griglie)
    let tol = app.prefs.click_tolerance_px.max(0.5) / app.view.zoom as f64;
    let mods = ctx.input(|i| i.modifiers);

    // ---------- tool interaction ----------
    let press = ctx.input(|i| i.pointer.press_origin()).map(|p| xf.to_world(p));
    // drawing tools take snapped points (Aggancia agli oggetti / alla griglia); Alt draws freely
    let (cursor, press) = if app.tool != Tool::Select && !mods.alt {
        (cursor.map(|c| snap_point(app, c)), press.map(|c| snap_point(app, c)))
    } else {
        (cursor, press)
    };
    app.cursor_world = cursor;
    // the right-click menu (not while a line is being drawn: there a right click ends the line);
    // right-clicking a shape that isn't selected selects it (and its group) first
    if !(app.tool == Tool::Line && !app.line_pts.is_empty()) {
        if resp.secondary_clicked()
            && let Some(p) = cursor
            && let Some(id) = hit_test(app, p, tol)
            && !app.selection.contains(&id)
        {
            let mut sel = Vec::new();
            app.expand_into(&[id], &mut sel);
            app.selection = sel;
        }
        crate::ctxmenu::canvas_menu(app, &resp);
    }
    let sel_box = app.doc.bbox_of(&app.selection);
    // Ridimensiona le fessure open: the straight line under the pointer is shown with its length,
    // and a click takes it as the old material's thickness (the tools wait meanwhile)
    if app.slot_dialog.is_none() {
        app.slot_hover = None;
    }
    let slot_pick = app.slot_dialog.is_some() && crate::toolsmenu::canvas_slot_pick(app, &resp, &painter, &xf, hover, tol);
    if !slot_pick {
    match app.tool {
        Tool::Select => {
            if resp.drag_started_by(egui::PointerButton::Primary) {
                if let Some(p0) = press {
                    let mut started = false;
                    // the rotate key (R, on every system) turns the corner handles into curved
                    // arrows that turn the selection freely (the person prefers them behind a key)
                    let rotate_key = rotate_key_held(&ctx, &mods);
                    if sel_box.is_valid() && app.edit_switches[2] && rotate_key {
                        started = grab_rotate_arrow(app, &sel_box, &xf, p0, frame);
                    }
                    // while the arrows show, corners don't resize
                    if sel_box.is_valid() && !started && !rotate_key && app.edit_switches[1] {
                        for (i, hp) in handle_points(&sel_box).iter().enumerate() {
                            let sp = xf.to_screen(*hp);
                            let pp = xf.to_screen(p0);
                            if (sp - pp).length() < handle_px(app).max(7.0) {
                                app.checkpoint(frame);
                                app.drag = Drag::Scale { handle: i, orig: app.movable_shapes(), bbox: sel_box };
                                started = true;
                                break;
                            }
                        }
                    }
                    if !started {
                        let inside_sel = sel_box.is_valid() && p0[0] >= sel_box.min[0] && p0[0] <= sel_box.max[0] && p0[1] >= sel_box.min[1] && p0[1] <= sel_box.max[1];
                        match hit_test(app, p0, tol) {
                            Some(id) => {
                                if !app.selection.contains(&id) {
                                    let mut sel = if mods.shift { app.selection.clone() } else { Vec::new() };
                                    app.expand_into(&[id], &mut sel);
                                    app.selection = sel;
                                }
                                app.checkpoint(frame);
                                // the Sposta switch (bottom bar) off: shapes can be picked but not dragged
                                if app.edit_switches[0] {
                                    app.drag = Drag::Move { start: p0, orig: app.movable_shapes() };
                                }
                            }
                            None if inside_sel && !mods.shift => {
                                app.checkpoint(frame);
                                // the Sposta switch (bottom bar) off: shapes can be picked but not dragged
                                if app.edit_switches[0] {
                                    app.drag = Drag::Move { start: p0, orig: app.movable_shapes() };
                                }
                            }
                            None => app.drag = Drag::Rubber { start: p0 },
                        }
                    }
                }
            }
            if resp.dragged_by(egui::PointerButton::Primary) {
                if let Some(cur) = resp.interact_pointer_pos().map(|p| xf.to_world(p)) {
                    match &mut app.drag {
                        Drag::Rotate { orig, pivot, start, deg } => {
                            let a = (cur[1] - pivot[1]).atan2(cur[0] - pivot[0]) - *start;
                            // free rotation, as the person asked (the original's steps are in MECHANICS.md)
                            let d = a.to_degrees();
                            *deg = d;
                            let (orig, pivot) = (orig.clone(), *pivot);
                            app.checkpoint(frame);
                            for o in orig {
                                if let Some(s) = app.doc.find_mut(o.id) {
                                    *s = o.clone();
                                    s.rotate_about(d, pivot);
                                }
                            }
                        }
                        // a text on a path, dragged on its own, slides along the path (as in the original)
                        Drag::Move { start, orig }
                            if orig.len() == 1 && matches!(&orig[0].geom, Geometry::Text { style, .. } if style.path.is_some()) =>
                        {
                            let (o, start) = (orig[0].clone(), *start);
                            if let Geometry::Text { style, .. } = &o.geom
                                && let Some(path) = &style.path
                            {
                                let mut moved = crate::text::path_distance_at(path, o.to_local(cur)) - crate::text::path_distance_at(path, o.to_local(start));
                                // a closed path: crossing its start is a short step, not a whole turn back
                                if path.closed {
                                    let total = *crate::text::path_measure(path).1.last().unwrap_or(&0.0);
                                    if total > 0.0 {
                                        moved = (moved + total / 2.0).rem_euclid(total) - total / 2.0;
                                    }
                                }
                                let off = style.path_offset + moved;
                                app.checkpoint(frame);
                                if let Some(s) = app.doc.find_mut(o.id) {
                                    *s = o.clone();
                                    if let Geometry::Text { style, .. } = &mut s.geom {
                                        style.path_offset = off;
                                    }
                                    s.geom.rebuild_text();
                                }
                                app.text_style.path_offset = off;
                            }
                        }
                        Drag::Move { start, orig } => {
                            let mut dx = cur[0] - start[0];
                            let mut dy = cur[1] - start[1];
                            // "Aggancia alla griglia": the moved selection's corner lands on the grid
                            // (Alt moves freely)
                            if app.prefs.snap_to_grid && !mods.alt {
                                let mut b = BBox::empty();
                                for o in orig.iter() {
                                    b.union(&o.bbox());
                                }
                                if b.is_valid() {
                                    let g = app.prefs.snap_grid_distance.max(0.01);
                                    dx = ((b.min[0] + dx) / g).round() * g - b.min[0];
                                    dy = ((b.min[1] + dy) / g).round() * g - b.min[1];
                                }
                            }
                            let orig = orig.clone();
                            app.checkpoint(frame);
                            for o in orig {
                                if let Some(s) = app.doc.find_mut(o.id) {
                                    s.tx = o.tx + dx;
                                    s.ty = o.ty + dy;
                                }
                            }
                        }
                        Drag::Scale { handle, orig, bbox } => {
                            let (handle, orig, bbox) = (*handle, orig.clone(), *bbox);
                            let hp = handle_points(&bbox);
                            // Cmd scales about the centre (SelectionTool::Update 0x100777cbc,
                            // Ctrl bit 0x1a → anchor = min + size·0.5), else the opposite handle
                            let anchor = if mods.command { bbox.center() } else { hp[(handle + 4) % 8] };
                            // a side thinner than 0.0001 keeps factor 1 (0x100777f2c)
                            let factor = |c: f64, h: f64, a: f64| if (h - a).abs() > MIN_SCALE_SIDE { ((c - a) / (h - a)).max(0.001) } else { 1.0 };
                            let mut fx = if handle == 1 || handle == 5 { 1.0 } else { factor(cur[0], hp[handle][0], anchor[0]) };
                            let mut fy = if handle == 3 || handle == 7 { 1.0 } else { factor(cur[1], hp[handle][1], anchor[1]) };
                            let corner = handle % 2 == 0;
                            // proportional only while Option (macOS) / Shift (Windows, Linux) is held
                            // a text with "Distorsione" off keeps its proportions (letters never stretch)
                            let keep_text = orig.iter().any(|o| matches!(&o.geom, Geometry::Text { style, .. } if !style.distort));
                            if (corner && square_held(&mods)) || keep_text {
                                let f = if !corner { if handle == 1 || handle == 5 { fy } else { fx } } else { fx.max(fy) };
                                fx = f;
                                fy = f;
                            }
                            app.checkpoint(frame);
                            for o in orig {
                                if let Some(s) = app.doc.find_mut(o.id) {
                                    *s = o.clone();
                                    s.scale_about(fx, fy, anchor);
                                }
                            }
                        }
                        _ => {}
                    }
                }
            }
            if resp.drag_stopped_by(egui::PointerButton::Primary) {
                if let Drag::Rubber { start } = app.drag {
                    if let Some(end) = resp.interact_pointer_pos().map(|p| xf.to_world(p)).or(cursor) {
                        let mut r = BBox::empty();
                        r.add(start);
                        r.add(end);
                        let crossing = end[0] < start[0];
                        let ids: Vec<u64> = app
                            .doc
                            .shapes
                            .iter()
                            .filter(|s| app.doc.cut_of(s).show)
                            .filter(|s| if crossing { r.intersects(&s.bbox()) } else { r.contains(&s.bbox()) })
                            .map(|s| s.id)
                            .collect();
                        let mut sel = if mods.shift { app.selection.clone() } else { Vec::new() };
                        app.expand_into(&ids, &mut sel);
                        app.selection = sel;
                    }
                }
                app.drag = Drag::None;
            }
            if resp.clicked() {
                if let Some(p) = cursor {
                    match hit_test(app, p, tol) {
                        Some(id) => {
                            let members = app.group_members(id);
                            if mods.shift {
                                if app.selection.contains(&id) {
                                    app.selection.retain(|x| !members.contains(x));
                                } else {
                                    let mut sel = app.selection.clone();
                                    app.expand_into(&[id], &mut sel);
                                    app.selection = sel;
                                }
                            } else {
                                app.selection = members;
                            }
                        }
                        None => {
                            if !mods.shift {
                                app.selection.clear();
                            }
                        }
                    }
                }
            }
            if resp.double_clicked() {
                if app.selection.len() == 1 {
                    app.right_tab = crate::app::RightTab::Shape;
                    // "Fare doppio clic sulla selezione per visualizzare la finestra di dialogo
                    // Modifica testo"
                    // a bar code opens its window (SelectionTool::DoubleClick → on_actionEdit_BarCode_triggered)
                    let is_image = app.doc.shapes.iter().any(|s| s.id == app.selection[0] && matches!(s.geom, Geometry::Image { .. }));
                    if is_image {
                        // a picture opens Regola immagine (the person asked, as in the original)
                        app.open_adjust();
                    } else if crate::barcode::edit(app, app.selection[0]) {
                    } else {
                        // a text is edited where it is: with "Fare doppio clic… finestra Modifica testo"
                        // in its window, otherwise in the toolbar's Testo box (the original edits it
                        // in place on the canvas)
                        let id = app.selection[0];
                        if let Some(Geometry::Text { text, .. }) = app.doc.shapes.iter().find(|s| s.id == id).map(|s| &s.geom) {
                            if app.prefs.double_click_edits_text {
                                app.text_edit = Some((id, text.clone()));
                            } else {
                                app.focus_text_box = true;
                                app.focus_text_at = cursor.and_then(|p| caret_at_point(app, id, p));
                            }
                        }
                    }
                }
            }
        }
        Tool::Rect | Tool::Ellipse | Tool::Polygon | Tool::Triangle | Tool::Pentagon | Tool::Octagon | Tool::Star | Tool::DualStar | Tool::Barcode => {
            if app.tool == Tool::Barcode {
                if app.barcode_dialog.is_none() && !matches!(app.drag, Drag::Create { .. }) {
                    app.status = crate::i18n::tr("Fai clic e trascina per creare e dimensionare un nuovo codice a barre").into();
                }
                if resp.clicked() {
                    if let Some(p) = cursor {
                        create_shape(app, p, p, false, false);
                    }
                }
            }
            if resp.drag_started_by(egui::PointerButton::Primary) {
                if let Some(p0) = press {
                    app.drag = Drag::Create { start: p0 };
                }
            }
            if resp.drag_stopped_by(egui::PointerButton::Primary) {
                if let Drag::Create { start } = app.drag {
                    if let Some(end) = resp.interact_pointer_pos().map(|p| xf.to_world(p)).or(cursor) {
                        // a bar code is always dragged 1:1 (the person's request)
                        let square = square_held(&mods) || app.tool == Tool::Barcode;
                        create_shape(app, start, end, square, mods.command);
                    }
                }
                app.drag = Drag::None;
            }
        }
        Tool::Line => {
            if resp.clicked() {
                if let Some(p) = line_cursor(app, cursor, mods.shift) {
                    if app.line_pts.len() >= 3 && xf.to_screen(app.line_pts[0]).distance(xf.to_screen(p)) < 8.0 {
                        finish_line(app, true);
                    } else {
                        app.line_pts.push(p);
                    }
                }
            }
            if resp.double_clicked() && app.line_pts.len() > 1 {
                app.line_pts.pop();
                finish_line(app, false);
            }
            if resp.secondary_clicked() && app.line_pts.len() > 1 {
                finish_line(app, false);
            }
        }
        Tool::Nodes => crate::curves::canvas_nodes(app, &resp, &painter, &xf, hover, tol),
        Tool::StartPoint => {
            if resp.clicked()
                && let Some(p) = cursor
            {
                app.set_start_point(p, &xf, mods.shift, mods.command);
            }
            app.status = crate::i18n::tr("Imposta il punto iniziale della forma (⇧ + Fai clic per invertire la direzione, ⌘ + Fai clic per ripristinare il valore predefinito)").into();
        }
        Tool::Fillet => {
            if resp.clicked()
                && let Some(p) = cursor
            {
                let r = app.fillet_radius;
                app.round_corner(p, &xf, r);
            }

        }
        Tool::Warp => crate::toolsmenu::canvas_warp(app, &resp, &xf),
        Tool::Tangent => crate::toolsmenu::canvas_tangent(app, &resp, &xf, hover, tol),
        Tool::TwoPoint => crate::organize::canvas_two_point(app, &resp, &painter, &xf, hover),
        Tool::Trim => {
            // the piece under the pointer, unsnapped; Ctrl/Cmd: no joining; Shift: to the selected layer
            let raw = hover.map(|h| xf.to_world(h));
            let doc = &app.doc;
            let hit = raw.and_then(|p| crate::trim::find(&doc.shapes, |s| doc.cut_of(s).show, p, tol));
            if let Some(h) = &hit {
                let col = if h.grouped { Color32::from_rgb(160, 160, 160) } else { Color32::from_rgb(255, 60, 200) };
                let pts: Vec<Pos2> = h.piece.iter().map(|p| xf.to_screen(*p)).collect();
                painter.add(egui::Shape::line(pts, Stroke::new(3.0, col)));
                app.status = if h.grouped {
                    crate::i18n::tr("La forma indicata è raggruppata: separala prima di ritagliare").into()
                } else {
                    crate::i18n::tr("Tieni premuto Cmd/Ctrl per non unire i pezzi, Maiusc per spostare il tratto sul livello selezionato").into()
                };
            }
            if resp.clicked() {
                if let Some(h) = hit.filter(|h| !h.grouped) {
                    app.checkpoint_now();
                    let piece = crate::trim::cut(&mut app.doc.shapes, &h, mods.command);
                    if let (true, Some(pl)) = (mods.shift, piece) {
                        // TrimPathAndSaveClipping: the cut piece goes to the selected layer
                        let s = Shape::new(0, Geometry::Path { subpaths: vec![pl] }, app.current_layer, 0.0, 0.0);
                        app.doc.add_shape(s);
                    }
                    app.selection.retain(|id| app.doc.shapes.iter().any(|s| s.id == *id));
                    app.dirty = true;
                }
            }
        }
        Tool::Text => {
            if resp.clicked() {
                // clicking an existing text with the Text tool edits it instead of making a new one
                let on_text = cursor.and_then(|p| hit_test(app, p, tol)).filter(|id| matches!(app.doc.find(*id).map(|s| &s.geom), Some(Geometry::Text { .. })));
                if let Some(id) = on_text {
                    app.selection = vec![id];
                    app.tool = Tool::Select;
                    app.focus_text_box = true;
                    // the cursor goes where the text was clicked
                    app.focus_text_at = cursor.and_then(|p| caret_at_point(app, id, p));
                } else if let Some(p) = cursor {
                    let id = app.make_text_shape(p);
                    app.selection = vec![id];
                    app.tool = Tool::Select;
                    app.right_tab = crate::app::RightTab::Shape;
                }
            }
        }
        Tool::PositionLaser => {
            if resp.clicked() {
                if let Some(p) = cursor {
                    let mut lines = vec![crate::gcode::jog_line(true, p[0], p[1], app.jog_speed)];
                    lines.extend(crate::gcode::position_pulse_lines(app.doc.device.s_max));
                    app.send_lines(lines);
                    app.status = crate::i18n::trf("Sposto il laser a {}, {}", &[&format!("{:.1}", p[0]), &format!("{:.1}", p[1])]);
                }
            }
        }
        Tool::Tabs => {
            // Manual tab tool (TabTool BeginDrag 0x1007584ec / EndDrag 0x10075a0d8 / double-click 0x100758c1c):
            // click on an outline adds a tab, Ctrl/Cmd-click or double-click on a tab removes it,
            // dragging a tab slides it along the outline. Tab hit radius 5 px, outline search 25 px
            // (FindTabPoint 0x10075866c passes 25.0 to GetPrimPointAt).
            let find_tab = |app: &RayEtch, p: P2| -> Option<(usize, usize)> {
                for (si, s) in app.doc.shapes.iter().enumerate() {
                    for (ti, q) in s.tab_points().iter().enumerate() {
                        if (q[0] - p[0]).hypot(q[1] - p[1]) <= tol {
                            return Some((si, ti));
                        }
                    }
                }
                None
            };
            let nearest = |app: &RayEtch, p: P2| -> Option<(usize, usize, f64)> {
                let mut best: Option<(usize, usize, f64, f64)> = None;
                for (si, s) in app.doc.shapes.iter().enumerate() {
                    if let Some((pi, t, d)) = s.nearest_on_outline(p) {
                        if d <= 25.0 / app.view.zoom as f64 && best.is_none_or(|b| d < b.3) {
                            best = Some((si, pi, t, d));
                        }
                    }
                }
                best.map(|b| (b.0, b.1, b.2))
            };
            if resp.drag_started_by(egui::PointerButton::Primary) {
                if let Some(p0) = press {
                    if let Some(hit) = find_tab(app, p0) {
                        app.checkpoint_now();
                        app.tab_drag = Some(hit);
                    }
                }
            }
            if let Some((si, ti)) = app.tab_drag {
                if resp.dragged_by(egui::PointerButton::Primary) {
                    if let Some(p) = resp.interact_pointer_pos().map(|p| xf.to_world(p)) {
                        if let Some(s) = app.doc.shapes.get_mut(si) {
                            if let Some((pi, t, _)) = s.nearest_on_outline(p) {
                                if let Some(tab) = s.tabs.get_mut(ti) {
                                    *tab = (pi, t);
                                    app.dirty = true;
                                }
                            }
                        }
                    }
                }
                if resp.drag_stopped() {
                    app.tab_drag = None;
                }
            } else if resp.double_clicked() || (resp.clicked() && mods.command) {
                if let Some(p) = cursor {
                    if let Some((si, ti)) = find_tab(app, p) {
                        app.checkpoint_now();
                        app.doc.shapes[si].tabs.remove(ti);
                        app.status = crate::i18n::tr("Linguetta rimossa").to_string();
                    }
                }
            } else if resp.clicked() {
                if let Some(p) = cursor {
                    if find_tab(app, p).is_none() {
                        if let Some((si, pi, t)) = nearest(app, p) {
                            app.checkpoint_now();
                            let layer = app.doc.shapes[si].layer;
                            app.doc.shapes[si].tabs.push((pi, t));
                            if let Some(cs) = app.doc.layers.get_mut(layer) {
                                cs.tabs_enabled = true;
                                cs.manual_tabs = true;
                            }
                            app.status = crate::i18n::tr("Linguetta aggiunta").to_string();
                        }
                    }
                }
            }
        }
        Tool::Measure => {
            // hover: the piece under the pointer within the click tolerance; drag: a free line
            // (MeasureTool::Update 0x10076a788), Shift keeps it on an axis
            app.measure.open = true;
            if resp.dragged_by(egui::PointerButton::Primary) {
                if let (Some(a), Some(b)) = (press, resp.interact_pointer_pos().map(|p| xf.to_world(p))) {
                    let b = if mods.shift { crate::measure::axis_snap(a, b) } else { b };
                    app.measure.line = Some((a, b));
                    app.measure.shape = None;
                    app.measure.prim = None;
                }
            } else if let Some(p) = cursor {
                if let Some((id, i)) = crate::measure::hit_prim(app, p, tol) {
                    app.measure.shape = Some(id);
                    app.measure.prim = Some(i);
                    app.measure.line = None;
                }
            }
        }
    }
    }

    // ---------- drawing ----------
    painter.rect_filled(area, 0.0, crate::theme::p().canvas_out);
    let d = &app.doc.device;
    let ws = Rect::from_two_pos(xf.to_screen([0.0, 0.0]), xf.to_screen([d.width, d.height]));
    painter.rect_filled(ws, 0.0, crate::theme::p().canvas_ws);
    // grid
    // big squares every "Visualizza spaziatura griglia" (10 mm), their tenths fading in when zoomed
    let mut major = app.prefs.grid_spacing.max(0.05);
    while (major as f32) * app.view.zoom < GRID_MIN_MAJOR_PX {
        major *= 10.0;
    }
    let minor_color = minor_grid_color((major as f32) * app.view.zoom);
    let step = if minor_color.is_some() { major / 10.0 } else { major };
    let major_color = grid_contrast(app, crate::theme::p().grid_major);
    let minor_color = minor_color.map(|c| grid_contrast(app, c));
    // only the lines inside the window are drawn
    let vis = |a: f64, b: f64, max: f64| ((a.min(b) / step).floor().max(0.0) as i64, ((a.max(b) / step).ceil() * step).min(max));
    let tl = xf.to_world(area.left_top());
    let br = xf.to_world(area.right_bottom());
    let per = (major / step).round() as i64;
    for pass in [false, true] {
        // tenths first, big squares over them
        let (i0, x1) = vis(tl[0], br[0], d.width);
        let mut i = i0;
        while (i as f64) * step <= x1 + 1e-9 {
            let x = i as f64 * step;
            let is_major = i % per == 0;
            if is_major == pass {
                if let Some(c) = if is_major { Some(major_color) } else { minor_color } {
                    painter.line_segment([xf.to_screen([x, 0.0]), xf.to_screen([x, d.height])], Stroke::new(1.0, c));
                }
            }
            i += 1;
        }
        let (j0, y1) = vis(tl[1], br[1], d.height);
        let mut j = j0;
        while (j as f64) * step <= y1 + 1e-9 {
            let y = j as f64 * step;
            let is_major = j % per == 0;
            if is_major == pass {
                if let Some(c) = if is_major { Some(major_color) } else { minor_color } {
                    painter.line_segment([xf.to_screen([0.0, y]), xf.to_screen([d.width, y])], Stroke::new(1.0, c));
                }
            }
            j += 1;
        }
    }
    // the camera overlays (Telecamere/Sovrapposizioni) cover the grid, under the design
    crate::camera::draw_overlays(app, &painter, ws);
    painter.rect_stroke(ws, 0.0, Stroke::new(1.0, Color32::from_rgb(90, 96, 108)), StrokeKind::Outside);
    // "Mostra la croce al centro dell'area di lavoro"
    // the typing cursor of a text being edited (in the toolbar's Testo box), drawn in the text
    // itself so it reads as editing on the canvas, as the original does; it blinks every half second
    if let Some((id, index)) = app.text_caret
        && let Some(s) = app.doc.find(id)
        && let Geometry::Text { text, size, font, style, .. } = &s.geom
        && style.eval == 0
        && style.path.is_none()
        && let Some((a, b)) = crate::text::caret_at(&if style.upper { text.to_uppercase() } else { text.clone() }, *size, font, style, index)
    {
        let on = (ctx.input(|i| i.time) * 2.0) as i64 % 2 == 0;
        if on {
            let (pa, pb) = (xf.to_screen(s.to_world(a)), xf.to_screen(s.to_world(b)));
            painter.line_segment([pa, pb], Stroke::new(2.0, crate::theme::ACCENT));
        }
        ctx.request_repaint_after(std::time::Duration::from_millis(500));
    }
    if app.prefs.show_center_cross {
        let c = ws.center();
        let st = Stroke::new(1.0, Color32::from_rgb(220, 60, 60));
        painter.line_segment([pos2(ws.left(), c.y), pos2(ws.right(), c.y)], st);
        painter.line_segment([pos2(c.x, ws.top()), pos2(c.x, ws.bottom())], st);
    }

    // shapes
    // pictures are drawn in place: copying the shapes would copy every picture's pixels each frame
    for i in 0..app.doc.shapes.len() {
        let s = &app.doc.shapes[i];
        if app.doc.cut_of(s).show && matches!(s.geom, Geometry::Image { .. }) {
            // a picture's outline only shows while it is selected
            let outline = app.selection.contains(&s.id).then(|| (s.world_paths(), display_color(s.layer)));
            draw_image(app, &ctx, &painter, &xf, i, 255);
            if let Some((paths, col)) = outline {
                for pl in &paths {
                    draw_polyline(&painter, &xf, pl, Stroke::new(1.5, col), true);
                }
            }
        }
    }
    let shapes: Vec<Shape> = app.doc.shapes.iter().filter(|s| !matches!(s.geom, Geometry::Image { .. })).cloned().collect();
    for s in &shapes {
        let cs = &app.doc.layers[s.layer];
        if !cs.show {
            continue;
        }
        let selected = app.selection.contains(&s.id);
        let col = display_color(s.layer);
        // "Disegno a DPI elevato": hairlines half as thick, for finer detail
        let thin = if app.prefs.high_dpi_workspace { 0.5 } else { 1.0 };
        // Finestra › Stile visualizzazione: "Spesso" draws outlines twice as wide
        let thick = if app.prefs.thick_lines { 2.0 } else { 1.0 };
        let stroke = Stroke::new(if selected { 1.5 } else { 1.0 } * thin * thick, col);
        let paths = s.world_paths();
        if matches!(s.geom, Geometry::Image { .. }) && !selected {
            continue;
        }
        // a picture's mask: dashed in the accent colour, thicker while selected
        if app.doc.is_live_mask(s) {
            let st = Stroke::new(if selected { 2.0 } else { 1.2 } * thin, crate::theme::ACCENT);
            for pl in &paths {
                draw_polyline(&painter, &xf, pl, st, true);
            }
            continue;
        }
        // "Rendering riempito": closed shapes drawn filled with their layer's colour
        if app.prefs.filled_rendering {
            fill_paths(&painter, &xf, &paths, col.gamma_multiply(0.35), area);
        }
        for pl in &paths {
            draw_polyline(&painter, &xf, pl, stroke, selected);
        }
    }
    // "Mostra cursore linea a schermo intero": a cross through the pointer across the canvas
    if app.prefs.fullscreen_line_cursor {
        if let Some(h) = hover.filter(|h| area.contains(*h)) {
            let st = Stroke::new(1.0, crate::theme::p().text_dim);
            painter.line_segment([pos2(area.left(), h.y), pos2(area.right(), h.y)], st);
            painter.line_segment([pos2(h.x, area.top()), pos2(h.x, area.bottom())], st);
        }
    }

    // selected objects: groups get their own box, the alignment reference (last picked) is highlighted
    let items = app.selection_items();
    if app.tool == Tool::Select && (items.len() > 1 || items.first().is_some_and(|i| i.len() > 1)) {
        for (k, it) in items.iter().enumerate() {
            let b = app.doc.bbox_of(it);
            if !b.is_valid() {
                continue;
            }
            let r = Rect::from_two_pos(xf.to_screen(b.min), xf.to_screen(b.max)).expand(1.0);
            let reference = items.len() > 1 && k + 1 == items.len();
            let col = if reference { Color32::from_rgb(90, 220, 110) } else { Color32::from_rgb(120, 130, 150) };
            painter.rect_stroke(r, 0.0, Stroke::new(if reference { 1.5 } else { 1.0 }, col), StrokeKind::Outside);
        }
    }
    // live preview of the Offset dialog, dashed in the accent colour
    for set in &app.offset_preview {
        for pl in set {
            let mut pts: Vec<Pos2> = pl.pts.iter().map(|p| xf.to_screen(*p)).collect();
            if pl.closed && !pts.is_empty() {
                pts.push(pts[0]);
            }
            painter.extend(egui::Shape::dashed_line(&pts, Stroke::new(1.5, crate::theme::ACCENT), 5.0, 3.0));
        }
    }
    // selection box and handles
    let sel_box = app.doc.bbox_of(&app.selection);
    if sel_box.is_valid() && app.tool == Tool::Select {
        let r = Rect::from_two_pos(xf.to_screen(sel_box.min), xf.to_screen(sel_box.max)).expand(2.0);
        painter.extend(egui::Shape::dashed_line(&[r.left_top(), r.right_top(), r.right_bottom(), r.left_bottom(), r.left_top()], Stroke::new(1.0, crate::theme::ACCENT), 3.0, 3.0));
        let rotating = app.edit_switches[2] && (matches!(app.drag, Drag::Rotate { .. }) || (rotate_key_held(&ctx, &mods) && matches!(app.drag, Drag::None)));
        let mid = r.center();
        let mut on_arrow = false;
        for (i, hp) in handle_points(&sel_box).into_iter().enumerate() {
            let c = xf.to_screen(hp);
            // with the rotate key held, the corners become the curved rotate arrows
            if rotating && i % 2 == 0 {
                let at = rotate_handle_pos(c, mid);
                draw_rotate_arrow(&painter, c, at);
                on_arrow |= hover.is_some_and(|h| (h - at).length() < ROTATE_GRAB_PX);
                continue;
            }
            let hr = Rect::from_center_size(c, Vec2::splat(handle_px(app)));
            painter.rect_filled(hr, 1.0, crate::theme::ACCENT);
            painter.rect_stroke(hr, 1.0, Stroke::new(1.0, Color32::WHITE), StrokeKind::Inside);
        }
        // on an arrow: say how to turn freely
        if on_arrow && matches!(app.drag, Drag::None) {
            ctx.set_cursor_icon(egui::CursorIcon::Grab);
            app.status = crate::i18n::tr("Trascina la freccia per ruotare liberamente intorno al centro").into();
        } else if rotating && matches!(app.drag, Drag::None) {
            app.status = crate::i18n::tr("Tieni premuto R e trascina una freccia agli angoli per ruotare").into();
        }
        let c = xf.to_screen(sel_box.center());
        painter.line_segment([c - vec2(4.0, 0.0), c + vec2(4.0, 0.0)], Stroke::new(1.0, Color32::LIGHT_GRAY));
        painter.line_segment([c - vec2(0.0, 4.0), c + vec2(0.0, 4.0)], Stroke::new(1.0, Color32::LIGHT_GRAY));
        // reference point chosen in the 9-dot grid: position, size and rotation work from here
        let a = xf.to_screen(sel_box.anchor(app.anchor));
        painter.circle_filled(a, 4.5, crate::theme::ACCENT);
        painter.circle_stroke(a, 6.5, Stroke::new(1.5, Color32::WHITE));
    }

    // the turn so far, beside the pointer ("%1 deg", SelectionTool::Update 0x100777938)
    if let (Drag::Rotate { deg, .. }, Some(p)) = (&app.drag, resp.interact_pointer_pos().or(hover)) {
        painter.text(p + vec2(16.0, 16.0), egui::Align2::LEFT_TOP, format!("{:.1} deg", wrap_degrees(*deg)), egui::FontId::proportional(12.0), crate::theme::p().text);
    }

    // previews of tools in progress
    let accent = display_color(app.current_layer);
    match (&app.drag, cursor.or_else(|| resp.interact_pointer_pos().map(|p| xf.to_world(p)))) {
        (Drag::Rubber { start }, Some(cur)) => {
            let r = Rect::from_two_pos(xf.to_screen(*start), xf.to_screen(cur));
            let crossing = cur[0] < start[0];
            let col = if crossing { Color32::from_rgb(40, 160, 40) } else { Color32::from_rgb(40, 90, 220) };
            painter.rect_filled(r, 0.0, col.gamma_multiply(0.12));
            painter.extend(egui::Shape::dashed_line(&[r.left_top(), r.right_top(), r.right_bottom(), r.left_bottom(), r.left_top()], Stroke::new(1.0, col), 4.0, 3.0));
        }
        (Drag::Create { start }, Some(cur)) => {
            // the preview follows the same 1:1 and from-centre rules as the shape that will be made
            let square = square_held(&mods) || app.tool == Tool::Barcode;
            let (wa, wb) = drag_box(*start, cur, square, mods.command);
            let (a, b) = (xf.to_screen(wa), xf.to_screen(wb));
            let hint = if square {
                crate::i18n::tr("Rapporto 1:1")
            } else if cfg!(target_os = "macos") {
                crate::i18n::tr("Option: rapporto 1:1 · Cmd: dal centro")
            } else {
                crate::i18n::tr("Maiusc: rapporto 1:1 · Ctrl: dal centro")
            };
            painter.text(b + vec2(14.0, 14.0), egui::Align2::LEFT_TOP, hint, egui::FontId::proportional(11.0), crate::theme::p().text_dim);
            match app.tool {
                Tool::Rect | Tool::Barcode => {
                    painter.rect_stroke(Rect::from_two_pos(a, b), 0.0, Stroke::new(1.0, accent), StrokeKind::Middle);
                }
                Tool::Ellipse => {
                    let r = Rect::from_two_pos(a, b);
                    let pts: Vec<Pos2> = (0..72)
                        .map(|i| {
                            let t = i as f32 / 72.0 * std::f32::consts::TAU;
                            pos2(r.center().x + r.width() / 2.0 * t.cos(), r.center().y + r.height() / 2.0 * t.sin())
                        })
                        .collect();
                    painter.add(egui::Shape::closed_line(pts, Stroke::new(1.0, accent)));
                }
                Tool::Star | Tool::DualStar => {
                    let r = Rect::from_two_pos(a, b);
                    let middle = (app.tool == Tool::DualStar).then_some(DUAL_STAR_MIDDLE);
                    // world Y is up, the screen's is down
                    let pts: Vec<Pos2> = star_pts(STAR_POINTS, r.width() as f64 / 2.0, r.height() as f64 / 2.0, STAR_INNER, middle)
                        .into_iter()
                        .map(|p| pos2(r.center().x + p[0] as f32, r.center().y - p[1] as f32))
                        .collect();
                    painter.add(egui::Shape::closed_line(pts, Stroke::new(1.0, accent)));
                }
                t if t.is_ngon() => {
                    let r = Rect::from_two_pos(a, b);
                    let n = t.fixed_sides().unwrap_or(app.polygon_sides);
                    // world Y is up, the screen's is down
                    let pts: Vec<Pos2> = polygon_box_pts(n, r.width() as f64 / 2.0, r.height() as f64 / 2.0)
                        .into_iter()
                        .map(|p| pos2(r.center().x + p[0] as f32, r.center().y - p[1] as f32))
                        .collect();
                    painter.add(egui::Shape::closed_line(pts, Stroke::new(1.0, accent)));
                }
                _ => {}
            }
        }
        _ => {}
    }
    if app.tool == Tool::Line && !app.line_pts.is_empty() {
        let mut pts: Vec<Pos2> = app.line_pts.iter().map(|p| xf.to_screen(*p)).collect();
        if let Some(c) = line_cursor(app, cursor, mods.shift) {
            pts.push(xf.to_screen(c));
        }
        painter.add(egui::Shape::line(pts, Stroke::new(1.0, accent)));
        let f = xf.to_screen(app.line_pts[0]);
        painter.circle_stroke(f, 4.0, Stroke::new(1.0, accent));
    }

    // manual tabs: 10 px circles on the outline (TabTool::DrawTab 0x10075abcc)
    for s in &app.doc.shapes {
        let manual = app.doc.layers.get(s.layer).is_some_and(|cs| cs.tabs_enabled && cs.manual_tabs);
        if s.tabs.is_empty() || !(manual || app.tool == Tool::Tabs) {
            continue;
        }
        for q in s.tab_points() {
            let c = xf.to_screen(q);
            painter.circle_filled(c, 5.0, Color32::from_rgba_unmultiplied(255, 140, 0, 160));
            painter.circle_stroke(c, 5.0, Stroke::new(1.0, Color32::from_rgb(255, 200, 0)));
        }
    }

    if app.tool == Tool::Measure {
        crate::measure::draw(app, &painter, &xf);
        let now = ctx.input(|i| i.time);
        crate::editops::draw_flash(app, &painter, &xf, now);
    }
    // Modifica nodi: nodes and handles over the shapes
    if app.tool == Tool::Nodes {
        crate::curves::draw_nodes(app, &painter, &xf);
    }
    // the warp's control points and the tangent circle's lines, over the shapes
    if app.tool == Tool::Warp {
        crate::toolsmenu::draw_warp(app, &painter, &xf);
    }
    if app.tool == Tool::Tangent {
        crate::toolsmenu::draw_tangent(app, &painter, &xf, hover);
    }
    // "Ridimensiona le fessure": the slots it would change, while its window is open
    crate::toolsmenu::draw_slot_preview(app, &painter, &xf);
    // the start of every outline and its direction, while setting start points
    if app.tool == Tool::StartPoint {
        crate::shapetools::draw_starts(app, &painter, &xf);
    }
    if app.tool == Tool::Fillet {
        crate::shapetools::draw_corners(app, &painter, &xf);
    }
    // the sheet an Incorporamento goes into, while its window is open or it runs
    crate::nesting::draw_sheet(app, &painter, &xf);
    // Telecamera Stampa e taglia open: its registration marks, numbered
    if app.right_tab == RightTab::CameraPnc && app.prefs.shown.camera_pnc {
        crate::camera_pnc::draw_marks(app, &painter, &xf);
    }

    // laser head position
    if let Some(hp) = app.head_pos {
        let c = xf.to_screen(crate::lasertools::head_in_design(app, hp));
        let g = Color32::from_rgb(90, 220, 110);
        painter.circle_stroke(c, 6.0, Stroke::new(1.5, g));
        painter.line_segment([c - vec2(10.0, 0.0), c + vec2(10.0, 0.0)], Stroke::new(1.0, g));
        painter.line_segment([c - vec2(0.0, 10.0), c + vec2(0.0, 10.0)], Stroke::new(1.0, g));
    }
    // the machine origin (red square) and the Job Origin (green square), as in the LightBurn
    // guide "Coordinates and Job Origin": with Coordinate assolute both are on the same corner;
    // with Posizione corrente / Origine utente the green one is on the chosen point of the box
    // round everything the job sends (the same box the G-code uses)
    {
        let opts = app.output_opts();
        let m = xf.to_screen(crate::gcode::machine_origin_design(&app.doc));
        painter.rect_filled(Rect::from_center_size(m, vec2(9.0, 9.0)), 1.0, Color32::from_rgb(220, 40, 40));
        if let Some(j) = crate::gcode::job_origin_design(&app.doc, &app.selection, &opts) {
            let c = xf.to_screen(j);
            painter.rect_filled(Rect::from_center_size(c, vec2(7.0, 7.0)), 1.0, Color32::from_rgb(40, 200, 60));
        }
    }

    // ---------- rulers ----------
    let top = Rect::from_min_max(full.min, pos2(full.max.x, full.min.y + RULER));
    let left = Rect::from_min_max(full.min, pos2(full.min.x + RULER, full.max.y));
    let rbg = crate::theme::p().ruler_bg;
    painter.rect_filled(top, 0.0, rbg);
    painter.rect_filled(left, 0.0, rbg);
    let tick = crate::theme::p().ruler_tick;
    let font = egui::FontId::proportional(9.0);
    let lstep = nice_step(app.view.zoom * 0.2).max(1.0);
    let w0 = xf.to_world(pos2(area.min.x, area.max.y));
    let w1 = xf.to_world(pos2(area.max.x, area.min.y));
    let mut x = (w0[0] / lstep).floor() * lstep;
    while x <= w1[0] {
        let sx = xf.to_screen([x, 0.0]).x;
        if sx >= area.min.x {
            painter.line_segment([pos2(sx, top.max.y - 7.0), pos2(sx, top.max.y)], Stroke::new(1.0, tick));
            painter.text(pos2(sx + 2.0, top.min.y + 1.0), egui::Align2::LEFT_TOP, format!("{}", x as i64), font.clone(), tick);
        }
        let half = xf.to_screen([x + lstep / 2.0, 0.0]).x;
        if half >= area.min.x {
            painter.line_segment([pos2(half, top.max.y - 3.0), pos2(half, top.max.y)], Stroke::new(1.0, tick));
        }
        x += lstep;
    }
    let mut y = (w0[1] / lstep).floor() * lstep;
    while y <= w1[1] {
        let sy = xf.to_screen([0.0, y]).y;
        if sy >= area.min.y {
            painter.line_segment([pos2(left.max.x - 7.0, sy), pos2(left.max.x, sy)], Stroke::new(1.0, tick));
            painter.text(pos2(left.min.x + 1.0, sy - 1.0), egui::Align2::LEFT_BOTTOM, format!("{}", y as i64), font.clone(), tick);
        }
        y += lstep;
    }
    if let Some(h) = hover {
        let c = crate::theme::ACCENT;
        painter.line_segment([pos2(h.x, top.min.y), pos2(h.x, top.max.y)], Stroke::new(1.0, c));
        painter.line_segment([pos2(left.min.x, h.y), pos2(left.max.x, h.y)], Stroke::new(1.0, c));
    }
    painter.rect_filled(Rect::from_min_size(full.min, Vec2::splat(RULER)), 0.0, crate::theme::p().ruler_corner);
    painter.text(full.min + vec2(3.0, 4.0), egui::Align2::LEFT_TOP, "mm", font, tick);

    // cursor shape
    if hover.is_some() {
        let icon = match app.tool {
            Tool::Select => {
                if matches!(app.drag, Drag::Move { .. }) {
                    egui::CursorIcon::Grabbing
                } else {
                    egui::CursorIcon::Default
                }
            }
            Tool::Text => egui::CursorIcon::Text,
            _ => egui::CursorIcon::Crosshair,
        };
        ctx.set_cursor_icon(icon);
    }
}

#[cfg(test)]
mod square_tests {
    use super::*;

    #[test]
    fn option_holds_one_to_one() {
        let alt = egui::Modifiers { alt: true, ..Default::default() };
        let shift = egui::Modifiers { shift: true, ..Default::default() };
        // Option on macOS; Shift on Windows and Linux, where Alt opens the window's menu
        assert_eq!(square_held(&alt), cfg!(target_os = "macos"));
        assert_eq!(square_held(&shift), !cfg!(target_os = "macos"));
        assert!(!square_held(&egui::Modifiers::default()));
        assert!(!square_held(&egui::Modifiers { command: true, ctrl: true, ..Default::default() }));
        assert_eq!(constrain_corner([0.0, 0.0], [30.0, 10.0], true), [30.0, 30.0]);
        assert_eq!(constrain_corner([0.0, 0.0], [-5.0, 20.0], true), [-20.0, 20.0]);
        assert_eq!(constrain_corner([0.0, 0.0], [30.0, 10.0], false), [30.0, 10.0]);
        // Cmd: the press point is the centre
        assert_eq!(drag_box([10.0, 10.0], [20.0, 15.0], false, true), ([0.0, 5.0], [20.0, 15.0]));
        assert_eq!(drag_box([10.0, 10.0], [20.0, 15.0], true, true), ([0.0, 0.0], [20.0, 20.0]));
    }
}
