//! The Test intervallo and Generatore test del materiale windows, laid out like the original's.

use crate::app::RayEtch;
use crate::i18n::{dv, tr, trf};
use crate::lasertest::*;
use crate::model::*;
use crate::theme;
use eframe::egui::{self, Color32, vec2};

/// Settings file for the interval test (the original keeps IntervalTest_* preferences).
const INTERVAL_FILE: &str = "interval_test.json";
const PRESETS_FILE: &str = "material_test_presets.json";
/// Names of the built-in presets, in the original's list order.
const BUILTIN_PRESETS: [&str; 4] = ["CO2 - Test di taglio", "CO2 - Test di incisione", "Diodo - Test di taglio", "Diodo - Test di incisione"];

impl RayEtch {
    /// MainWindow::on_actionInterval_Test_triggered 0x10068bbfc.
    pub fn open_interval_test(&mut self) {
        self.interval_test = Some(crate::i18n::load_json(INTERVAL_FILE).unwrap_or_default());
    }

    /// MainWindow::on_actionMaterial_Test_triggered 0x10068c29c.
    pub fn open_material_test(&mut self) {
        if self.material_test.is_none() {
            self.material_test = Some(MaterialTest::new(&self.doc.device));
        }
    }
}

fn big_icon(ui: &mut egui::Ui, ic: crate::icons::Ic, text: &str, w: f32, h: f32) -> bool {
    crate::icons::text_button(ui, ic, text, vec2(w, h), None, 14.0, "")
}

fn big(ui: &mut egui::Ui, text: &str, w: f32, h: f32) -> bool {
    ui.add_sized(vec2(w, h), egui::Button::new(text)).clicked()
}

/// The test windows. Their buttons work on the test's own document, never on the project.
pub fn windows(app: &mut RayEtch, ctx: &egui::Context) {
    interval_window(app, ctx);
    material_window(app, ctx);
    focus_window(app, ctx);
}

/// Settings file for the focus test (the original keeps FocusTest_* preferences).
const FOCUS_FILE: &str = "focus_test.json";

impl RayEtch {
    /// Strumenti laser › Prova messa a fuoco (FocusTest, showEvent 0x100d1ce24).
    pub fn open_focus_test(&mut self) {
        self.focus_test = Some(crate::i18n::load_json(FOCUS_FILE).unwrap_or_default());
    }
}

/// Prova messa a fuoco: lines engraved at heights from Z iniziale to Z finale, each labelled.
/// It needs a Z axis: without one the original warns "For the focus test to work, Z axis must
/// be enabled in Edit > Device Settings" and closes; here the warning stays in the window and
/// only the laser buttons are off, so the pattern can still be previewed.
fn focus_window(app: &mut RayEtch, ctx: &egui::Context) {
    let Some(mut t) = app.focus_test.clone() else { return };
    let z_on = app.doc.device.enable_z;
    let mut open = true;
    let mut act: Option<Act> = None;
    let mut close: Option<bool> = None;
    theme::centered(ctx, "focus_test", egui::Window::new(tr("Prova messa a fuoco")).open(&mut open).resizable(false).collapsible(false)).show(ctx, |ui| {
        ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Extend);
        if !z_on {
            ui.label(egui::RichText::new(tr("L'asse Z non è abilitato")).strong().color(Color32::from_rgb(230, 70, 60)));
            ui.label(tr("Per la prova di messa a fuoco l'asse Z deve essere abilitato in Impostazioni periferica."));
            ui.add_space(6.0);
        }
        egui::Grid::new("ft_grid").num_columns(6).spacing(vec2(8.0, 8.0)).show(ui, |ui| {
            ui.label(tr("Z iniziale:"));
            ui.add_sized(vec2(90.0, 22.0), dv(&mut t.start_z).speed(0.1).range(-50.0..=50.0).min_decimals(2).max_decimals(2));
            ui.label("mm");
            ui.label(tr("Z finale:"));
            ui.add_sized(vec2(90.0, 22.0), dv(&mut t.end_z).speed(0.1).range(-50.0..=50.0).min_decimals(2).max_decimals(2));
            ui.label("mm");
            ui.end_row();
            ui.label(tr("Velocità:"));
            crate::panels::speed_field(ui, &mut t.speed, 0, Some(90.0));
            ui.label(if crate::panels::speed_value(60.0) == 1.0 { "mm/s" } else { "mm/min" });
            ui.label(tr("Passi:"));
            ui.add_sized(vec2(90.0, 22.0), dv(&mut t.steps).range(1..=50));
            ui.label("");
            ui.end_row();
            ui.label(tr("Potenza min:"));
            ui.add_sized(vec2(90.0, 22.0), dv(&mut t.min_power).speed(0.5).range(0.0..=100.0).min_decimals(1).max_decimals(1));
            ui.label("%");
            ui.label(tr("Potenza max:"));
            ui.add_sized(vec2(90.0, 22.0), dv(&mut t.max_power).speed(0.5).range(0.0..=100.0).min_decimals(1).max_decimals(1));
            ui.label("%");
            ui.end_row();
        });
        ui.add_space(4.0);
        let n = |v: f64| MtParam::Power.fmt(v);
        ui.label(egui::RichText::new(trf("{} linee, da {} a {} mm, ogni {} mm", &[&(t.steps.max(1) + 1), &n(t.start_z), &n(t.end_z), &MtParam::Interval.fmt((t.end_z - t.start_z) / t.steps.max(1) as f64)])).small().color(theme::p().text_dim));
        ui.add_space(6.0);
        let w = (ui.available_width() - 24.0) / 4.0;
        ui.horizontal(|ui| {
            if big(ui, tr("Anteprima"), w, 30.0) {
                act = Some(Act::Preview);
            }
            ui.add_enabled_ui(z_on, |ui| {
                if big(ui, tr("Inquadra"), w, 30.0) {
                    act = Some(Act::Frame);
                }
                if big_icon(ui, crate::icons::Ic::Play, tr("Avvio"), w, 30.0) {
                    act = Some(Act::Start);
                }
            });
            if big(ui, tr("Salva G-code"), w, 30.0) {
                act = Some(Act::Save);
            }
        });
        ui.add_space(8.0);
        ui.allocate_ui_with_layout(vec2(ui.available_width(), 28.0), egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if ui.add_sized(vec2(90.0, 26.0), egui::Button::new(egui::RichText::new("OK").strong())).clicked() {
                close = Some(true);
            }
            if ui.add_sized(vec2(90.0, 26.0), egui::Button::new(crate::i18n::cancel())).clicked() {
                close = Some(false);
            }
        });
    });
    if !open {
        close = Some(false);
    }
    if let Some(a) = act {
        let doc = t.build(&app.doc);
        run(app, doc, a, "focus-test.gc");
    }
    match close {
        // OK keeps the values for next time (on_FocusTest_accepted 0x100d1d91c)
        Some(true) => {
            crate::i18n::save_json(FOCUS_FILE, &t);
            app.focus_test = None;
        }
        Some(false) => app.focus_test = None,
        None => app.focus_test = Some(t),
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Act {
    Preview,
    Frame,
    Start,
    Pause,
    Stop,
    Save,
}

fn run(app: &mut RayEtch, doc: Document, act: Act, file: &str) {
    match act {
        Act::Preview => app.preview_test(doc),
        Act::Frame => app.frame_test(&doc),
        Act::Start => app.start_test(&doc),
        Act::Pause => app.pause_toggle(),
        Act::Stop => app.stop_job(),
        Act::Save => app.save_test_gcode(&doc, file),
    }
}

fn interval_window(app: &mut RayEtch, ctx: &egui::Context) {
    let Some(mut t) = app.interval_test.clone() else { return };
    let mut open = true;
    let mut act: Option<Act> = None;
    let mut close: Option<bool> = None;
    theme::centered(ctx, "interval_test", egui::Window::new(tr("Test di intervallo")).open(&mut open).resizable(false).collapsible(false)).show(ctx, |ui| {
        ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Extend);
        egui::Grid::new("it_grid").num_columns(6).spacing(vec2(8.0, 8.0)).show(ui, |ui| {
            ui.label(tr("Velocità:"));
            crate::panels::speed_field(ui, &mut t.speed, 0, Some(110.0));
            ui.label(if crate::panels::speed_value(60.0) == 1.0 { "mm/s" } else { "mm/min" });
            ui.label(tr("Intervallo min:"));
            ui.add_sized(vec2(80.0, 22.0), dv(&mut t.min_interval).speed(0.001).range(0.01..=5.0).min_decimals(2).max_decimals(3));
            ui.label("mm");
            ui.end_row();
            ui.label(tr("Potenza:"));
            ui.add_sized(vec2(110.0, 22.0), dv(&mut t.power).speed(0.5).range(0.0..=100.0).min_decimals(1).max_decimals(1));
            ui.label("%");
            ui.label(tr("Intervallo massimo:"));
            ui.add_sized(vec2(80.0, 22.0), dv(&mut t.max_interval).speed(0.001).range(0.01..=5.0).min_decimals(2).max_decimals(3));
            ui.label("mm");
            ui.end_row();
            ui.label(tr("Passi:"));
            ui.add_sized(vec2(110.0, 22.0), dv(&mut t.steps).range(1..=50));
            ui.label("");
            ui.label(tr("Dimensione:"));
            ui.add_sized(vec2(80.0, 22.0), dv(&mut t.size).speed(0.5).range(1.0..=100.0).max_decimals(1));
            ui.label("mm");
            ui.end_row();
        });
        ui.separator();
        ui.horizontal(|ui| {
            ui.add_space(90.0);
            ui.radio_value(&mut t.dithered, false, tr("Riempimento semplice"));
            ui.add_space(60.0);
            ui.radio_value(&mut t.dithered, true, tr("Immagine dithering"));
        });
        ui.add_space(6.0);
        let w = (ui.available_width() - 16.0) / 3.0;
        ui.horizontal(|ui| {
            if big(ui, tr("Anteprima"), w, 30.0) {
                act = Some(Act::Preview);
            }
            if big(ui, tr("Inquadra"), w, 30.0) {
                act = Some(Act::Frame);
            }
            if big_icon(ui, crate::icons::Ic::Play, tr("Avvio"), w, 30.0) {
                act = Some(Act::Start);
            }
        });
        let w2 = (ui.available_width() - 8.0) / 2.0;
        ui.horizontal(|ui| {
            // "Invia" uploads to the controller's memory; a GRBL laser has none, so it runs the job
            if crate::icons::text_button(ui, crate::icons::Ic::Upload, tr("Invia"), vec2(w2, 30.0), None, 14.0, tr("Invia il test al laser e avvialo")) {
                act = Some(Act::Start);
            }
            if big(ui, tr("Salva"), w2, 30.0) {
                act = Some(Act::Save);
            }
        });
        ui.add_space(8.0);
        ui.allocate_ui_with_layout(vec2(ui.available_width(), 28.0), egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if ui.add_sized(vec2(90.0, 26.0), egui::Button::new(egui::RichText::new("OK").strong())).clicked() {
                close = Some(true);
            }
            if ui.add_sized(vec2(90.0, 26.0), egui::Button::new(crate::i18n::cancel())).clicked() {
                close = Some(false);
            }
        });
    });
    if !open {
        close = Some(false);
    }
    if let Some(a) = act {
        let doc = t.build(&app.doc);
        run(app, doc, a, "interval-test.gc");
    }
    match close {
        // OK keeps the values for next time (on_IntervalTest_accepted 0x100d387cc)
        Some(true) => {
            crate::i18n::save_json(INTERVAL_FILE, &t);
            app.interval_test = None;
        }
        Some(false) => app.interval_test = None,
        None => app.interval_test = Some(t),
    }
}

fn axis_box(ui: &mut egui::Ui, id: &str, a: &mut Axis, columns: bool, center_enabled: bool) -> bool {
    let start = a.param;
    egui::Frame::new().fill(crate::theme::p().field).corner_radius(4.0).inner_margin(egui::Margin::same(10)).show(ui, |ui| {
        egui::Grid::new(id).num_columns(2).spacing(vec2(8.0, 8.0)).show(ui, |ui| {
            ui.label(tr("Cont.:"));
            ui.add_sized(vec2(150.0, 22.0), dv(&mut a.count).range(1..=20));
            ui.end_row();
            ui.label(tr("Param.:"));
            let before = a.param;
            egui::ComboBox::from_id_salt((id, "param")).width(140.0).selected_text(a.param.label()).show_ui(ui, |ui| {
                // a GRBL laser has no frequency setting, so it isn't offered (showEvent removes it)
                for p in [MtParam::Speed, MtParam::Power, MtParam::Interval, MtParam::Passes] {
                    ui.selectable_value(&mut a.param, p, p.label());
                }
            });
            if a.param != before {
                // new parameter: Min / Max start from its defaults (UpdateControls 0x100d42b9c)
                (a.min, a.max) = a.param.default_range();
            }
            ui.end_row();
            let (range, dec, step) = match a.param {
                MtParam::Speed => (1.0..=100000.0, 0, 10.0),
                MtParam::Power => (0.0..=100.0, 1, 0.5),
                MtParam::Interval => (0.01..=5.0, 3, 0.001),
                MtParam::Passes => (1.0..=100.0, 0, 1.0),
                MtParam::Frequency => (1.0..=1000.0, 1, 1.0),
            };
            let unit = a.param.unit();
            ui.label(tr("Min:"));
            ui.add_sized(vec2(150.0, 22.0), dv(&mut a.min).speed(step).range(range.clone()).max_decimals(dec).suffix(format!(" {unit}")));
            ui.end_row();
            ui.label(tr("Max:"));
            ui.add_sized(vec2(150.0, 22.0), dv(&mut a.max).speed(step).range(range).max_decimals(dec).suffix(format!(" {unit}")));
            ui.end_row();
            ui.label(if columns { tr("Larghezza:") } else { tr("Altezza:") });
            ui.add_sized(vec2(150.0, 22.0), dv(&mut a.size).speed(0.1).range(0.5..=200.0).min_decimals(2).max_decimals(2).suffix(" mm"));
            ui.end_row();
            ui.label(if columns { tr("Centro X:") } else { tr("Centro Y:") });
            let r = ui.add_enabled_ui(center_enabled, |ui| ui.add_sized(vec2(150.0, 22.0), dv(&mut a.center).speed(0.5).range(-10000.0..=10000.0).max_decimals(1).suffix(" mm"))).inner;
            if !center_enabled {
                r.on_disabled_hover_text(tr("Per usare questa impostazione, l'origine deve essere 'Coordinate assolute'."));
            }
            ui.end_row();
        });
    });
    a.param != start
}

/// "00 Modifica impostazione materiale": the layer number on its palette colour, then the words.
fn layer_button(ui: &mut egui::Ui, layer: usize, text: &str) -> bool {
    let bg = if layer == 0 { Color32::BLACK } else { crate::canvas::layer_color(layer) };
    let mut job = egui::text::LayoutJob::default();
    egui::RichText::new(format!(" {:02} ", layer)).color(Color32::WHITE).background_color(bg).append_to(&mut job, ui.style(), egui::FontSelection::Default, egui::Align::Center);
    egui::RichText::new(format!("  {text}")).append_to(&mut job, ui.style(), egui::FontSelection::Default, egui::Align::Center);
    ui.add_sized(vec2(270.0, 30.0), egui::Button::new(job)).clicked()
}

fn material_window(app: &mut RayEtch, ctx: &egui::Context) {
    let Some(mut t) = app.material_test.clone() else { return };
    let mut open = true;
    let mut act: Option<Act> = None;
    let mut close = false;
    // Centro X / Y only mean something with absolute coordinates (MaterialTest::showEvent 0x100d3fc18)
    let center_enabled = app.job_opts.start_from == crate::gcode::StartFrom::AbsoluteCoords;
    let (ow, oh) = t.output_size(&app.doc);
    // which of the three settings to open in the cut-settings editor (as the original does)
    let mut edit: Option<usize> = None;
    let mut sel = app.material_preset_sel.clone();
    let mut save_preset = false;
    let mut delete_preset = false;
    theme::centered(ctx, "material_test", egui::Window::new(tr("Generatore test del materiale")).open(&mut open).resizable(false).collapsible(false)).show(ctx, |ui| {
        ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Extend);
        ui.horizontal(|ui| {
            ui.label(tr("Impostazioni predefinite"));
            egui::ComboBox::from_id_salt("mt_preset").width(260.0).selected_text(sel.clone()).show_ui(ui, |ui| {
                ui.add_enabled(false, egui::Label::new(tr("-----Impostazioni predefinite integrate-----")));
                for (i, name) in BUILTIN_PRESETS.iter().enumerate() {
                    let name = tr(name);
                    if ui.selectable_label(sel == name, name).clicked() {
                        sel = name.to_string();
                        t.preset(i);
                    }
                }
                ui.add_enabled(false, egui::Label::new(tr("-------Impostazioni predefinite utente-------")));
                for (name, p) in &app.material_presets {
                    if ui.selectable_label(&sel == name, name).clicked() {
                        sel = name.clone();
                        let (cx, cy) = (t.cols.center, t.rows.center);
                        t = p.clone();
                        t.cols.center = cx;
                        t.rows.center = cy;
                    }
                }
            });
            if crate::icons::button(ui, crate::icons::Ic::Save, vec2(28.0, 22.0), 14.0, tr("Salva come impostazione predefinita utente (usa il Titolo come nome)")) {
                save_preset = true;
            }
            if crate::icons::button(ui, crate::icons::Ic::Trash, vec2(28.0, 22.0), 14.0, tr("Elimina l'impostazione predefinita utente scelta")) {
                delete_preset = true;
            }
            ui.label(tr("Titolo"));
            ui.add(egui::TextEdit::singleline(&mut t.title).desired_width(260.0));
        });
        // the built-in presets are starting ranges (the person): check them before running
        if BUILTIN_PRESETS.iter().any(|n| tr(n) == sel) {
            ui.label(egui::RichText::new(tr("Valori di partenza: controllali, poi usa Anteprima e Inquadra prima di avviare.")).small().color(theme::p().text_dim));
        }
        ui.add_space(6.0);
        ui.horizontal_top(|ui| {
            ui.vertical(|ui| {
                ui.label(egui::RichText::new(tr("Verticale / Righe")).strong());
                if axis_box(ui, "mt_rows", &mut t.rows, false, center_enabled) {
                    crate::lasertest::keep_axes_apart(&t.rows, &mut t.cols);
                }
            });
            ui.vertical(|ui| {
                ui.label(egui::RichText::new(tr("Orizzontale / Colonne")).strong());
                if axis_box(ui, "mt_cols", &mut t.cols, true, center_enabled) {
                    crate::lasertest::keep_axes_apart(&t.cols, &mut t.rows);
                }
            });
            ui.vertical(|ui| {
                ui.label(egui::RichText::new(tr("Laser")).strong());
                egui::Frame::new().fill(crate::theme::p().field).corner_radius(4.0).inner_margin(egui::Margin::same(10)).show(ui, |ui| {
                    egui::Grid::new("mt_laser").num_columns(2).spacing(vec2(8.0, 8.0)).show(ui, |ui| {
                        if big(ui, tr("Anteprima"), 120.0, 54.0) {
                            act = Some(Act::Preview);
                        }
                        if big(ui, tr("Inquadra"), 120.0, 54.0) {
                            act = Some(Act::Frame);
                        }
                        ui.end_row();
                        if big_icon(ui, crate::icons::Ic::Play, tr("Avvio"), 120.0, 54.0) {
                            act = Some(Act::Start);
                        }
                        if big_icon(ui, if app.paused { crate::icons::Ic::Play } else { crate::icons::Ic::Pause }, if app.paused { tr("Riprendi") } else { tr("Pausa") }, 120.0, 54.0) {
                            act = Some(Act::Pause);
                        }
                        ui.end_row();
                        if big_icon(ui, crate::icons::Ic::Stop, tr("Stop"), 120.0, 54.0) {
                            act = Some(Act::Stop);
                        }
                        if big(ui, tr("Salva"), 120.0, 54.0) {
                            act = Some(Act::Save);
                        }
                        ui.end_row();
                    });
                });
            });
        });
        ui.add_space(6.0);
        ui.allocate_ui_with_layout(vec2(ui.available_width(), 20.0), egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let n = |v: f64| format!("{:.1}", v).replace('.', &crate::i18n::decimal_char().to_string());
            ui.label(trf("Dimensione uscita: {} x {} mm", &[&n(ow), &n(oh)]));
        });
        ui.add_space(4.0);
        ui.horizontal_top(|ui| {
            ui.vertical(|ui| {
                if layer_button(ui, 0, tr("Modifica impostazione materiale")) {
                    edit = Some(0);
                }
            });
            ui.vertical(|ui| {
                if layer_button(ui, 1, tr("Modifica impostazione testo")) {
                    edit = Some(1);
                }
                crate::panels::switch(ui, &mut t.enable_text, tr("Abilita testo"));
            });
            ui.vertical(|ui| {
                if layer_button(ui, 2, tr("Modifica impostazione bordo")) {
                    edit = Some(2);
                }
                crate::panels::switch(ui, &mut t.enable_border, tr("Abilita bordo"));
            });
            ui.add_space(12.0);
            ui.vertical(|ui| {
                ui.add_space(18.0);
                if ui.add_sized(vec2(100.0, 28.0), egui::Button::new(tr("Chiudi"))).clicked() {
                    close = true;
                }
            });
        });
    });
    // "Modifica impostazione …" opens the same "Editor impostazioni di taglio" as a layer
    // (the person's pictures 14-16), on the test's own setting
    if let Some(k) = edit {
        app.test_edit = Some(k);
        app.editor_layer = Some(k);
        app.editor_orig = None;
        app.editor_tab = 0;
    }
    if save_preset {
        let name = if t.title.trim().is_empty() { trf("Impostazione {}", &[&(app.material_presets.len() + 1)]) } else { t.title.trim().to_string() };
        app.material_presets.retain(|(n, _)| *n != name);
        app.material_presets.push((name.clone(), t.clone()));
        crate::i18n::save_json(PRESETS_FILE, &app.material_presets);
        sel = name;
    }
    if delete_preset {
        let before = app.material_presets.len();
        app.material_presets.retain(|(n, _)| *n != sel);
        if app.material_presets.len() != before {
            crate::i18n::save_json(PRESETS_FILE, &app.material_presets);
            sel.clear();
        }
    }
    app.material_preset_sel = sel;
    if let Some(a) = act {
        let doc = t.build(&app.doc);
        run(app, doc, a, "material-test.gc");
    }
    app.material_test = if close || !open { None } else { Some(t) };
}
