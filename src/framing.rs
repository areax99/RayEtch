//! Framing as in the LightBurn guides "Framing" and "Galvo Framing" (the person, 25 December 2026).
//!
//! Gantry lasers: "Inquadra continuamente" (device setting) repeats the frame until the window
//! that says so is closed. Galvo lasers: the "Inquadratura dal vivo" window, the red dot tracing
//! Contorno (bounds), Involucro (hull) or Sagoma (contours), together or one per shape, while the
//! arrows, Pag Su / Pag Giù and , / . move, scale and turn the design (*untested on a real galvo*).

use crate::app::RayEtch;
use crate::i18n::{tr, trf};
use crate::model::P2;
use eframe::egui::{self, vec2};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Style {
    Bounds,
    Hull,
    Contour,
}

pub struct LiveFrame {
    pub style: Style,
    pub individually: bool,
    /// the red dot's path (galvo units) the board thread reads
    pub path: Arc<Mutex<Vec<(u16, u16)>>>,
    pub stop: Option<Arc<AtomicBool>>,
    pub error: Arc<Mutex<Option<String>>>,
    /// recompute the path on the next frame
    pub dirty: bool,
}

impl LiveFrame {
    pub fn new() -> Self {
        LiveFrame { style: Style::Bounds, individually: false, path: Arc::default(), stop: None, error: Arc::default(), dirty: true }
    }
}

/// Most points a contour frame keeps (the red dot has to go round in a moment; *estimated*).
const CONTOUR_MAX_POINTS: usize = 4000;

fn bbox_ring(pts: &[P2]) -> Vec<P2> {
    let mut b = crate::model::BBox::empty();
    for p in pts {
        b.add(*p);
    }
    if !b.is_valid() {
        return vec![];
    }
    vec![b.min, [b.max[0], b.min[1]], b.max, [b.min[0], b.max[1]]]
}

/// The design points the frame goes through, in mm.
fn frame_points(app: &RayEtch, style: Style, individually: bool) -> Vec<P2> {
    let job = app.plan_job();
    match style {
        Style::Contour => {
            let mut v: Vec<P2> = job.moves.iter().filter(|m| !matches!(m.kind, crate::gcode::MoveKind::Rapid)).map(|m| m.to).collect();
            if v.len() > CONTOUR_MAX_POINTS {
                let step = v.len() / CONTOUR_MAX_POINTS + 1;
                v = v.into_iter().step_by(step).collect();
            }
            v
        }
        _ if individually => {
            let opts = app.output_opts();
            let mut v = Vec::new();
            for s in app.doc.shapes.iter().filter(|s| !opts.selected_only || app.selection.contains(&s.id)).filter(|s| app.doc.cut_of(s).output && !crate::model::is_tool_layer(s.layer)) {
                let pts: Vec<P2> = s.world_paths().into_iter().flat_map(|p| p.pts).collect();
                let ring = if style == Style::Bounds { bbox_ring(&pts) } else { crate::gcode::convex_hull(pts) };
                if let Some(f) = ring.first().copied() {
                    v.extend(ring);
                    v.push(f);
                }
            }
            v
        }
        Style::Bounds => job.bounds.map(|b| vec![b.min, [b.max[0], b.min[1]], b.max, [b.min[0], b.max[1]]]).unwrap_or_default(),
        Style::Hull => crate::gcode::convex_hull(crate::gcode::burn_points(&job)),
    }
}

impl RayEtch {
    /// Galvo: the Frame button opens the live framing window (and starts the red dot).
    pub fn open_live_frame(&mut self) {
        if self.live_frame.is_none() {
            self.live_frame = Some(LiveFrame::new());
        }
    }

    /// Gantry, "Inquadra continuamente": the frame's lines again and again until stopped.
    pub fn frame_lines(&mut self, lines: Vec<String>) {
        if self.doc.device.frame_continuous && !lines.is_empty() {
            self.frame_loop = Some(lines.clone());
            self.laser.send(crate::laser::Cmd::Lines(lines, true));
        } else {
            self.send_lines(lines);
        }
    }
}

fn start_dot(lf: &mut LiveFrame, app: &RayEtch) {
    let stop = Arc::new(AtomicBool::new(false));
    lf.stop = Some(stop.clone());
    let path = lf.path.clone();
    let err = lf.error.clone();
    let speed = crate::devicetypes::galvo_speed(&app.doc.device, app.doc.device.galvo.jump_speed);
    std::thread::spawn(move || {
        if let Err(e) = crate::galvo::frame_loop(path, speed, stop) {
            if let Ok(mut g) = err.lock() {
                *g = Some(e);
            }
        }
    });
}

fn stop_dot(lf: &mut LiveFrame) {
    if let Some(s) = lf.stop.take() {
        s.store(true, Ordering::Relaxed);
    }
}

/// Arrow keys and the rest while the live framing window is open: the design moves, scales and
/// turns, and the red dot follows (the guide's table).
fn nudge_keys(app: &mut RayEtch, ctx: &egui::Context) -> bool {
    use egui::Key;
    let (mods, keys): (egui::Modifiers, Vec<Key>) = ctx.input(|i| (i.modifiers, i.events.iter().filter_map(|e| if let egui::Event::Key { key, pressed: true, .. } = e { Some(*key) } else { None }).collect()));
    if ctx.egui_wants_keyboard_input() || keys.is_empty() {
        return false;
    }
    let step = if mods.shift { 5.0 } else if mods.command || mods.ctrl { 0.2 } else { 1.0 };
    let turn = if mods.shift { 1.5 } else if mods.command || mods.ctrl { 45.0 } else { 15.0 };
    let ids: Vec<u64> = if app.selection.is_empty() { app.doc.shapes.iter().map(|s| s.id).collect() } else { app.selection.clone() };
    let mut changed = false;
    for k in keys {
        let (dx, dy, scale, rot): (f64, f64, f64, f64) = match k {
            Key::ArrowLeft => (-step, 0.0, 1.0, 0.0),
            Key::ArrowRight => (step, 0.0, 1.0, 0.0),
            Key::ArrowUp => (0.0, step, 1.0, 0.0),
            Key::ArrowDown => (0.0, -step, 1.0, 0.0),
            Key::PageUp => (0.0, 0.0, 1.05, 0.0),
            Key::PageDown => (0.0, 0.0, 1.0 / 1.05, 0.0),
            Key::Period => (0.0, 0.0, 1.0, -turn),
            Key::Comma => (0.0, 0.0, 1.0, turn),
            _ => continue,
        };
        if !changed {
            app.checkpoint_now();
        }
        changed = true;
        let b = app.doc.bbox_of(&ids);
        let c = b.center();
        for s in app.doc.shapes.iter_mut().filter(|s| ids.contains(&s.id)) {
            s.tx += dx;
            s.ty += dy;
            if scale != 1.0 {
                s.sx *= scale;
                s.sy *= scale;
                s.tx = c[0] + (s.tx - c[0]) * scale;
                s.ty = c[1] + (s.ty - c[1]) * scale;
            }
            if rot != 0.0 {
                let a = rot.to_radians();
                let (x, y) = (s.tx - c[0], s.ty - c[1]);
                s.tx = c[0] + x * a.cos() - y * a.sin();
                s.ty = c[1] + x * a.sin() + y * a.cos();
                s.rot += rot;
            }
        }
    }
    if changed {
        app.dirty = true;
    }
    changed
}

pub fn windows(app: &mut RayEtch, ctx: &egui::Context) {
    // a problem found when Avvia was pressed
    if let Some(m) = app.start_warning.clone() {
        let mut choice = None;
        crate::theme::centered(ctx, "start_warning", egui::Window::new(tr("Controlla prima di avviare")).resizable(false).collapsible(false)).show(ctx, |ui| {
            ui.set_max_width(440.0);
            ui.label(egui::RichText::new(m).color(egui::Color32::from_rgb(255, 150, 30)));
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                if ui.button(tr("Annulla e correggi")).clicked() {
                    choice = Some(false);
                }
                if ui.button(tr("Avvia comunque")).clicked() {
                    choice = Some(true);
                }
            });
        });
        match choice {
            Some(true) => app.start_job_now(),
            Some(false) => app.start_warning = None,
            None => {}
        }
    }
    // gantry: continuous framing
    if app.frame_loop.is_some() {
        let mut stop = false;
        crate::theme::centered(ctx, "frame_loop", egui::Window::new(tr("Inquadra continuamente")).resizable(false).collapsible(false)).show(ctx, |ui| {
            ui.label(tr("Il laser ripete l'inquadratura. Premi OK quando il materiale è al suo posto."));
            ui.add_space(6.0);
            if ui.add(egui::Button::new("OK").min_size(vec2(90.0, 26.0))).clicked() {
                stop = true;
            }
        });
        if stop {
            app.frame_loop = None;
            app.stop_job();
        }
    }
    // galvo: live framing
    let Some(mut lf) = app.live_frame.take() else { return };
    if nudge_keys(app, ctx) {
        lf.dirty = true;
    }
    if lf.dirty {
        let d = app.doc.device.clone();
        let pts: Vec<(u16, u16)> = frame_points(app, lf.style, lf.individually).into_iter().map(|p| crate::devicetypes::galvo_xy(&d, p)).collect();
        if let Ok(mut g) = lf.path.lock() {
            *g = pts;
        }
        lf.dirty = false;
    }
    let mut open = true;
    let mut close = false;
    let running = lf.stop.is_some();
    crate::theme::centered(ctx, "live_frame", egui::Window::new(tr("Inquadratura dal vivo")).open(&mut open).resizable(false).collapsible(false)).show(ctx, |ui| {
        ui.set_max_width(420.0);
        ui.label(egui::RichText::new(tr("Stile")).strong());
        ui.horizontal(|ui| {
            for (s, l, tip) in [
                (Style::Bounds, tr("Contorno"), tr("Il rettangolo più piccolo attorno a tutto: velocissimo")),
                (Style::Hull, tr("Involucro"), tr("Come un elastico teso attorno alle forme: veloce e più aderente")),
                (Style::Contour, tr("Sagoma"), tr("Segue esattamente le forme: il più preciso, il più lento")),
            ] {
                if ui.radio(lf.style == s, l).on_hover_text(tip).clicked() && lf.style != s {
                    lf.style = s;
                    lf.dirty = true;
                }
            }
        });
        ui.add_enabled_ui(lf.style != Style::Contour, |ui| {
            if crate::panels::switch(ui, &mut lf.individually, tr("Inquadra ogni forma da sola")).changed() {
                lf.dirty = true;
            }
        });
        ui.add_space(6.0);
        ui.label(egui::RichText::new(tr("Frecce: sposta di 1 mm (Maiusc 5 mm, Ctrl 0,2 mm) · Pag Su / Pag Giù: ingrandisci / riduci · . e , : ruota di 15° (Maiusc 1,5°, Ctrl 45°)")).small().color(crate::theme::p().text_dim));
        if let Some(e) = lf.error.lock().ok().and_then(|mut g| g.take()) {
            ui.label(egui::RichText::new(trf("Puntatore rosso non avviato: {}", &[&e])).color(egui::Color32::from_rgb(230, 80, 60)));
            stop_dot(&mut lf);
        }
        ui.add_space(6.0);
        ui.horizontal(|ui| {
            let label = if running { tr("Ferma puntatore") } else { tr("Accendi puntatore") };
            if ui.add(egui::Button::new(label).min_size(vec2(130.0, 28.0))).clicked() {
                if running {
                    stop_dot(&mut lf);
                } else {
                    start_dot(&mut lf, app);
                }
            }
            if ui.add(egui::Button::new(tr("Avvia lavoro")).fill(crate::theme::ACCENT).min_size(vec2(110.0, 28.0))).clicked() {
                stop_dot(&mut lf);
                app.start_job_now();
            }
            if ui.add(egui::Button::new(tr("Ferma")).min_size(vec2(80.0, 28.0))).clicked() {
                stop_dot(&mut lf);
                app.stop_job();
            }
            if ui.add(egui::Button::new(tr("Chiudi")).min_size(vec2(80.0, 28.0))).clicked() {
                close = true;
            }
        });
    });
    if !open || close {
        stop_dot(&mut lf);
        return;
    }
    app.live_frame = Some(lf);
}
