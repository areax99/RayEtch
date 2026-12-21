//! The Sposta panel, laid out like the original's Move window (the person's picture 71):
//! "Ottieni posizione" with X / Y / Z / U, "Sposta nella posizione" X Y and "Vai a",
//! "Posizioni salvate" with "Gestisci", the jog pad (turns of a rotary A axis in the top corners,
//! Z down / up in the bottom ones), Distanza / Velocità and Distanza Z / Velocità Z, then
//! "Imposta origine", "Cancella origine" and "Imposta posizione fine".
//!
//! GRBL commands: the origin is set with G10 L20 P1 X0 Y0 (Protocol_GRBL::ZeroAxis 0x10062bd88)
//! and cleared with G10 L2 P1 X0 Y0 (the work offset back to the machine's zero); the finish
//! position is the device's UserFinishX / UserFinishY (EnableUserFinish), used at the end of a
//! job in absolute coordinates.

use crate::app::RayEtch;
use crate::i18n::{dv, tr, trf};
use crate::icons::Ic;
use eframe::egui::{self, vec2};
use serde::{Deserialize, Serialize};

/// A named place the laser can be sent to.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct SavedPos {
    pub name: String,
    pub x: f64,
    pub y: f64,
}

const POSITIONS_FILE: &str = "saved_positions.json";

pub fn load_positions() -> Vec<SavedPos> {
    crate::i18n::load_json(POSITIONS_FILE).unwrap_or_default()
}

fn save_positions(v: &[SavedPos]) {
    crate::i18n::save_json(POSITIONS_FILE, &v);
}

/// The "Gestisci" window: the saved positions, a new one from the head's position or typed.
#[derive(Clone, Debug, Default)]
pub struct PositionsWin {
    pub name: String,
    pub x: f64,
    pub y: f64,
}

/// GRBL "clear origin": the work offset back to the machine's own zero.
pub fn clear_origin_lines() -> Vec<String> {
    vec!["G10 L2 P1 X0 Y0".into()]
}

fn num2(v: f64) -> String {
    format!("{v:.2}").replace('.', &crate::i18n::decimal_char().to_string())
}

impl RayEtch {
    /// A relative jog of one axis letter by `d` mm.
    fn jog_axis(&mut self, axis: char, d: f64, speed: f64) {
        self.send_lines(vec![format!("$J=G91 G21 {axis}{} F{}", crate::gcode::num(d), crate::gcode::num(speed))]);
    }
}

pub fn move_tab(app: &mut RayEtch, ui: &mut egui::Ui) {
    let connected = app.connected.is_some();
    // every row is sized from the room there is, minus its gaps: a row wider than the panel
    // made the side panel grow a little each frame
    let w = ui.available_width() - 24.0;
    // --- position
    ui.horizontal(|ui| {
        if ui.add_enabled(connected, egui::Button::new(tr("Ottieni posizione")).min_size(vec2(150.0, 24.0))).clicked() {
            app.laser.send(crate::laser::Cmd::Realtime(b'?'));
        }
        let p = app.head_pos.unwrap_or([0.0, 0.0]);
        let z = app.head_z.unwrap_or(0.0);
        let col = ((w - 150.0 - 4.0 * 10.0) / 4.0).max(50.0);
        for (l, v) in [("X", p[0]), ("Y", p[1]), ("Z", z), ("U", 0.0)] {
            ui.add_sized(vec2(col, 24.0), egui::Label::new(format!("{l}: {}", num2(v))));
        }
    });
    ui.horizontal(|ui| {
        ui.add_sized(vec2(150.0, 24.0), egui::Label::new(tr("Sposta nella posizione")));
        let fw = ((w - 150.0 - 100.0 - 60.0) / 2.0).max(50.0);
        ui.label("X");
        ui.add_sized(vec2(fw, 22.0), dv(&mut app.goto_pos[0]).speed(0.5).range(-10000.0..=10000.0).fixed_decimals(2));
        ui.label("Y");
        ui.add_sized(vec2(fw, 22.0), dv(&mut app.goto_pos[1]).speed(0.5).range(-10000.0..=10000.0).fixed_decimals(2));
        if ui.add_enabled(connected, egui::Button::new(tr("Vai a")).min_size(vec2(100.0, 22.0))).clicked() {
            let p = app.goto_pos;
            app.send_lines(vec![crate::gcode::jog_line(true, p[0], p[1], app.jog_speed)]);
        }
    });
    ui.horizontal(|ui| {
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if ui.add(egui::Button::new(tr("Gestisci")).min_size(vec2(100.0, 22.0))).clicked() {
                let p = app.head_pos.unwrap_or(app.goto_pos);
                app.positions_window = Some(PositionsWin { name: String::new(), x: p[0], y: p[1] });
            }
            let shown = app.saved_pos_sel.and_then(|i| app.saved_positions.get(i)).map(|s| s.name.clone()).unwrap_or_default();
            let mut pick: Option<usize> = None;
            egui::ComboBox::from_id_salt("saved_pos").width((w - 330.0).max(100.0)).selected_text(shown).show_ui(ui, |ui| {
                for (i, s) in app.saved_positions.iter().enumerate() {
                    if ui.selectable_label(app.saved_pos_sel == Some(i), format!("{}  ({}, {})", s.name, num2(s.x), num2(s.y))).clicked() {
                        pick = Some(i);
                    }
                }
            });
            // a saved position fills the target; "Vai a" sends the laser there
            if let Some(i) = pick {
                app.saved_pos_sel = Some(i);
                let s = &app.saved_positions[i];
                app.goto_pos = [s.x, s.y];
            }
            ui.label(tr("Posizioni salvate:"));
        });
    });
    ui.add_space(6.0);
    ui.separator();
    ui.add_space(10.0);
    // --- jog pad and its distances
    let d = app.jog_dist;
    let z_on = app.doc.device.enable_z;
    let a_on = app.doc.device.rotary.enabled && app.doc.device.rotary.axis == 2;
    ui.horizontal(|ui| {
        ui.add_space(((w - 560.0) / 2.0).max(10.0));
        ui.add_enabled_ui(connected, |ui| {
            egui::Grid::new("jog").spacing(vec2(3.0, 3.0)).show(ui, |ui| {
                let cell = |ui: &mut egui::Ui, ic: Ic, on: bool, tip: &str| ui.add_enabled_ui(on, |ui| crate::icons::button(ui, ic, vec2(34.0, 30.0), 16.0, tip)).inner;
                if cell(ui, Ic::Turn(false), a_on, tr("Ruota l'asse A (rotazione)")) {
                    app.jog_axis('A', -d, app.jog_speed);
                }
                if cell(ui, Ic::Arrow(0, -1), true, "") {
                    app.jog(0.0, d);
                }
                if cell(ui, Ic::Turn(true), a_on, tr("Ruota l'asse A (rotazione)")) {
                    app.jog_axis('A', d, app.jog_speed);
                }
                ui.end_row();
                if cell(ui, Ic::Arrow(-1, 0), true, "") {
                    app.jog(-d, 0.0);
                }
                if cell(ui, Ic::Home, true, tr("Home")) {
                    app.send_lines(vec![crate::gcode::HOME_CMD.into()]);
                }
                if cell(ui, Ic::Arrow(1, 0), true, "") {
                    app.jog(d, 0.0);
                }
                ui.end_row();
                if cell(ui, Ic::ZMove(false), z_on, tr("Z giù")) {
                    app.jog_axis('Z', -app.jog_z_dist, app.jog_z_speed);
                }
                if cell(ui, Ic::Arrow(0, 1), true, "") {
                    app.jog(0.0, -d);
                }
                if cell(ui, Ic::ZMove(true), z_on, tr("Z su")) {
                    app.jog_axis('Z', app.jog_z_dist, app.jog_z_speed);
                }
                ui.end_row();
            });
        });
        ui.add_space(30.0);
        egui::Grid::new("jog_vals").num_columns(3).spacing(vec2(6.0, 4.0)).show(ui, |ui| {
            let right = |ui: &mut egui::Ui, t: &str| {
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| ui.label(t));
            };
            right(ui, tr("Distanza"));
            ui.add_sized(vec2(90.0, 20.0), dv(&mut app.jog_dist).speed(0.5).range(0.01..=1000.0).fixed_decimals(2));
            ui.label("mm");
            ui.end_row();
            right(ui, tr("Velocità"));
            ui.add_sized(vec2(90.0, 20.0), dv(&mut app.jog_speed).speed(10.0).range(1.0..=100000.0).max_decimals(0));
            ui.label("mm/m");
            ui.end_row();
            ui.add_enabled_ui(z_on, |ui| right(ui, tr("Distanza Z")));
            ui.add_enabled_ui(z_on, |ui| ui.add_sized(vec2(90.0, 20.0), dv(&mut app.jog_z_dist).speed(0.1).range(0.01..=200.0).fixed_decimals(2)));
            ui.add_enabled_ui(z_on, |ui| ui.label("mm"));
            ui.end_row();
            ui.add_enabled_ui(z_on, |ui| right(ui, tr("Velocità Z")));
            ui.add_enabled_ui(z_on, |ui| ui.add_sized(vec2(90.0, 20.0), dv(&mut app.jog_z_speed).speed(5.0).range(1.0..=20000.0).max_decimals(0)));
            ui.add_enabled_ui(z_on, |ui| ui.label("mm/m"));
            ui.end_row();
        });
    });
    ui.add_space(16.0);
    // --- origin and finish
    ui.horizontal(|ui| {
        let bw = ((w - 40.0) / 3.0).min(190.0);
        ui.add_space(((w - 3.0 * bw - 16.0) / 2.0).max(0.0));
        ui.add_enabled_ui(connected, |ui| {
            if ui.add_sized(vec2(bw, 40.0), egui::Button::new(tr("Imposta\norigine"))).clicked() {
                app.send_lines(crate::gcode::zero_axes_lines());
            }
            if ui.add_sized(vec2(bw, 40.0), egui::Button::new(tr("Cancella\norigine"))).clicked() {
                app.send_lines(clear_origin_lines());
            }
        });
        let can_finish = app.head_pos.is_some();
        if ui.add_enabled(can_finish, egui::Button::new(tr("Imposta\nposizione fine")).min_size(vec2(bw, 40.0))).clicked() {
            if let Some(p) = app.head_pos {
                app.doc.device.finish_pos = Some(p);
                app.status = trf("Posizione di fine lavoro: X {} Y {}", &[&num2(p[0]), &num2(p[1])]);
            }
        }
    });
    if let Some(f) = app.doc.device.finish_pos {
        ui.horizontal(|ui| {
            ui.label(egui::RichText::new(trf("Fine lavoro in X {} Y {}", &[&num2(f[0]), &num2(f[1])])).small().color(crate::theme::p().text_dim));
            if ui.small_button(tr("Usa l'origine")).clicked() {
                app.doc.device.finish_pos = None;
            }
        });
    }
    ui.add_space(10.0);
    // the fire button (RayEtch keeps it here; the original has it in the toolbar)
    ui.horizontal(|ui| {
        let ctx = ui.ctx().clone();
        if ui.add_enabled(connected, egui::Button::new(tr("Fuoco acceso"))).clicked() {
            crate::sysmenu::run(app, &ctx, "fire_on");
        }
        if ui.add_enabled(connected, egui::Button::new(tr("Fuoco spento"))).clicked() {
            crate::sysmenu::run(app, &ctx, "fire_off");
        }
    });
}

/// "Gestisci": add the head's position (or one typed) under a name, remove saved ones.
pub fn positions_window(app: &mut RayEtch, ctx: &egui::Context) {
    let Some(mut w) = app.positions_window.clone() else { return };
    let mut open = true;
    let mut remove: Option<usize> = None;
    let mut add = false;
    crate::theme::centered(ctx, "saved_positions", egui::Window::new(tr("Posizioni salvate")).open(&mut open).resizable(false).collapsible(false)).show(ctx, |ui| {
        ui.set_min_width(380.0);
        if app.saved_positions.is_empty() {
            ui.label(egui::RichText::new(tr("Nessuna posizione salvata.")).color(crate::theme::p().text_dim));
        }
        egui::Grid::new("pos_list").num_columns(4).spacing(vec2(10.0, 4.0)).show(ui, |ui| {
            for (i, s) in app.saved_positions.iter().enumerate() {
                ui.label(&s.name);
                ui.label(format!("X {}", num2(s.x)));
                ui.label(format!("Y {}", num2(s.y)));
                if crate::icons::button(ui, Ic::Trash, vec2(26.0, 22.0), 14.0, tr("Elimina")) {
                    remove = Some(i);
                }
                ui.end_row();
            }
        });
        ui.separator();
        ui.horizontal(|ui| {
            ui.label(tr("Nome"));
            ui.add(egui::TextEdit::singleline(&mut w.name).desired_width(140.0));
            ui.label("X");
            ui.add(dv(&mut w.x).speed(0.5).fixed_decimals(2));
            ui.label("Y");
            ui.add(dv(&mut w.y).speed(0.5).fixed_decimals(2));
        });
        ui.horizontal(|ui| {
            if ui.add_enabled(app.head_pos.is_some(), egui::Button::new(tr("Usa la posizione del laser"))).clicked() {
                if let Some(p) = app.head_pos {
                    w.x = p[0];
                    w.y = p[1];
                }
            }
            if ui.add_enabled(!w.name.trim().is_empty(), egui::Button::new(tr("Aggiungi"))).clicked() {
                add = true;
            }
        });
    });
    if let Some(i) = remove {
        app.saved_positions.remove(i);
        app.saved_pos_sel = None;
        save_positions(&app.saved_positions);
    }
    if add {
        let name = w.name.trim().to_string();
        app.saved_positions.retain(|s| s.name != name);
        app.saved_positions.push(SavedPos { name, x: w.x, y: w.y });
        save_positions(&app.saved_positions);
        w.name.clear();
    }
    app.positions_window = if open { Some(w) } else { None };
}
