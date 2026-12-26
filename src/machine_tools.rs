//! Strumenti laser › Trova centro and Impostazioni macchina.
//!
//! Trova centro follows the original's CenterFinderDialog: three points taken from the laser's
//! position on the edge of a round object (SetTargetA/B/C), the centre where the perpendicular
//! bisectors of the first two chords meet (ComputeCenter 0x100824c84, "Center Finder Failed /
//! Unable to calculate center" when they don't), "Jog to Circle Center", and on OK, with
//! "Add Guide Circle to Project", a circle on tool layer T1 whose diameter is twice the mean
//! distance of the three points from the centre (on_buttonBox_accepted 0x1008256cc).
//!
//! Impostazioni macchina follows MachineSettings (ReadSettings 0x1009770a0, WriteSettings
//! 0x100979288, Save / Load to a file): the controller's own "$n=value" settings, read with $$
//! and written back one "$n=value" line each for the values the person changed.

use crate::app::RayEtch;
use crate::i18n::{tr, trf};
use crate::model::{Geometry, P2, Shape};
use eframe::egui::{self, Color32, vec2};

// ------------------------------------------------------------------ Trova centro

/// The tool layer the guide circle goes on (Core_CutPalette::GetLayer(30), T1).
pub const GUIDE_LAYER: usize = 30;

#[derive(Clone, Debug, Default)]
pub struct CenterFinder {
    /// the three points on the edge, in the laser's coordinates
    pub pts: Vec<P2>,
    pub center: Option<P2>,
    pub add_circle: bool,
    pub error: bool,
}

/// The centre of the circle through three points, where the perpendicular bisectors of a-b and
/// b-c meet; None when the points are (nearly) on one line.
pub fn circle_center(a: P2, b: P2, c: P2) -> Option<P2> {
    let (m1, m2) = ([(a[0] + b[0]) / 2.0, (a[1] + b[1]) / 2.0], [(b[0] + c[0]) / 2.0, (b[1] + c[1]) / 2.0]);
    // bisector directions: the chords turned 90°
    let d1 = [-(b[1] - a[1]), b[0] - a[0]];
    let d2 = [-(c[1] - b[1]), c[0] - b[0]];
    let den = d1[0] * d2[1] - d1[1] * d2[0];
    let scale = (d1[0].hypot(d1[1]) * d2[0].hypot(d2[1])).max(1e-12);
    if den.abs() / scale < 1e-6 {
        return None;
    }
    let t = ((m2[0] - m1[0]) * d2[1] - (m2[1] - m1[1]) * d2[0]) / den;
    Some([m1[0] + t * d1[0], m1[1] + t * d1[1]])
}

/// The guide circle's diameter: twice the mean distance of the points from the centre.
pub fn guide_diameter(pts: &[P2], c: P2) -> f64 {
    if pts.is_empty() {
        return 0.0;
    }
    2.0 * pts.iter().map(|p| (p[0] - c[0]).hypot(p[1] - c[1])).sum::<f64>() / pts.len() as f64
}

impl RayEtch {
    pub fn open_center_finder(&mut self) {
        self.center_finder = Some(CenterFinder { add_circle: true, ..Default::default() });
    }

    /// A jog to a point in the laser's coordinates (the ones its position is reported in).
    pub fn jog_to_laser_point(&mut self, p: P2) {
        let line = if self.doc.device.machine_coords {
            crate::gcode::jog_line(true, p[0], p[1], self.jog_speed).replacen("$J=G90", "$J=G53", 1)
        } else {
            crate::gcode::jog_line(true, p[0], p[1], self.jog_speed)
        };
        self.send_lines(vec![line]);
    }
}

/// The picture of the steps: a circle, the points taken so far on its edge, the chords and the
/// centre once found (drawn here, not copied from the original's image).
fn diagram(ui: &mut egui::Ui, taken: usize, done: bool) {
    let (rect, _) = ui.allocate_exact_size(vec2(150.0, 150.0), egui::Sense::hover());
    let p = ui.painter_at(rect);
    p.rect_filled(rect, 3.0, Color32::from_gray(242));
    let c = rect.center();
    let r = 58.0;
    p.circle_stroke(c, r, egui::Stroke::new(3.0, Color32::from_gray(20)));
    let at = |deg: f32| c + vec2(deg.to_radians().cos(), -deg.to_radians().sin()) * r;
    let spots = [at(90.0), at(208.0), at(332.0)];
    let chord = egui::Stroke::new(2.0, Color32::from_rgb(80, 200, 210));
    for i in 1..taken.min(3) {
        p.line_segment([spots[i - 1], spots[i]], chord);
    }
    if done {
        let bis = egui::Stroke::new(2.0, Color32::from_rgb(205, 110, 20));
        let m1 = spots[0] + (spots[1] - spots[0]) * 0.5;
        let m2 = spots[1] + (spots[2] - spots[1]) * 0.5;
        p.line_segment([m1, c], bis);
        p.line_segment([m2, c], bis);
        p.circle_filled(c, 9.0, Color32::from_rgb(110, 200, 60));
    }
    // the next point to take is shown bigger, in magenta
    for (i, s) in spots.iter().enumerate() {
        if i < taken {
            p.circle_filled(*s, 6.0, Color32::from_rgb(200, 60, 200));
        } else if i == taken {
            p.circle_filled(*s, 11.0, Color32::from_rgb(220, 60, 220));
        }
    }
}

fn center_window(app: &mut RayEtch, ctx: &egui::Context) {
    let Some(mut cf) = app.center_finder.clone() else { return };
    let mut open = true;
    let mut close: Option<bool> = None;
    let mut take = false;
    let mut jog = false;
    let taken = cf.pts.len();
    crate::theme::centered(ctx, "center_finder", egui::Window::new(tr("Trova centro")).open(&mut open).resizable(false).collapsible(false)).show(ctx, |ui| {
        ui.set_width(460.0);
        ui.vertical_centered(|ui| {
            let text = match taken {
                0 => tr("Sposta la testa del laser in un punto all'esterno della circonferenza."),
                1 => tr("Sposta la testa del laser in un nuovo punto all'esterno della circonferenza. Più sono distanti, più è preciso."),
                2 => tr("Sposta la testa del laser in un terzo punto all'esterno della circonferenza. Più sono distanti, più è preciso."),
                _ => tr("Centro trovato."),
            };
            ui.add_space(6.0);
            ui.label(egui::RichText::new(text).size(15.0));
            ui.add_space(8.0);
            diagram(ui, taken, cf.center.is_some());
            ui.add_space(8.0);
            if cf.error {
                ui.label(egui::RichText::new(tr("Impossibile calcolare il centro: i tre punti sono allineati. Ripristina e riprova.")).color(Color32::from_rgb(230, 70, 60)));
            }
            if taken < 3 {
                let label = match taken {
                    0 => tr("Imposta il primo punto della circonferenza"),
                    1 => tr("Imposta il secondo punto della circonferenza"),
                    _ => tr("Imposta il terzo punto della circonferenza"),
                };
                let can = app.connected.is_some() && app.head_pos.is_some();
                let r = ui.add_enabled(can, egui::Button::new(egui::RichText::new(label).size(15.0)).min_size(vec2(440.0, 40.0)));
                if r.clicked() {
                    take = true;
                }
                if !can {
                    ui.label(egui::RichText::new(tr("Collega il laser: serve la posizione della testa.")).small().color(crate::theme::p().text_dim));
                }
            } else if let Some(c) = cf.center {
                ui.horizontal(|ui| {
                    ui.label(tr("Posizione calcolata:"));
                    ui.label(egui::RichText::new(format!("X: {:.1}, Y: {:.1}", c[0], c[1])).strong());
                });
                if ui.add(egui::Button::new(tr("Sposta al centro del cerchio")).min_size(vec2(440.0, 34.0))).clicked() {
                    jog = true;
                }
                crate::panels::switch(ui, &mut cf.add_circle, tr("Aggiungi un cerchio guida al progetto"));
            }
        });
        ui.add_space(10.0);
        ui.horizontal(|ui| {
            if ui.add_sized(vec2(100.0, 26.0), egui::Button::new(tr("Ripristina"))).clicked() {
                let add = cf.add_circle;
                cf = CenterFinder { add_circle: add, ..Default::default() };
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.add_enabled(cf.center.is_some(), egui::Button::new(egui::RichText::new("OK").strong()).min_size(vec2(90.0, 26.0))).clicked() {
                    close = Some(true);
                }
                if ui.add_sized(vec2(90.0, 26.0), egui::Button::new(crate::i18n::cancel())).clicked() {
                    close = Some(false);
                }
            });
        });
    });
    if !open {
        close = Some(false);
    }
    if take {
        if let Some(h) = app.head_pos {
            cf.error = false;
            cf.pts.push(h);
            if cf.pts.len() == 3 {
                cf.center = circle_center(cf.pts[0], cf.pts[1], cf.pts[2]);
                if cf.center.is_none() {
                    // the original starts over on a failure (ComputeCenter clears the points)
                    let add = cf.add_circle;
                    cf = CenterFinder { add_circle: add, error: true, ..Default::default() };
                }
            }
        }
    }
    if jog {
        if let Some(c) = cf.center {
            app.jog_to_laser_point(c);
        }
    }
    match close {
        Some(true) => {
            if let (true, Some(c)) = (cf.add_circle, cf.center) {
                let d = guide_diameter(&cf.pts, c);
                let at = crate::lasertools::machine_to_design(app, c);
                app.checkpoint_now();
                let id = app.doc.add_shape(Shape::new(0, Geometry::Ellipse { rx: d / 2.0, ry: d / 2.0 }, GUIDE_LAYER, at[0], at[1]));
                app.selection = vec![id];
                app.status = trf("Cerchio guida aggiunto: diametro {} mm", &[&format!("{d:.1}")]);
            }
            app.center_finder = None;
        }
        Some(false) => app.center_finder = None,
        None => app.center_finder = Some(cf),
    }
}

// ------------------------------------------------------------------ Impostazioni macchina

/// The GRBL 1.1 settings, with what each is (Italian, English) and its unit; others the
/// controller reports are shown by number only.
pub const GRBL_SETTINGS: &[(u32, &str, &str, &str)] = &[
    (0, "Durata impulso di passo", "Step pulse time", "µs"),
    (1, "Ritardo spegnimento motori", "Step idle delay", "ms"),
    (2, "Inverti impulso di passo (maschera)", "Step pulse invert (mask)", ""),
    (3, "Inverti direzione (maschera)", "Step direction invert (mask)", ""),
    (4, "Inverti abilitazione motori", "Invert step enable pin", ""),
    (5, "Inverti finecorsa", "Invert limit pins", ""),
    (6, "Inverti sonda", "Invert probe pin", ""),
    (10, "Contenuto del rapporto di stato", "Status report options", ""),
    (11, "Deviazione di giunzione", "Junction deviation", "mm"),
    (12, "Tolleranza degli archi", "Arc tolerance", "mm"),
    (13, "Rapporto in pollici", "Report in inches", ""),
    (20, "Limiti software", "Soft limits", ""),
    (21, "Limiti hardware", "Hard limits", ""),
    (22, "Ciclo di Home", "Homing cycle", ""),
    (23, "Direzione di Home (maschera)", "Homing direction invert (mask)", ""),
    (24, "Velocità di Home lenta (ricerca fine)", "Homing locate feed rate", "mm/min"),
    (25, "Velocità di Home (ricerca)", "Homing search seek rate", "mm/min"),
    (26, "Antirimbalzo di Home", "Homing switch debounce delay", "ms"),
    (27, "Distanza di ritrazione dopo Home", "Homing switch pull-off distance", "mm"),
    (30, "Valore S massimo", "Maximum spindle speed (S)", ""),
    (31, "Valore S minimo", "Minimum spindle speed (S)", ""),
    (32, "Modalità laser", "Laser mode", ""),
    (100, "Passi per mm X", "X steps/mm", "passi/mm"),
    (101, "Passi per mm Y", "Y steps/mm", "passi/mm"),
    (102, "Passi per mm Z", "Z steps/mm", "passi/mm"),
    (110, "Velocità massima X", "X max rate", "mm/min"),
    (111, "Velocità massima Y", "Y max rate", "mm/min"),
    (112, "Velocità massima Z", "Z max rate", "mm/min"),
    (120, "Accelerazione X", "X acceleration", "mm/s²"),
    (121, "Accelerazione Y", "Y acceleration", "mm/s²"),
    (122, "Accelerazione Z", "Z acceleration", "mm/s²"),
    (130, "Corsa massima X", "X max travel", "mm"),
    (131, "Corsa massima Y", "Y max travel", "mm"),
    (132, "Corsa massima Z", "Z max travel", "mm"),
];

fn setting_info(n: u32) -> (&'static str, &'static str) {
    match GRBL_SETTINGS.iter().find(|s| s.0 == n) {
        Some(s) => (if crate::i18n::current() == crate::i18n::Lang::It { s.1 } else { s.2 }, s.3),
        None => ("", ""),
    }
}

#[derive(Clone, Debug, Default)]
pub struct MachineSettings {
    /// what the controller last reported
    pub values: std::collections::BTreeMap<u32, String>,
    /// the person's edits (shown instead of the reported value)
    pub edits: std::collections::BTreeMap<u32, String>,
    pub note: String,
}

/// "$n=value" → (n, value).
pub fn parse_setting(line: &str) -> Option<(u32, String)> {
    let rest = line.trim().strip_prefix('$')?;
    let (n, v) = rest.split_once('=')?;
    let n: u32 = n.trim().parse().ok()?;
    // grblHAL and some builds add a comment after the value: "$0=10 (step pulse)"
    let v = v.split(['(', ' ', ';']).next().unwrap_or("").trim().to_string();
    (!v.is_empty()).then_some((n, v))
}

impl RayEtch {
    pub fn open_machine_settings(&mut self) {
        self.machine_settings = Some(MachineSettings::default());
        self.read_machine_settings();
    }

    fn read_machine_settings(&mut self) {
        if let Some(m) = &mut self.machine_settings {
            m.values.clear();
            m.note = tr("Lettura delle impostazioni…").into();
        }
        self.send_lines(vec!["$$".into()]);
    }

    /// A "$n=value" line the controller sent: kept while the window is open.
    pub fn machine_setting_received(&mut self, line: &str) {
        if let (Some(m), Some((n, v))) = (&mut self.machine_settings, parse_setting(line)) {
            m.values.insert(n, v);
            m.note = trf("{} impostazioni lette dal laser", &[&m.values.len()]);
        }
    }
}

fn machine_window(app: &mut RayEtch, ctx: &egui::Context) {
    let Some(mut m) = app.machine_settings.clone() else { return };
    let mut open = true;
    let (mut read, mut write, mut save, mut load) = (false, false, false, false);
    crate::theme::centered(ctx, "machine_settings", egui::Window::new(tr("Impostazioni macchina")).open(&mut open).resizable(true).default_size(vec2(620.0, 560.0)).collapsible(false)).show(ctx, |ui| {
        ui.label(egui::RichText::new(tr("Queste impostazioni sono salvate nella scheda del laser. Valori sbagliati possono far muovere male la macchina: cambiale solo se sai cosa fanno, e salvane prima una copia.")).color(Color32::from_rgb(230, 120, 60)));
        ui.add_space(6.0);
        let rows: Vec<u32> = m.values.keys().chain(m.edits.keys()).copied().collect::<std::collections::BTreeSet<u32>>().into_iter().collect();
        egui::ScrollArea::vertical().max_height(400.0).auto_shrink([false, false]).show(ui, |ui| {
            egui::Grid::new("ms_grid").num_columns(4).striped(true).spacing(vec2(12.0, 4.0)).show(ui, |ui| {
                ui.label(egui::RichText::new(tr("Codice")).strong());
                ui.label(egui::RichText::new(tr("Impostazione")).strong());
                ui.label(egui::RichText::new(tr("Valore")).strong());
                ui.label(egui::RichText::new(tr("Unità")).strong());
                ui.end_row();
                for n in rows {
                    let (name, unit) = setting_info(n);
                    let reported = m.values.get(&n).cloned().unwrap_or_default();
                    let mut v = m.edits.get(&n).cloned().unwrap_or_else(|| reported.clone());
                    let changed = v != reported;
                    ui.label(format!("${n}"));
                    ui.label(name);
                    let te = egui::TextEdit::singleline(&mut v).desired_width(120.0).text_color_opt(changed.then_some(Color32::from_rgb(230, 140, 40)));
                    if ui.add_sized(vec2(120.0, 22.0), te).changed() {
                        if v == reported {
                            m.edits.remove(&n);
                        } else {
                            m.edits.insert(n, v.clone());
                        }
                    }
                    ui.label(unit);
                    ui.end_row();
                }
            });
        });
        ui.add_space(6.0);
        if !m.note.is_empty() {
            ui.label(egui::RichText::new(&m.note).small().color(crate::theme::p().text_dim));
        }
        ui.horizontal(|ui| {
            let on = app.connected.is_some() && app.job_progress.is_none();
            if ui.add_enabled(on, egui::Button::new(tr("Leggi")).min_size(vec2(90.0, 28.0))).clicked() {
                read = true;
            }
            if ui.add_enabled(on && !m.edits.is_empty(), egui::Button::new(tr("Scrivi")).min_size(vec2(90.0, 28.0))).clicked() {
                write = true;
            }
            if ui.add_enabled(!m.values.is_empty() || !m.edits.is_empty(), egui::Button::new(tr("Salva su file")).min_size(vec2(110.0, 28.0))).clicked() {
                save = true;
            }
            if ui.add(egui::Button::new(tr("Carica da file")).min_size(vec2(110.0, 28.0))).clicked() {
                load = true;
            }
        });
    });
    if read {
        app.machine_settings = Some(m);
        app.read_machine_settings();
        return;
    }
    if write {
        let lines: Vec<String> = m.edits.iter().map(|(n, v)| format!("${n}={v}")).collect();
        let count = lines.len();
        app.send_lines(lines);
        for (n, v) in std::mem::take(&mut m.edits) {
            m.values.insert(n, v);
        }
        m.note = trf("{} impostazioni scritte nel laser", &[&count]);
    }
    if save {
        let mut all = m.values.clone();
        all.extend(m.edits.clone());
        let text: String = all.iter().map(|(n, v)| format!("${n}={v}\n")).collect();
        if let Some(p) = rfd::FileDialog::new().add_filter(tr("Impostazioni macchina"), &["txt"]).set_file_name("impostazioni-macchina.txt").save_file() {
            m.note = match std::fs::write(&p, text) {
                Ok(()) => trf("Salvate in {}", &[&p.display()]),
                Err(e) => trf("Impossibile salvare: {}", &[&e]),
            };
        }
    }
    if load {
        if let Some(p) = rfd::FileDialog::new().add_filter(tr("Impostazioni macchina"), &["txt"]).pick_file() {
            match std::fs::read_to_string(&p) {
                Ok(s) => {
                    let mut k = 0;
                    for (n, v) in s.lines().filter_map(parse_setting) {
                        if m.values.get(&n) != Some(&v) {
                            m.edits.insert(n, v);
                            k += 1;
                        }
                    }
                    m.note = trf("{} valori diversi caricati: premi Scrivi per mandarli al laser", &[&k]);
                }
                Err(e) => m.note = trf("Impossibile leggere il file: {}", &[&e]),
            }
        }
    }
    app.machine_settings = if open { Some(m) } else { None };
}

pub fn windows(app: &mut RayEtch, ctx: &egui::Context) {
    center_window(app, ctx);
    machine_window(app, ctx);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn three_points_give_the_circle_centre() {
        let c = [40.0, -12.0];
        let r = 25.0;
        let at = |deg: f64| [c[0] + r * deg.to_radians().cos(), c[1] + r * deg.to_radians().sin()];
        let found = circle_center(at(10.0), at(130.0), at(250.0)).unwrap();
        assert!((found[0] - c[0]).abs() < 1e-9 && (found[1] - c[1]).abs() < 1e-9);
        assert!((guide_diameter(&[at(10.0), at(130.0), at(250.0)], found) - 50.0).abs() < 1e-9);
        // three points on a line have no circle
        assert!(circle_center([0.0, 0.0], [1.0, 1.0], [2.0, 2.0]).is_none());
    }

    #[test]
    fn settings_lines_are_read() {
        assert_eq!(parse_setting("$110=6000.000"), Some((110, "6000.000".into())));
        assert_eq!(parse_setting("$32=1 (laser mode)"), Some((32, "1".into())));
        assert_eq!(parse_setting("ok"), None);
        assert_eq!(parse_setting("$N0="), None);
    }
}
