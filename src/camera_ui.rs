//! The Telecamere/Sovrapposizioni panel and the camera windows: Aggiungi telecamera, Gestisci
//! telecamere, Modifica telecamera, Calibrazione obiettivo and Allineamento all'area di lavoro
//! (the layout follows the LightBurn 2.3 pages the person pointed to: Cameras / Overlays Window,
//! Add a Camera, Edit Camera, Camera Lens Calibration, Camera Alignment, Head Camera).

use crate::app::RayEtch;
use crate::camera::*;
use crate::i18n::{tr, trf};
use eframe::egui::{self, Color32, Pos2, Rect, RichText, Sense, Stroke, pos2, vec2};

/// The width of the pictures in the camera windows.
pub const WINDOW_PICTURE_W: f32 = 640.0;
/// The magnifier while clicking crosshairs: its size and zoom.
pub const LOUPE_PX: f32 = 120.0;
pub const LOUPE_ZOOM: f32 = 4.0;
/// The alignment pattern: crosshairs per side (3 × 3).
pub const PATTERN_N: usize = 3;

#[derive(Default)]
pub struct CameraWindows {
    pub add: Option<AddWin>,
    pub manage: bool,
    pub edit: Option<u64>,
    pub lens: Option<LensWin>,
    pub align: Option<AlignWin>,
    /// the pictures last made into textures for each window: (camera, frame, lens-corrected)
    tex: std::collections::HashMap<&'static str, (u64, u64, bool, egui::TextureHandle)>,
}

pub struct AddWin {
    pub step: u8,
    pub network: bool,
    pub conf: CameraConf,
    pub url: String,
}

pub struct LensWin {
    pub cam: u64,
    pub lines: Vec<Vec<[f64; 2]>>,
    pub lens: Lens,
    pub show_corrected: bool,
    pub frozen: Option<Frame>,
    pub score: Option<f64>,
}

pub struct AlignWin {
    pub cam: u64,
    pub step: u8,
    pub mount: Mount,
    pub centre: [f64; 2],
    pub size: [f64; 2],
    pub feature: f64,
    pub frozen: Option<Frame>,
    pub head_ref: Option<[f64; 2]>,
    /// the clicked crosshair centres (corrected picture, 0..1), None for a skipped one
    pub clicks: Vec<Option<[f64; 2]>>,
    pub result: Option<Alignment>,
}

/// The crosshairs' bed places, row by row from the top left.
pub fn pattern_points(centre: [f64; 2], size: [f64; 2]) -> Vec<[f64; 2]> {
    let mut v = Vec::new();
    for j in 0..PATTERN_N {
        for i in 0..PATTERN_N {
            let fx = i as f64 / (PATTERN_N - 1) as f64 - 0.5;
            let fy = 0.5 - j as f64 / (PATTERN_N - 1) as f64;
            v.push([centre[0] + fx * size[0], centre[1] + fy * size[1]]);
        }
    }
    v
}

fn picture_tex(app: &mut RayEtch, ctx: &egui::Context, key: &'static str, cam: u64, f: &Frame, lens: Option<Lens>) -> egui::TextureId {
    let want = (cam, f.seq, lens.is_some());
    if let Some((c, s, l, t)) = app.camera.ui.tex.get(key)
        && (*c, *s, *l) == want
    {
        return t.id();
    }
    let shown = match lens {
        Some(l) => undistorted(f, &l),
        None => f.clone(),
    };
    let img = egui::ColorImage::from_rgb([shown.w, shown.h], &shown.rgb);
    let t = ctx.load_texture(format!("camera_{key}"), img, egui::TextureOptions::LINEAR);
    let id = t.id();
    app.camera.ui.tex.insert(key, (want.0, want.1, want.2, t));
    id
}

/// The camera's picture as RayEtch uses it (mirrored, turned, adjusted).
fn prepared(app: &RayEtch, cam: u64) -> Option<Frame> {
    let f = app.camera.latest(cam)?;
    let c = app.camera.conf(cam)?;
    Some(prepare(&f, c))
}

fn dot(ui: &mut egui::Ui, on: bool, tip: &str) -> egui::Response {
    let (r, resp) = ui.allocate_exact_size(vec2(12.0, 12.0), Sense::click());
    ui.painter().circle_filled(r.center(), 4.5, if on { Color32::from_rgb(60, 190, 90) } else { Color32::from_gray(120) });
    resp.on_hover_text(tip)
}

/// A small status button: red background when something needs doing.
fn badge(ui: &mut egui::Ui, text: &str, bad: bool, tip: &str) -> bool {
    let fill = if bad { Color32::from_rgb(170, 50, 50) } else { crate::theme::p().field };
    ui.add(egui::Button::new(RichText::new(text).size(11.0)).fill(fill).min_size(vec2(22.0, 18.0))).on_hover_text(tip).clicked()
}

// ------------------------------------------------------------------ the panel

pub fn panel(app: &mut RayEtch, ui: &mut egui::Ui) {
    let ctx = ui.ctx().clone();
    let dim = crate::theme::p().text_dim;
    if app.job_opts.start_from != crate::gcode::StartFrom::AbsoluteCoords && !app.camera.confs.is_empty() {
        ui.label(RichText::new(tr("Per posizionare i lavori con la telecamera usa «Inizia da: Coordinate assolute».")).color(Color32::from_rgb(220, 150, 60)));
    }
    if app.camera.confs.is_empty() {
        ui.add_space(6.0);
        ui.label(RichText::new(tr("Nessuna telecamera per questo laser. Aggiungine una per vedere il piano sotto il disegno.")).color(dim));
    }
    // the overlays, one block per mount type in use
    for m in [Mount::Overhead, Mount::Head] {
        if !app.camera.confs.iter().any(|c| c.mount == m) {
            continue;
        }
        let i = m.index();
        egui::Frame::new().fill(crate::theme::p().field).corner_radius(4).inner_margin(egui::Margin::same(6)).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                ui.checkbox(&mut app.camera.overlay_on[i], RichText::new(trf("Sovrapposizione {}", &[&m.label().to_lowercase()])).strong());
                if let Some(k) = app.camera.dpm(m) {
                    ui.label(RichText::new(trf("{} px/mm", &[&format!("{k:.1}")])).color(dim));
                }
            });
            ui.horizontal_wrapped(|ui| {
                match m {
                    Mount::Overhead => {
                        if ui.button(tr("Aggiorna sovrapposizione")).clicked() {
                            app.camera_update(m);
                        }
                    }
                    Mount::Head => {
                        let busy = app.camera.plan.is_some();
                        if ui.add_enabled(!busy, egui::Button::new(tr("Singola"))).on_hover_text(tr("Un'acquisizione dove si trova la testa")).clicked() {
                            app.camera_head_capture("single");
                        }
                        if ui.add_enabled(!busy && !app.selection.is_empty(), egui::Button::new(tr("Selezionata"))).on_hover_text(tr("La testa passa sopra le forme selezionate e unisce le acquisizioni")).clicked() {
                            app.camera_head_capture("selected");
                        }
                        if ui.add_enabled(!busy, egui::Button::new(tr("Area di lavoro"))).on_hover_text(tr("La testa passa su tutta l'area di lavoro e unisce le acquisizioni")).clicked() {
                            app.camera_head_capture("workspace");
                        }
                        if busy && ui.button(tr("Ferma")).clicked() {
                            app.camera_stop_plan();
                        }
                    }
                }
                let has = app.camera.overlays[i].is_some();
                if ui.add_enabled(has, egui::Button::new(tr("Traccia"))).clicked() {
                    app.camera_trace(m);
                }
                if ui.add_enabled(has, egui::Button::new(tr("Cancella"))).clicked() {
                    app.camera.overlays[i] = None;
                }
            });
            ui.horizontal(|ui| {
                ui.label(tr("Opacità"));
                let mut pct = app.camera.opacity[i] * 100.0;
                if ui.add(egui::Slider::new(&mut pct, OPACITY_MIN * 100.0..=100.0).suffix("%").max_decimals(0)).changed() {
                    app.camera.opacity[i] = pct / 100.0;
                }
            });
        });
        ui.add_space(4.0);
    }
    if let Some(p) = &app.camera.plan {
        ui.label(RichText::new(trf("Acquisizione {} di {}…", &[&(p.at + 1).min(p.stops.len()).to_string(), &p.stops.len().to_string()])).color(dim));
    }
    // each camera: its status line, then (open) the preview and its settings
    let ids: Vec<u64> = app.camera.confs.iter().map(|c| c.id).collect();
    let mut remove = None;
    for id in ids {
        let Some(c) = app.camera.conf(id).cloned() else { continue };
        let open = !app.camera.collapsed.get(&id).copied().unwrap_or(false);
        let streaming = app.camera.streaming(id);
        let row = ui.horizontal(|ui| {
            if ui.small_button(if open { "▾" } else { "▸" }).clicked() {
                app.camera.collapsed.insert(id, open);
            }
            dot(ui, streaming, if streaming { tr("In trasmissione") } else { tr("Nessuna immagine") });
            ui.label(RichText::new(&c.name).strong());
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if badge(ui, "⌖", c.alignment.is_none(), if c.alignment.is_none() { tr("Non allineata all'area di lavoro: clic per allinearla") } else { tr("Allineamento all'area di lavoro") }) {
                    open_align(app, id);
                }
                if badge(ui, "◎", c.lens.is_none(), if c.lens.is_none() { tr("Obiettivo non calibrato: clic per calibrarlo") } else { tr("Calibrazione obiettivo") }) {
                    open_lens(app, id);
                }
                let connected = app.camera.live.contains_key(&id) && app.camera.error(id).is_none();
                if badge(ui, "🔌", !connected, if connected { tr("Collegata: clic per modificare") } else { tr("Non collegata: clic per modificare") }) {
                    app.camera.ui.edit = Some(id);
                }
                let mut inc = c.include;
                if ui.add(egui::Button::new(RichText::new(if inc { "👁" } else { "⊘" }).size(11.0)).fill(if inc { crate::theme::p().field } else { Color32::from_rgb(170, 50, 50) })).on_hover_text(tr("Inclusa nella sovrapposizione")).clicked() {
                    inc = !inc;
                    if let Some(cm) = app.camera.conf_mut(id) {
                        cm.include = inc;
                    }
                    app.camera.save();
                }
                if ui.small_button("⟳").on_hover_text(tr("Aggiorna sovrapposizione")).clicked() {
                    app.camera_capture(id);
                }
            });
        });
        row.response.context_menu(|ui| {
            ui.label(RichText::new(&c.name).strong());
            ui.separator();
            if ui.button(tr("Modifica")).clicked() {
                app.camera.ui.edit = Some(id);
                ui.close();
            }
            if ui.button(tr("Rimuovi")).clicked() {
                remove = Some(id);
                ui.close();
            }
            if ui.button(tr("Esporta")).clicked() {
                export_camera(app, id);
                ui.close();
            }
        });
        if !open {
            continue;
        }
        if let Some(f) = prepared(app, id) {
            let tex = picture_tex(app, &ctx, if c.mount == Mount::Head { "panel_head" } else { "panel_top" }, id, &f, c.lens);
            let w = ui.available_width().min(360.0);
            ui.add(egui::Image::new((tex, vec2(w, w * f.h as f32 / f.w.max(1) as f32))));
        } else if let Some(e) = app.camera.error(id) {
            ui.label(RichText::new(trf("Telecamera: {}", &[&e])).color(Color32::from_rgb(220, 80, 80)));
        } else if app.camera.live.contains_key(&id) {
            ui.horizontal(|ui| {
                ui.spinner();
                ui.label(tr("In attesa dell'immagine della telecamera…"));
            });
        } else if ui.button(tr("Collega")).clicked() {
            app.camera.connect(id, &ctx);
        }
        let mut changed = false;
        let mut conf = c.clone();
        egui::CollapsingHeader::new(tr("Impostazioni telecamera")).id_salt(("cam_set", id)).show(ui, |ui| {
            egui::Grid::new(("cam_img", id)).num_columns(2).show(ui, |ui| {
                ui.label(tr("Luminosità"));
                changed |= ui.add(egui::Slider::new(&mut conf.brightness, -100.0..=100.0).max_decimals(0)).changed();
                ui.end_row();
                ui.label(tr("Contrasto"));
                changed |= ui.add(egui::Slider::new(&mut conf.contrast, -100.0..=100.0).max_decimals(0)).changed();
                ui.end_row();
            });
            ui.horizontal(|ui| {
                changed |= ui.checkbox(&mut conf.mirror, tr("Rispecchia l'immagine")).changed();
                if ui.button("⟲").on_hover_text(tr("Ruota di 90° in senso antiorario")).clicked() {
                    conf.rotate = (conf.rotate + 3) % 4;
                    changed = true;
                }
                if ui.button("⟳").on_hover_text(tr("Ruota di 90° in senso orario")).clicked() {
                    conf.rotate = (conf.rotate + 1) % 4;
                    changed = true;
                }
            });
        });
        egui::CollapsingHeader::new(tr("Regola sovrapposizione")).id_salt(("cam_adj", id)).show(ui, |ui| {
            egui::Grid::new(("cam_adj_g", id)).num_columns(2).show(ui, |ui| {
                ui.label(tr("Larghezza sovrapposizione"));
                changed |= ui.add(egui::DragValue::new(&mut conf.adjust.width_pct).speed(0.1).range(50.0..=150.0).suffix(" %").max_decimals(2)).changed();
                ui.end_row();
                ui.label(tr("Altezza sovrapposizione"));
                changed |= ui.add(egui::DragValue::new(&mut conf.adjust.height_pct).speed(0.1).range(50.0..=150.0).suffix(" %").max_decimals(2)).changed();
                ui.end_row();
                ui.label(tr("Spostamento X"));
                changed |= ui.add(egui::DragValue::new(&mut conf.adjust.shift_x).speed(0.1).range(-500.0..=500.0).suffix(" mm").max_decimals(2)).changed();
                ui.end_row();
                ui.label(tr("Spostamento Y"));
                changed |= ui.add(egui::DragValue::new(&mut conf.adjust.shift_y).speed(0.1).range(-500.0..=500.0).suffix(" mm").max_decimals(2)).changed();
                ui.end_row();
            });
        });
        egui::CollapsingHeader::new(tr("Avanzate")).id_salt(("cam_adv", id)).show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(tr("FPS anteprima"));
                let before = conf.fps;
                egui::ComboBox::from_id_salt(("cam_fps", id)).selected_text(format!("{}", conf.fps)).show_ui(ui, |ui| {
                    for f in FPS_CHOICES {
                        ui.selectable_value(&mut conf.fps, f, format!("{f}"));
                    }
                });
                if conf.fps != before {
                    changed = true;
                }
            });
            ui.horizontal(|ui| {
                ui.label(tr("Cattura immagine"));
                if ui.add_enabled(conf.lens.is_some(), egui::Button::new(tr("Calibrata"))).clicked() {
                    app.camera_insert_picture(id, true);
                }
                if ui.button(tr("Non calibrata")).clicked() {
                    app.camera_insert_picture(id, false);
                }
            });
        });
        if changed {
            let fps_changed = conf.fps != c.fps;
            if let Some(cm) = app.camera.conf_mut(id) {
                *cm = conf;
            }
            app.camera.save();
            if fps_changed {
                app.camera.connect(id, &ctx);
            }
        }
        ui.add_space(4.0);
    }
    if let Some(id) = remove {
        app.camera.disconnect(id);
        app.camera.confs.retain(|c| c.id != id);
        app.camera.save();
    }
    ui.add_space(6.0);
    ui.horizontal_wrapped(|ui| {
        if ui.add_enabled(app.connected.is_some(), egui::Button::new("⌂")).on_hover_text(tr("Ritorna all'origine")).clicked() {
            app.send_lines(vec![crate::gcode::HOME_CMD.into()]);
        }
        if ui.button(tr("Aggiungi telecamera")).clicked() {
            open_add(app, &ctx);
        }
        if ui.button(tr("Gestisci telecamere")).clicked() {
            app.camera.ui.manage = true;
        }
        if ui.button(tr("Importa telecamera")).clicked() {
            import_camera(app, &ctx);
        }
    });
    if !app.camera.status.is_empty() {
        ui.label(RichText::new(app.camera.status.clone()).color(dim));
    }
}

const CAMERA_EXT: &str = "rayetchcam";

fn export_camera(app: &mut RayEtch, id: u64) {
    let Some(c) = app.camera.conf(id).cloned() else { return };
    let Some(path) = rfd::FileDialog::new().add_filter(tr("Telecamera RayEtch"), &[CAMERA_EXT]).set_file_name(format!("{}.{CAMERA_EXT}", c.name)).save_file() else { return };
    app.camera.status = match serde_json::to_string_pretty(&c).map_err(|e| e.to_string()).and_then(|s| std::fs::write(&path, s).map_err(|e| e.to_string())) {
        Ok(()) => trf("Salvato {}", &[&path.display().to_string()]),
        Err(e) => e,
    };
}

fn import_camera(app: &mut RayEtch, ctx: &egui::Context) {
    let Some(path) = rfd::FileDialog::new().add_filter(tr("Telecamera RayEtch"), &[CAMERA_EXT]).pick_file() else { return };
    let read = std::fs::read_to_string(&path).map_err(|e| e.to_string()).and_then(|s| serde_json::from_str::<CameraConf>(&s).map_err(|e| e.to_string()));
    match read {
        Ok(mut c) => {
            c.id = app.camera.new_id();
            let id = c.id;
            app.camera.confs.push(c);
            app.camera.save();
            app.camera.connect(id, ctx);
            app.camera.ui.edit = Some(id);
        }
        Err(e) => app.camera.status = trf("Impossibile importare la telecamera: {}", &[&e]),
    }
}

fn open_add(app: &mut RayEtch, ctx: &egui::Context) {
    app.camera.scan_usb(ctx);
    let n = app.camera.confs.len() + 1;
    app.camera.ui.add = Some(AddWin { step: 0, network: false, conf: CameraConf { name: trf("Telecamera {}", &[&n.to_string()]), ..Default::default() }, url: "http://".into() });
}

pub fn open_lens(app: &mut RayEtch, cam: u64) {
    let lens = app.camera.conf(cam).and_then(|c| c.lens).unwrap_or(Lens { model: LensModel::Simple, k1: 0.0, k2: 0.0 });
    app.camera.ui.lens = Some(LensWin { cam, lines: vec![Vec::new()], lens, show_corrected: false, frozen: None, score: None });
}

pub fn open_align(app: &mut RayEtch, cam: u64) {
    let Some(c) = app.camera.conf(cam) else { return };
    let (w, h) = (app.doc.device.width, app.doc.device.height);
    let mount = c.mount;
    let (centre, size, feature) = match mount {
        Mount::Overhead => ([w / 2.0, h / 2.0], [w * 0.7, h * 0.7], (w.min(h) * 0.04).clamp(5.0, 20.0)),
        Mount::Head => (app.head_design().unwrap_or([w / 2.0, h / 2.0]), [20.0, 20.0], 3.0),
    };
    app.camera.ui.align = Some(AlignWin { cam, step: 0, mount, centre, size, feature, frozen: None, head_ref: None, clicks: Vec::new(), result: None });
}

// ------------------------------------------------------------------ windows

pub fn windows(app: &mut RayEtch, ctx: &egui::Context) {
    add_window(app, ctx);
    manage_window(app, ctx);
    edit_window(app, ctx);
    lens_window(app, ctx);
    align_window(app, ctx);
}

fn add_window(app: &mut RayEtch, ctx: &egui::Context) {
    let Some(mut w) = app.camera.ui.add.take() else { return };
    let mut open = true;
    let mut done = false;
    let names = app.camera.usb_names();
    crate::theme::centered(ctx, "camera_add", egui::Window::new(tr("Aggiungi telecamera")).open(&mut open).resizable(false).collapsible(false)).show(ctx, |ui| {
        ui.set_min_width(420.0);
        match w.step {
            0 => {
                ui.label(RichText::new(tr("1. Tipo di telecamera")).strong());
                ui.radio_value(&mut w.network, false, tr("USB: una telecamera collegata con un cavo USB"));
                ui.radio_value(&mut w.network, true, tr("Rete: una telecamera raggiungibile in rete che invia MJPEG o singoli fotogrammi (non RTSP)"));
                ui.add_space(6.0);
                ui.label(RichText::new(tr("Montaggio")).strong());
                ui.radio_value(&mut w.conf.mount, Mount::Overhead, tr("Dall'alto: fissata sopra il piano (spesso nel coperchio), vede tutta l'area"));
                ui.radio_value(&mut w.conf.mount, Mount::Head, tr("Sulla testa: si muove con la testa e vede una piccola zona in dettaglio"));
                ui.add_space(8.0);
                if ui.button(tr("Avanti")).clicked() {
                    w.step = 1;
                }
            }
            _ => {
                ui.label(RichText::new(tr("2. Sorgente")).strong());
                if w.network {
                    ui.label(tr("Indirizzo di rete"));
                    ui.add(egui::TextEdit::singleline(&mut w.url).desired_width(400.0).hint_text("http://192.168.1.50:8080/video"));
                } else {
                    ui.label(tr("Dispositivo USB"));
                    match &names {
                        None => {
                            ui.horizontal(|ui| {
                                ui.spinner();
                                ui.label(tr("Ricerca in corso…"));
                            });
                        }
                        Some(l) if l.is_empty() => {
                            ui.label(tr("Nessuna telecamera trovata."));
                        }
                        Some(l) => {
                            let cur = match &w.conf.source {
                                Source::Usb(n) if !n.is_empty() => n.clone(),
                                _ => l[0].clone(),
                            };
                            w.conf.source = Source::Usb(cur.clone());
                            egui::ComboBox::from_id_salt("add_usb").selected_text(cur).width(400.0).show_ui(ui, |ui| {
                                for n in l {
                                    ui.selectable_value(&mut w.conf.source, Source::Usb(n.clone()), n);
                                }
                            });
                        }
                    }
                }
                ui.horizontal(|ui| {
                    ui.label(tr("FPS anteprima"));
                    egui::ComboBox::from_id_salt("add_fps").selected_text(format!("{}", w.conf.fps)).show_ui(ui, |ui| {
                        for f in FPS_CHOICES {
                            ui.selectable_value(&mut w.conf.fps, f, format!("{f}"));
                        }
                    });
                });
                ui.horizontal(|ui| {
                    ui.label(tr("Nome"));
                    ui.text_edit_singleline(&mut w.conf.name);
                });
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    if ui.button(tr("Indietro")).clicked() {
                        w.step = 0;
                    }
                    let ready = if w.network { w.url.len() > "http://".len() } else { matches!(&w.conf.source, Source::Usb(n) if !n.is_empty()) };
                    if ui.add_enabled(ready, egui::Button::new(tr("Collega"))).clicked() {
                        done = true;
                    }
                });
            }
        }
    });
    if done {
        let mut c = w.conf.clone();
        if w.network {
            c.source = Source::Network(w.url.trim().to_string());
        }
        c.id = app.camera.new_id();
        let id = c.id;
        app.camera.confs.push(c);
        app.camera.save();
        app.camera.connect(id, ctx);
        app.camera.ui.edit = Some(id);
    } else if open {
        app.camera.ui.add = Some(w);
    }
}

fn manage_window(app: &mut RayEtch, ctx: &egui::Context) {
    if !app.camera.ui.manage {
        return;
    }
    let mut open = true;
    let mut action: Option<(&str, u64)> = None;
    crate::theme::centered(ctx, "camera_manage", egui::Window::new(tr("Gestisci telecamere")).open(&mut open).resizable(false).collapsible(false)).show(ctx, |ui| {
        ui.set_min_width(420.0);
        ui.label(RichText::new(trf("Telecamere di «{}»", &[&app.doc.device.name])).strong());
        ui.add_space(4.0);
        if app.camera.confs.is_empty() {
            ui.label(tr("Nessuna telecamera."));
        }
        for c in &app.camera.confs {
            ui.horizontal(|ui| {
                ui.label(format!("{}  ·  {}", c.name, c.mount.label()));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.button(tr("Rimuovi")).clicked() {
                        action = Some(("remove", c.id));
                    }
                    if ui.button(tr("Modifica")).clicked() {
                        action = Some(("edit", c.id));
                    }
                });
            });
        }
        ui.add_space(8.0);
        ui.horizontal(|ui| {
            if ui.button(tr("Aggiungi nuova")).clicked() {
                action = Some(("add", 0));
            }
            if ui.button(tr("Importa telecamera")).clicked() {
                action = Some(("import", 0));
            }
        });
    });
    match action {
        Some(("remove", id)) => {
            app.camera.disconnect(id);
            app.camera.confs.retain(|c| c.id != id);
            app.camera.save();
        }
        Some(("edit", id)) => app.camera.ui.edit = Some(id),
        Some(("add", _)) => open_add(app, ctx),
        Some(("import", _)) => import_camera(app, ctx),
        _ => {}
    }
    if !open {
        app.camera.ui.manage = false;
    }
}

fn edit_window(app: &mut RayEtch, ctx: &egui::Context) {
    let Some(id) = app.camera.ui.edit else { return };
    let Some(mut c) = app.camera.conf(id).cloned() else {
        app.camera.ui.edit = None;
        return;
    };
    let before = c.clone();
    let mut open = true;
    let mut go: Option<&str> = None;
    let names = app.camera.usb_names();
    let info = app.camera.info(id);
    let err = app.camera.error(id);
    let connected = app.camera.live.contains_key(&id) && err.is_none() && app.camera.latest(id).is_some();
    let frame = prepared(app, id);
    let tex = frame.as_ref().map(|f| (picture_tex(app, ctx, "edit", id, f, c.lens), f.w, f.h));
    crate::theme::centered(ctx, "camera_edit", egui::Window::new(tr("Modifica telecamera")).open(&mut open).resizable(false).collapsible(false)).show(ctx, |ui| {
        ui.horizontal_top(|ui| {
            ui.vertical(|ui| {
                ui.set_width(300.0);
                ui.horizontal(|ui| {
                    ui.label(tr("Nome"));
                    ui.text_edit_singleline(&mut c.name);
                });
                ui.horizontal(|ui| {
                    ui.label(tr("Montaggio"));
                    ui.radio_value(&mut c.mount, Mount::Overhead, tr("Dall'alto"));
                    ui.radio_value(&mut c.mount, Mount::Head, tr("Sulla testa"));
                });
                if ui.button(tr("Esporta")).clicked() {
                    go = Some("export");
                }
                ui.separator();
                ui.label(RichText::new(tr("Sorgente telecamera")).strong());
                match &mut c.source {
                    Source::Usb(n) => {
                        let shown = n.clone();
                        egui::ComboBox::from_id_salt("edit_usb").selected_text(shown).width(280.0).show_ui(ui, |ui| {
                            for name in names.clone().unwrap_or_default() {
                                ui.selectable_value(n, name.clone(), name);
                            }
                        });
                        if names.is_none() && ui.small_button(tr("Cerca di nuovo le telecamere")).clicked() {
                            go = Some("scan");
                        }
                    }
                    Source::Network(u) => {
                        ui.add(egui::TextEdit::singleline(u).desired_width(280.0));
                    }
                }
                ui.horizontal(|ui| {
                    dot(ui, connected, "");
                    ui.label(if connected { tr("Collegata") } else { tr("Non collegata") });
                    if ui.button(tr("Ricollega")).clicked() {
                        go = Some("reconnect");
                    }
                });
                if let Some(i) = &info {
                    ui.label(RichText::new(trf("Info sorgente: {}", &[i])).color(crate::theme::p().text_dim));
                }
                if let Some(e) = &err {
                    ui.label(RichText::new(e).color(Color32::from_rgb(220, 80, 80)));
                }
                ui.separator();
                ui.label(RichText::new(tr("Calibrazione obiettivo")).strong());
                match c.lens {
                    Some(l) => {
                        ui.label(match l.model {
                            LensModel::None => tr("Precalibrata (nessuna correzione)").to_string(),
                            LensModel::Simple => trf("Modello semplice, k1 = {}", &[&format!("{:.4}", l.k1)]),
                            LensModel::Extended => trf("Modello esteso, k1 = {}, k2 = {}", &[&format!("{:.4}", l.k1), &format!("{:.4}", l.k2)]),
                        });
                    }
                    None => {
                        ui.label(RichText::new(tr("Non calibrata")).color(Color32::from_rgb(220, 80, 80)));
                    }
                }
                ui.horizontal(|ui| {
                    if ui.button(tr("Calibra obiettivo")).clicked() {
                        go = Some("lens");
                    }
                    if ui.add_enabled(c.lens.is_some(), egui::Button::new(tr("Rimuovi"))).clicked() {
                        c.lens = None;
                    }
                });
                ui.separator();
                ui.label(RichText::new(tr("Allineamento all'area di lavoro")).strong());
                match &c.alignment {
                    Some(a) => {
                        ui.label(trf("{} punti, errore medio {} mm", &[&a.img.len().to_string(), &format!("{:.2}", a.rms_mm)]));
                        ui.label(RichText::new(trf("Montaggio: {} · risoluzione originale {} × {}", &[&c.mount.label(), &a.frame[0].to_string(), &a.frame[1].to_string()])).color(crate::theme::p().text_dim));
                    }
                    None => {
                        ui.label(RichText::new(tr("Non allineata")).color(Color32::from_rgb(220, 80, 80)));
                    }
                }
                ui.horizontal(|ui| {
                    if ui.button(tr("Allinea all'area di lavoro")).clicked() {
                        go = Some("align");
                    }
                    if ui.add_enabled(c.alignment.is_some(), egui::Button::new(tr("Rimuovi"))).clicked() {
                        c.alignment = None;
                    }
                });
                ui.separator();
                ui.horizontal(|ui| {
                    ui.label(tr("Fotogrammi di riscaldamento"));
                    ui.add(egui::DragValue::new(&mut c.warmup).range(0..=30));
                });
            });
            ui.vertical(|ui| {
                ui.label(RichText::new(tr("Anteprima telecamera")).strong());
                match tex {
                    Some((t, fw, fh)) => {
                        ui.add(egui::Image::new((t, vec2(360.0, 360.0 * fh as f32 / fw.max(1) as f32))));
                    }
                    None => {
                        let (r, _) = ui.allocate_exact_size(vec2(360.0, 240.0), Sense::hover());
                        ui.painter().rect_filled(r, 4.0, Color32::from_gray(30));
                        ui.painter().text(r.center(), egui::Align2::CENTER_CENTER, tr("Nessuna immagine"), egui::FontId::proportional(13.0), Color32::from_gray(160));
                    }
                }
            });
        });
        ui.add_space(8.0);
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if ui.button(tr("Fine")).clicked() {
                go = Some("close");
            }
        });
    });
    if c != before {
        let source_changed = c.source != before.source;
        if let Some(cm) = app.camera.conf_mut(id) {
            *cm = c;
        }
        app.camera.save();
        if source_changed {
            app.camera.connect(id, ctx);
        }
    }
    match go {
        Some("export") => export_camera(app, id),
        Some("scan") => app.camera.scan_usb(ctx),
        Some("reconnect") => app.camera.connect(id, ctx),
        Some("lens") => open_lens(app, id),
        Some("align") => open_align(app, id),
        Some("close") => app.camera.ui.edit = None,
        _ => {}
    }
    if !open {
        app.camera.ui.edit = None;
    }
    if app.camera.usb.is_none() {
        app.camera.scan_usb(ctx);
    }
}

/// The picture shown in a window, with clicks and the loupe: returns the click (0..1) if any.
fn picture_area(ui: &mut egui::Ui, tex: egui::TextureId, fw: usize, fh: usize, draw: impl FnOnce(&egui::Painter, &dyn Fn([f64; 2]) -> Pos2)) -> Option<[f64; 2]> {
    let size = vec2(WINDOW_PICTURE_W, WINDOW_PICTURE_W * fh as f32 / fw.max(1) as f32);
    let (rect, resp) = ui.allocate_exact_size(size, Sense::click());
    let p = ui.painter_at(rect);
    let full = Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0));
    p.image(tex, rect, full, Color32::WHITE);
    let to_s = |q: [f64; 2]| pos2(rect.left() + q[0] as f32 * rect.width(), rect.top() + q[1] as f32 * rect.height());
    draw(&p, &to_s);
    let mut clicked = None;
    if let Some(h) = resp.hover_pos() {
        resp.ctx.set_cursor_icon(egui::CursorIcon::Crosshair);
        // the loupe: the picture round the pointer, magnified, in a corner away from it
        let u = ((h.x - rect.left()) / rect.width(), (h.y - rect.top()) / rect.height());
        let half = LOUPE_PX / LOUPE_ZOOM / 2.0;
        let uv = Rect::from_min_max(pos2(u.0 - half / rect.width(), u.1 - half / rect.height()), pos2(u.0 + half / rect.width(), u.1 + half / rect.height()));
        let corner = if h.x < rect.center().x { rect.right_top() + vec2(-LOUPE_PX - 6.0, 6.0) } else { rect.left_top() + vec2(6.0, 6.0) };
        let lr = Rect::from_min_size(corner, vec2(LOUPE_PX, LOUPE_PX));
        let lp = ui.ctx().layer_painter(egui::LayerId::new(egui::Order::Tooltip, egui::Id::unique("camera_loupe")));
        lp.rect_filled(lr, 2.0, Color32::BLACK);
        lp.image(tex, lr, uv, Color32::WHITE);
        lp.line_segment([pos2(lr.center().x, lr.top()), pos2(lr.center().x, lr.bottom())], Stroke::new(1.0, Color32::from_rgb(255, 60, 60)));
        lp.line_segment([pos2(lr.left(), lr.center().y), pos2(lr.right(), lr.center().y)], Stroke::new(1.0, Color32::from_rgb(255, 60, 60)));
        lp.rect_stroke(lr, 2.0, Stroke::new(1.0, Color32::WHITE), egui::StrokeKind::Outside);
        if resp.clicked() {
            clicked = Some([u.0.clamp(0.0, 1.0) as f64, u.1.clamp(0.0, 1.0) as f64]);
        }
    }
    clicked
}

fn lens_window(app: &mut RayEtch, ctx: &egui::Context) {
    let Some(mut w) = app.camera.ui.lens.take() else { return };
    let mut open = true;
    let mut save = false;
    if w.frozen.is_none() {
        w.frozen = prepared(app, w.cam);
    }
    let tex = w.frozen.clone().map(|f| {
        let lens = w.show_corrected.then_some(w.lens);
        (picture_tex(app, ctx, "lens", w.cam, &f, lens), f.w, f.h)
    });
    crate::theme::centered(ctx, "camera_lens", egui::Window::new(tr("Calibrazione obiettivo")).open(&mut open).resizable(false).collapsible(false)).show(ctx, |ui| {
        ui.set_max_width(WINDOW_PICTURE_W);
        ui.label(tr("Ogni obiettivo piega un po' l'immagine. Metti sul piano qualcosa con bordi diritti (un foglio, un righello, i bordi del piano), poi fai clic su almeno tre punti lungo ogni bordo diritto, il più vicino possibile ai lati dell'immagine. Segna almeno due linee; RayEtch calcola la correzione che le rende diritte."));
        ui.add_space(4.0);
        match tex {
            Some((t, fw, fh)) => {
                let lines = w.lines.clone();
                let lens = w.lens;
                let corrected = w.show_corrected;
                let (fwf, fhf) = (fw as f64, fh as f64);
                let click = picture_area(ui, t, fw, fh, |p, to_s| {
                    for (li, l) in lines.iter().enumerate() {
                        let pts: Vec<Pos2> = l
                            .iter()
                            .map(|q| {
                                let q = if corrected { lens.undistort([q[0], q[1]], fwf, fhf) } else { *q };
                                to_s([q[0] / fwf, q[1] / fhf])
                            })
                            .collect();
                        let col = Color32::from_rgb(60, 200, 255);
                        for pt in &pts {
                            p.circle_filled(*pt, 3.0, col);
                        }
                        if pts.len() >= 2 {
                            p.line_segment([pts[0], pts[pts.len() - 1]], Stroke::new(1.0, Color32::from_rgba_unmultiplied(255, 220, 0, 180)));
                        }
                        if let Some(first) = pts.first() {
                            p.text(*first + vec2(5.0, -5.0), egui::Align2::LEFT_BOTTOM, format!("{}", li + 1), egui::FontId::proportional(12.0), Color32::WHITE);
                        }
                    }
                });
                if let Some(q) = click
                    && !corrected
                {
                    if let Some(l) = w.lines.last_mut() {
                        l.push([q[0] * fwf, q[1] * fhf]);
                    }
                    w.score = None;
                }
                ui.horizontal(|ui| {
                    if ui.button(tr("Nuova linea")).clicked() && w.lines.last().is_some_and(|l| !l.is_empty()) {
                        w.lines.push(Vec::new());
                    }
                    if ui.button(tr("Annulla ultimo punto")).clicked() {
                        if w.lines.last().is_some_and(|l| l.is_empty()) && w.lines.len() > 1 {
                            w.lines.pop();
                        }
                        if let Some(l) = w.lines.last_mut() {
                            l.pop();
                        }
                    }
                    if ui.button(tr("Cancella linee")).clicked() {
                        w.lines = vec![Vec::new()];
                    }
                    if ui.button(tr("Nuova immagine")).clicked() {
                        w.frozen = None;
                    }
                    ui.checkbox(&mut w.show_corrected, tr("Mostra corretta"));
                });
            }
            None => {
                ui.horizontal(|ui| {
                    ui.spinner();
                    ui.label(tr("In attesa dell'immagine della telecamera…"));
                });
            }
        }
        ui.add_space(6.0);
        ui.label(RichText::new(tr("Modello di calibrazione")).strong());
        let usable = w.lines.iter().filter(|l| l.len() >= 3).count();
        let (fw, fh) = w.frozen.as_ref().map(|f| (f.w as f64, f.h as f64)).unwrap_or((1.0, 1.0));
        ui.horizontal(|ui| {
            for (m, l) in [(LensModel::None, tr("Precalibrata")), (LensModel::Simple, tr("Semplice")), (LensModel::Extended, tr("Esteso"))] {
                if ui.radio(w.lens.model == m, l).clicked() {
                    w.lens.model = m;
                    if m != LensModel::None && usable >= 2 {
                        let (lens, err) = fit_lens(&w.lines, fw, fh, m);
                        w.lens = lens;
                        w.score = Some(err);
                    }
                }
            }
            if ui.add_enabled(usable >= 2 && w.lens.model != LensModel::None, egui::Button::new(tr("Calcola"))).clicked() {
                let (lens, err) = fit_lens(&w.lines, fw, fh, w.lens.model);
                w.lens = lens;
                w.score = Some(err);
                w.show_corrected = true;
            }
        });
        if w.lens.model != LensModel::None {
            ui.horizontal(|ui| {
                ui.label("k1");
                ui.add(egui::Slider::new(&mut w.lens.k1, -0.8..=0.8).max_decimals(4));
            });
            if w.lens.model == LensModel::Extended {
                ui.horizontal(|ui| {
                    ui.label("k2");
                    ui.add(egui::Slider::new(&mut w.lens.k2, -0.8..=0.8).max_decimals(4));
                });
            }
        }
        if let Some(s) = w.score {
            ui.label(trf("Scarto medio dalle linee diritte: {} px", &[&format!("{s:.2}")]));
        }
        ui.label(RichText::new(tr("Guarda le linee che sai essere diritte: con la correzione giusta restano diritte anche ai bordi dell'immagine.")).color(crate::theme::p().text_dim));
        ui.add_space(8.0);
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if ui.button(tr("Salva")).clicked() {
                save = true;
            }
        });
    });
    if save {
        let cam = w.cam;
        let lens = w.lens;
        if let Some(c) = app.camera.conf_mut(cam) {
            c.lens = Some(lens);
        }
        app.camera.save();
        app.camera.status = tr("Calibrazione obiettivo salvata. Ora allinea la telecamera all'area di lavoro.").into();
    } else if open {
        app.camera.ui.lens = Some(w);
    }
}

fn align_window(app: &mut RayEtch, ctx: &egui::Context) {
    let Some(mut w) = app.camera.ui.align.take() else { return };
    let Some(conf) = app.camera.conf(w.cam).cloned() else { return };
    let mut open = true;
    let mut finish = false;
    let pts = pattern_points(w.centre, w.size);
    let lens = conf.lens;
    let live = prepared(app, w.cam);
    let (bw, bh) = (app.doc.device.width, app.doc.device.height);
    let head_now = app.head_design();
    let dim = crate::theme::p().text_dim;
    let shown = w.frozen.clone().or(live);
    let tex = shown.as_ref().map(|f| (picture_tex(app, ctx, "align", w.cam, f, lens), f.w, f.h));
    let mut add_pattern = false;
    let mut jog: Option<[f64; 2]> = None;
    crate::theme::centered(ctx, "camera_align", egui::Window::new(tr("Allineamento all'area di lavoro")).open(&mut open).resizable(false).collapsible(false)).show(ctx, |ui| {
        ui.set_max_width(WINDOW_PICTURE_W);
        if lens.is_none() {
            ui.label(RichText::new(tr("L'obiettivo non è calibrato: calibralo prima, altrimenti l'immagine resta piegata ai bordi.")).color(Color32::from_rgb(220, 150, 60)));
        }
        match w.step {
            0 => {
                ui.label(RichText::new(tr("1. Prepara il motivo di allineamento")).strong());
                ui.label(tr("RayEtch aggiunge al disegno nove croci in posizioni note. Incidile su un materiale chiaro con un segno scuro e netto, senza tagliarlo, e non spostare il materiale finché non hai finito."));
                ui.horizontal(|ui| {
                    ui.label(tr("Montaggio"));
                    ui.radio_value(&mut w.mount, Mount::Overhead, tr("Dall'alto"));
                    ui.radio_value(&mut w.mount, Mount::Head, tr("Sulla testa"));
                });
                egui::Grid::new("align_pattern").num_columns(2).show(ui, |ui| {
                    ui.label(tr("Larghezza motivo"));
                    ui.add(egui::DragValue::new(&mut w.size[0]).speed(0.5).range(5.0..=5000.0).suffix(" mm").max_decimals(1));
                    ui.end_row();
                    ui.label(tr("Altezza motivo"));
                    ui.add(egui::DragValue::new(&mut w.size[1]).speed(0.5).range(5.0..=5000.0).suffix(" mm").max_decimals(1));
                    ui.end_row();
                    ui.label(tr("Larghezza elemento"));
                    ui.add(egui::DragValue::new(&mut w.feature).speed(0.1).range(1.0..=100.0).suffix(" mm").max_decimals(1));
                    ui.end_row();
                    ui.label(tr("Centro X"));
                    ui.add(egui::DragValue::new(&mut w.centre[0]).speed(0.5).suffix(" mm").max_decimals(1));
                    ui.end_row();
                    ui.label(tr("Centro Y"));
                    ui.add(egui::DragValue::new(&mut w.centre[1]).speed(0.5).suffix(" mm").max_decimals(1));
                    ui.end_row();
                });
                ui.horizontal(|ui| {
                    ui.label(tr("Predefinito"));
                    if ui.button(tr("Centro")).clicked() {
                        w.centre = [bw / 2.0, bh / 2.0];
                        if w.mount == Mount::Overhead {
                            w.size = [bw * 0.7, bh * 0.7];
                        }
                    }
                    if ui.button(tr("Zona sinistra")).clicked() {
                        w.centre = [bw / 4.0, bh / 2.0];
                        w.size = [bw * 0.35, bh * 0.7];
                    }
                    if ui.button(tr("Zona destra")).clicked() {
                        w.centre = [bw * 0.75, bh / 2.0];
                        w.size = [bw * 0.35, bh * 0.7];
                    }
                    if w.mount == Mount::Head
                        && let Some(h) = head_now
                        && ui.button(tr("Sotto la testa")).clicked()
                    {
                        w.centre = h;
                    }
                });
                ui.add_space(4.0);
                ui.horizontal(|ui| {
                    if ui.button(tr("Aggiungi il motivo al disegno")).clicked() {
                        add_pattern = true;
                    }
                    ui.label(RichText::new(tr("poi usa Inquadra e Avvia come sempre")).color(dim));
                });
                ui.add_space(8.0);
                if ui.button(tr("Il motivo è inciso: avanti")).clicked() {
                    w.step = 1;
                }
            }
            1 => {
                ui.label(RichText::new(tr("2. Inquadra il motivo")).strong());
                if w.mount == Mount::Head {
                    ui.label(tr("Sposta la testa finché il motivo è circa al centro dell'immagine, poi blocca l'immagine: RayEtch ricorda dove si trova la testa."));
                    ui.horizontal(|ui| {
                        for (l, d) in [("◀", [-1.0, 0.0]), ("▲", [0.0, 1.0]), ("▼", [0.0, -1.0]), ("▶", [1.0, 0.0])] {
                            if ui.button(l).clicked() {
                                jog = Some(d);
                            }
                        }
                        match head_now {
                            Some(h) => ui.label(RichText::new(trf("Testa: X {} Y {}", &[&format!("{:.2}", h[0]), &format!("{:.2}", h[1])])).color(dim)),
                            None => ui.label(RichText::new(tr("Posizione della testa sconosciuta: collega il laser")).color(Color32::from_rgb(220, 80, 80))),
                        };
                    });
                } else {
                    ui.label(tr("Controlla che tutto il motivo sia visibile e ben illuminato, poi blocca l'immagine."));
                }
                if let Some((t, fw, fh)) = tex {
                    picture_area(ui, t, fw, fh, |_, _| {});
                }
                ui.horizontal(|ui| {
                    if ui.button(tr("Indietro")).clicked() {
                        w.step = 0;
                    }
                    let ok = shown.is_some() && (w.mount == Mount::Overhead || head_now.is_some());
                    if ui.add_enabled(ok, egui::Button::new(tr("Blocca l'immagine"))).clicked() {
                        w.frozen = shown.clone();
                        w.head_ref = if w.mount == Mount::Head { head_now } else { None };
                        w.clicks.clear();
                        w.step = 2;
                    }
                });
            }
            2 => {
                let n = w.clicks.len();
                ui.label(RichText::new(tr("3. Indica i centri delle croci")).strong());
                if n < pts.len() {
                    ui.label(trf("Fai clic sul centro della croce {} (in ordine, riga per riga dall'alto a sinistra; la croce 1 ha un cerchio).", &[&(n + 1).to_string()]));
                } else {
                    ui.label(tr("Tutte le croci sono indicate."));
                }
                if let Some((t, fw, fh)) = tex {
                    let clicks = w.clicks.clone();
                    if let Some(q) = picture_area(ui, t, fw, fh, |p, to_s| {
                        for (i, c) in clicks.iter().enumerate() {
                            if let Some(c) = c {
                                let s = to_s(*c);
                                p.circle_stroke(s, 6.0, Stroke::new(2.0, Color32::from_rgb(255, 60, 60)));
                                p.text(s + vec2(8.0, -8.0), egui::Align2::LEFT_BOTTOM, format!("{}", i + 1), egui::FontId::proportional(13.0), Color32::from_rgb(255, 230, 0));
                            }
                        }
                    }) && n < pts.len()
                    {
                        w.clicks.push(Some(q));
                    }
                }
                ui.horizontal(|ui| {
                    if ui.add_enabled(n < pts.len(), egui::Button::new(tr("Salta questa croce"))).clicked() {
                        w.clicks.push(None);
                    }
                    if ui.add_enabled(n > 0, egui::Button::new(tr("Annulla ultimo punto"))).clicked() {
                        w.clicks.pop();
                    }
                    if ui.button(tr("Indietro")).clicked() {
                        w.step = 1;
                    }
                    let got = w.clicks.iter().flatten().count();
                    if ui.add_enabled(got >= 4, egui::Button::new(tr("Avanti"))).clicked() {
                        let (img, bed): (Vec<[f64; 2]>, Vec<[f64; 2]>) = w.clicks.iter().zip(&pts).filter_map(|(c, b)| c.map(|c| (c, *b))).unzip();
                        let f = w.frozen.as_ref().map(|f| [f.w, f.h]).unwrap_or([0, 0]);
                        w.result = homography(&img, &bed).map(|h| {
                            let rms = (img.iter().zip(&bed).map(|(i, b)| {
                                let q = apply(&h, *i);
                                (q[0] - b[0]).powi(2) + (q[1] - b[1]).powi(2)
                            }).sum::<f64>() / img.len() as f64).sqrt();
                            Alignment { img: img.clone(), bed: bed.clone(), head_ref: w.head_ref, frame: f, rms_mm: rms }
                        });
                        if w.result.is_none() {
                            app.camera.status = tr("Allineamento non valido: tre punti sono sulla stessa linea").into();
                        } else {
                            w.step = 3;
                        }
                    }
                });
            }
            _ => {
                ui.label(RichText::new(tr("4. Controlla")).strong());
                ui.label(tr("I cerchi verdi sono dove l'allineamento mette le croci: devono cadere sulle croci incise."));
                if let (Some((t, fw, fh)), Some(r)) = (tex, &w.result) {
                    let r = r.clone();
                    let pts = pts.clone();
                    picture_area(ui, t, fw, fh, |p, to_s| {
                        if let Some(h) = homography(&r.bed, &r.img) {
                            for b in &pts {
                                let s = to_s(apply(&h, *b));
                                p.circle_stroke(s, 7.0, Stroke::new(2.0, Color32::from_rgb(60, 220, 90)));
                            }
                        }
                    });
                    ui.label(trf("Errore medio: {} mm", &[&format!("{:.2}", r.rms_mm)]));
                }
                ui.horizontal(|ui| {
                    if ui.button(tr("Scarta")).clicked() {
                        w.step = 2;
                        w.clicks.clear();
                    }
                    if ui.button(tr("Salva")).clicked() {
                        finish = true;
                    }
                });
            }
        }
    });
    if add_pattern {
        add_alignment_pattern(app, &pts, w.feature);
    }
    if let Some(d) = jog {
        let step = app.jog_dist.max(0.1);
        app.jog(d[0] * step, d[1] * step);
    }
    if finish {
        let (cam, mount, result) = (w.cam, w.mount, w.result.clone());
        if let Some(c) = app.camera.conf_mut(cam) {
            c.mount = mount;
            c.alignment = result;
        }
        app.camera.save();
        app.camera.status = tr("Allineamento salvato").into();
        app.camera_capture(cam);
    } else if open {
        app.camera.ui.align = Some(w);
    }
}

/// The nine crosshairs on the current layer, the first with a circle round it, selected.
pub fn add_alignment_pattern(app: &mut RayEtch, pts: &[[f64; 2]], feature: f64) {
    use crate::model::{Geometry, Polyline, Shape};
    app.checkpoint_now();
    let r = feature / 2.0;
    let mut ids = Vec::new();
    for (i, p) in pts.iter().enumerate() {
        let mut paths = vec![
            Polyline { pts: vec![[p[0] - r, p[1]], [p[0] + r, p[1]]], closed: false },
            Polyline { pts: vec![[p[0], p[1] - r], [p[0], p[1] + r]], closed: false },
        ];
        if i == 0 {
            let ring = (0..48).map(|k| {
                let t = k as f64 / 48.0 * std::f64::consts::TAU;
                [p[0] + r * 0.7 * t.cos(), p[1] + r * 0.7 * t.sin()]
            });
            paths.push(Polyline { pts: ring.collect(), closed: true });
        }
        ids.push(app.doc.add_shape(Shape::new(0, Geometry::Path { subpaths: paths }, app.current_layer, 0.0, 0.0)));
        // the crosshair's number beside it
        let before = app.doc.shapes.len();
        crate::lasertest::add_label(&mut app.doc, &(i + 1).to_string(), feature * 0.6, app.current_layer, [p[0] + r * 1.1, p[1] + r * 1.1], 0.0);
        ids.extend(app.doc.shapes[before..].iter().map(|s| s.id));
    }
    app.selection = ids;
    app.dirty = true;
    app.camera.status = tr("Motivo aggiunto al disegno: incidilo, poi continua l'allineamento").into();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_pattern_is_nine_points_row_by_row() {
        let p = pattern_points([100.0, 50.0], [80.0, 40.0]);
        assert_eq!(p.len(), 9);
        assert_eq!(p[0], [60.0, 70.0]);
        assert_eq!(p[2], [140.0, 70.0]);
        assert_eq!(p[4], [100.0, 50.0]);
        assert_eq!(p[8], [140.0, 30.0]);
    }
}
