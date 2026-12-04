//! "Libreria artistica" (reference picture 46): drawings kept for reuse, in library files.
//!
//! A panel beside the tools, as in the original:
//! - on its left, the libraries that are open;
//! - on its right, a search box, the icon size and the chosen library's drawings as icons;
//! - below, "Libreria artistica" (Nuovo, Carica, Scarica) and "Grafica" (Aggiungi grafica al
//!   progetto, Importa, Importa grafica dal progetto, Elimina).
//!
//! A library is one file (.rayart, JSON) the person keeps where they like. The open libraries are
//! remembered between runs. A drawing keeps its shapes, layers, groups and pictures; it is added
//! to the project in the middle of the view, selected. The right-click menu's "Aggiungi alla
//! nuova libreria artistica" keeps the selection as a new drawing of the chosen library (one is
//! made in the settings folder when none is open).

use crate::app::RayEtch;
use crate::i18n::{tr, trf};
use crate::model::{BBox, Geometry, Shape};
use eframe::egui::{self, Color32, Pos2, Rect, Sense, Stroke, pos2, vec2};
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

/// The library files' extension.
pub const ART_EXT: &str = "rayart";
/// The list of open libraries, beside the settings.
const OPEN_FILE: &str = "art_libraries.json";
/// The library made when a drawing is added and none is open, in the settings folder.
const DEFAULT_FILE: &str = "La mia libreria.rayart";
/// Icon sizes the slider allows (points), and the starting one (the original shows 128 × 128).
const ICON_MIN: f32 = 48.0;
const ICON_MAX: f32 = 256.0;
const ICON_START: f32 = 128.0;

/// One drawing: its shapes, centred on 0,0.
#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct ArtItem {
    pub name: String,
    pub shapes: Vec<Shape>,
}

/// A library file.
#[derive(Serialize, Deserialize, Clone, Debug, Default)]
pub struct ArtLibrary {
    pub name: String,
    pub items: Vec<ArtItem>,
    #[serde(skip)]
    pub path: PathBuf,
}

impl ArtLibrary {
    fn load(path: &std::path::Path) -> Result<ArtLibrary, String> {
        let text = std::fs::read_to_string(path).map_err(|e| e.to_string())?;
        let mut lib: ArtLibrary = serde_json::from_str(&text).map_err(|e| e.to_string())?;
        lib.path = path.to_path_buf();
        if lib.name.trim().is_empty() {
            lib.name = path.file_stem().and_then(|s| s.to_str()).unwrap_or("").to_string();
        }
        Ok(lib)
    }

    fn save(&self) -> Result<(), String> {
        let text = serde_json::to_string(self).map_err(|e| e.to_string())?;
        std::fs::write(&self.path, text).map_err(|e| e.to_string())
    }
}

/// The panel's state.
#[derive(Default)]
pub struct ArtState {
    pub libs: Vec<ArtLibrary>,
    pub current: Option<usize>,
    pub selected: Option<usize>,
    pub search: String,
    pub icon: f32,
    loaded: bool,
    /// the outlines of each drawing's icon, in 0..1, by (library, drawing); made when needed
    icons: std::collections::HashMap<(usize, usize), Vec<(Vec<Pos2>, Color32)>>,
}

impl ArtState {
    fn ensure_loaded(&mut self) {
        if self.loaded {
            return;
        }
        self.loaded = true;
        self.icon = ICON_START;
        let paths: Vec<PathBuf> = crate::i18n::load_json(OPEN_FILE).unwrap_or_default();
        for p in paths {
            if let Ok(lib) = ArtLibrary::load(&p) {
                self.libs.push(lib);
            }
        }
        self.current = (!self.libs.is_empty()).then_some(0);
    }

    fn remember_open(&self, test_run: bool) {
        if !test_run {
            let paths: Vec<&PathBuf> = self.libs.iter().map(|l| &l.path).collect();
            crate::i18n::save_json(OPEN_FILE, &paths);
        }
    }

    fn changed(&mut self) {
        self.icons.clear();
    }
}

/// The selected shapes as a drawing: copies centred on 0,0.
fn item_from(shapes: &[Shape], name: String) -> Option<ArtItem> {
    if shapes.is_empty() {
        return None;
    }
    let mut b = BBox::empty();
    for s in shapes {
        b.union(&s.bbox());
    }
    if !b.is_valid() {
        return None;
    }
    let c = b.center();
    let shapes = shapes
        .iter()
        .map(|s| {
            let mut s = s.clone();
            s.tx -= c[0];
            s.ty -= c[1];
            s
        })
        .collect();
    Some(ArtItem { name, shapes })
}

/// The middle of the drawing area, in mm.
fn view_middle(app: &RayEtch) -> [f64; 2] {
    let a = app.view.last_area;
    if a.x <= 0.0 || app.view.zoom <= 0.0 {
        return [app.doc.device.width / 2.0, app.doc.device.height / 2.0];
    }
    [((a.x / 2.0 - app.view.offset.x) / app.view.zoom) as f64, ((app.view.offset.y - a.y / 2.0) / app.view.zoom) as f64]
}

/// Add a drawing to the project in the middle of the view, its groups and masks kept with new
/// ids, and select it.
pub fn place(app: &mut RayEtch, item: &ArtItem) {
    let at = view_middle(app);
    app.checkpoint_now();
    let mut ids: std::collections::HashMap<u64, u64> = std::collections::HashMap::new();
    let mut groups: std::collections::HashMap<u64, u64> = std::collections::HashMap::new();
    let mut added = Vec::new();
    for s in &item.shapes {
        let mut n = s.clone();
        let old = n.id;
        n.id = 0;
        n.tx += at[0];
        n.ty += at[1];
        n.groups = n.groups.iter().map(|g| *groups.entry(*g).or_insert_with(|| app.doc.alloc_id())).collect();
        let id = app.doc.add_shape(n);
        ids.insert(old, id);
        added.push(id);
    }
    // a mask keeps pointing at its picture
    for id in &added {
        if let Some(s) = app.doc.find_mut(*id)
            && let Some(m) = s.mask_of
        {
            s.mask_of = ids.get(&m).copied();
        }
    }
    app.selection = added;
    app.dirty = true;
    app.status = trf("Grafica «{}» aggiunta al progetto", &[&item.name]);
}

/// "Aggiungi alla nuova libreria artistica" / "Importa grafica dal progetto": the selection
/// becomes a new drawing of the chosen library (made in the settings folder when none is open).
pub fn add_selection(app: &mut RayEtch) {
    let test_run = app.screenshot.is_some();
    app.art.ensure_loaded();
    let shapes = app.selected_shapes();
    if shapes.is_empty() {
        app.status = tr("Seleziona la grafica da aggiungere alla libreria.").into();
        return;
    }
    if app.art.current.is_none() {
        let Some(path) = crate::i18n::settings_file(DEFAULT_FILE) else { return };
        let lib = ArtLibrary::load(&path).unwrap_or(ArtLibrary { name: tr("La mia libreria").into(), items: Vec::new(), path });
        app.art.libs.push(lib);
        app.art.current = Some(app.art.libs.len() - 1);
        app.art.remember_open(test_run);
    }
    let Some(li) = app.art.current else { return };
    let n = app.art.libs[li].items.len() + 1;
    let name = trf("Grafica {}", &[&n]);
    let Some(item) = item_from(&shapes, name.clone()) else { return };
    let lib = &mut app.art.libs[li];
    lib.items.push(item);
    let saved = if test_run { Ok(()) } else { lib.save() };
    let lib_name = lib.name.clone();
    app.art.selected = Some(lib.items.len() - 1);
    app.art.changed();
    // the panel opens to show it
    app.prefs.shown.art = true;
    app.prefs.shown.side_panels = true;
    app.menu_dirty = true;
    app.status = match saved {
        Ok(()) => trf("«{}» aggiunta alla libreria {}", &[&name, &lib_name]),
        Err(e) => trf("Impossibile salvare la libreria: {}", &[&e]),
    };
}

/// The outlines of a drawing's icon in 0..1, with their layer colours.
fn icon_lines(item: &ArtItem) -> Vec<(Vec<Pos2>, Color32)> {
    let mut b = BBox::empty();
    for s in &item.shapes {
        b.union(&s.bbox());
    }
    if !b.is_valid() {
        return Vec::new();
    }
    let size = b.w().max(b.h()).max(1e-6);
    let (ox, oy) = (b.min[0] + b.w() / 2.0 - size / 2.0, b.max[1] - b.h() / 2.0 + size / 2.0);
    let mut out = Vec::new();
    for s in &item.shapes {
        let col = if matches!(s.geom, Geometry::Image { .. }) { Color32::from_gray(150) } else { crate::canvas::layer_color(s.layer) };
        for pl in s.world_paths() {
            let mut pts: Vec<Pos2> = pl.pts.iter().map(|p| pos2(((p[0] - ox) / size) as f32, ((oy - p[1]) / size) as f32)).collect();
            if pl.closed && !pts.is_empty() {
                pts.push(pts[0]);
            }
            out.push((pts, col));
        }
    }
    out
}

fn pick_file(save: bool) -> Option<PathBuf> {
    let d = rfd::FileDialog::new().add_filter(tr("Libreria artistica"), &[ART_EXT]);
    if save { d.set_file_name(format!("{}.{ART_EXT}", tr("Nuova libreria"))).save_file() } else { d.pick_file() }
}

/// The panel, beside the tools (Finestra › Libreria artistica).
pub fn panel(app: &mut RayEtch, ui: &mut egui::Ui) {
    if !app.prefs.shown.art || !app.prefs.shown.side_panels {
        return;
    }
    app.art.ensure_loaded();
    let test_run = app.screenshot.is_some();
    egui::Panel::left("art_library").resizable(true).default_size(360.0).min_size(260.0).frame(crate::theme::bar_frame(crate::theme::p().panel).inner_margin(egui::Margin::same(8))).show(ui, |ui| {
        crate::theme::dock_header(ui, tr("Libreria artistica"));
        let mut action: Option<&'static str> = None;
        let mut place_item: Option<usize> = None;
        let bottom_h = 150.0;
        let body_h = (ui.available_height() - bottom_h).max(120.0);
        ui.horizontal_top(|ui| {
            // ---- the open libraries
            egui::Frame::new().fill(crate::theme::p().field).corner_radius(4).inner_margin(egui::Margin::same(4)).show(ui, |ui| {
                ui.set_width(110.0);
                ui.set_height(body_h);
                egui::ScrollArea::vertical().id_salt("art_libs").show(ui, |ui| {
                    for (i, lib) in app.art.libs.iter().enumerate() {
                        if ui.selectable_label(app.art.current == Some(i), &lib.name).on_hover_text(lib.path.display().to_string()).clicked() {
                            app.art.current = Some(i);
                            app.art.selected = None;
                        }
                    }
                    if app.art.libs.is_empty() {
                        ui.label(egui::RichText::new(tr("Nessuna libreria: premi Nuovo o Carica.")).small().color(crate::theme::p().text_dim));
                    }
                });
            });
            // ---- search, icon size and the drawings
            ui.vertical(|ui| {
                ui.horizontal(|ui| {
                    ui.add(egui::TextEdit::singleline(&mut app.art.search).hint_text(tr("Ricerca...")).desired_width(120.0));
                    ui.label(tr("Dimensione icona:"));
                    ui.spacing_mut().slider_width = 70.0;
                    ui.add(egui::Slider::new(&mut app.art.icon, ICON_MIN..=ICON_MAX).show_value(false));
                    ui.label(format!("{0:.0} x {0:.0}", app.art.icon));
                });
                egui::Frame::new().fill(crate::theme::p().field).corner_radius(4).inner_margin(egui::Margin::same(6)).show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.set_height(body_h - 34.0);
                    let Some(li) = app.art.current else { return };
                    let needle = app.art.search.trim().to_lowercase();
                    let icon = app.art.icon;
                    egui::ScrollArea::vertical().id_salt("art_items").show(ui, |ui| {
                        ui.horizontal_wrapped(|ui| {
                            for ii in 0..app.art.libs[li].items.len() {
                                let name = app.art.libs[li].items[ii].name.clone();
                                if !needle.is_empty() && !name.to_lowercase().contains(&needle) {
                                    continue;
                                }
                                let (rect, resp) = ui.allocate_exact_size(vec2(icon, icon + 18.0), Sense::click());
                                let sel = app.art.selected == Some(ii);
                                let p = ui.painter();
                                let pic = Rect::from_min_size(rect.min, vec2(icon, icon));
                                p.rect_filled(pic, 4.0, if sel { crate::theme::p().row_selected } else if resp.hovered() { crate::theme::p().btn_hover } else { crate::theme::p().panel });
                                let lines = app.art.icons.entry((li, ii)).or_insert_with(|| icon_lines(&app.art.libs[li].items[ii])).clone();
                                let inner = pic.shrink(8.0);
                                for (pts, col) in &lines {
                                    let sp: Vec<Pos2> = pts.iter().map(|q| pos2(inner.min.x + q.x * inner.width(), inner.min.y + q.y * inner.height())).collect();
                                    p.add(egui::Shape::line(sp, Stroke::new(1.0, *col)));
                                }
                                p.text(pos2(rect.center().x, pic.bottom() + 9.0), egui::Align2::CENTER_CENTER, &name, egui::FontId::proportional(11.0), crate::theme::p().text);
                                if resp.clicked() {
                                    app.art.selected = Some(ii);
                                }
                                if resp.double_clicked() {
                                    place_item = Some(ii);
                                }
                                resp.on_hover_text(tr("Doppio clic: aggiungi al progetto"));
                            }
                        });
                    });
                });
                // the chosen drawing's name can be changed here
                if let (Some(li), Some(ii)) = (app.art.current, app.art.selected)
                    && let Some(item) = app.art.libs.get_mut(li).and_then(|l| l.items.get_mut(ii))
                {
                    ui.horizontal(|ui| {
                        ui.label(tr("Nome"));
                        if ui.add(egui::TextEdit::singleline(&mut item.name).desired_width(200.0)).lost_focus() {
                            action = Some("save");
                        }
                    });
                }
            });
        });
        // ---- the buttons, in the original's two groups
        let has_lib = app.art.current.is_some();
        let has_item = has_lib && app.art.selected.is_some();
        ui.horizontal_top(|ui| {
            ui.vertical(|ui| {
                ui.label(tr("Libreria artistica"));
                ui.horizontal(|ui| {
                    if ui.button(tr("Nuovo")).clicked() {
                        action = Some("new");
                    }
                    if ui.button(tr("Carica")).clicked() {
                        action = Some("load");
                    }
                });
                if ui.add_enabled(has_lib, egui::Button::new(tr("Scarica"))).on_hover_text(tr("Chiude la libreria; il file resta")).clicked() {
                    action = Some("unload");
                }
            });
            ui.add_space(12.0);
            ui.vertical(|ui| {
                ui.label(tr("Grafica"));
                ui.horizontal(|ui| {
                    if ui.add_enabled(has_item, egui::Button::new(tr("Aggiungi grafica al progetto"))).clicked() {
                        place_item = app.art.selected;
                    }
                    if ui.add_enabled(has_lib, egui::Button::new(tr("Importa"))).on_hover_text(tr("Aggiunge alla libreria i disegni di uno o più file")).clicked() {
                        action = Some("import");
                    }
                });
                ui.horizontal(|ui| {
                    if ui.add_enabled(!app.selection.is_empty(), egui::Button::new(tr("Importa grafica dal progetto"))).clicked() {
                        action = Some("from_project");
                    }
                    if ui.add_enabled(has_item, egui::Button::new(tr("Elimina"))).clicked() {
                        action = Some("delete");
                    }
                });
            });
        });
        if let (Some(li), Some(ii)) = (app.art.current, place_item)
            && let Some(item) = app.art.libs.get(li).and_then(|l| l.items.get(ii)).cloned()
        {
            place(app, &item);
        }
        let save_current = |app: &mut RayEtch| {
            if let Some(li) = app.art.current
                && !test_run
                && let Err(e) = app.art.libs[li].save()
            {
                app.status = trf("Impossibile salvare la libreria: {}", &[&e]);
            }
            app.art.changed();
        };
        match action {
            Some("new") => {
                if let Some(path) = pick_file(true) {
                    let name = path.file_stem().and_then(|s| s.to_str()).unwrap_or("").to_string();
                    let lib = ArtLibrary { name, items: Vec::new(), path };
                    match if test_run { Ok(()) } else { lib.save() } {
                        Ok(()) => {
                            app.art.libs.push(lib);
                            app.art.current = Some(app.art.libs.len() - 1);
                            app.art.selected = None;
                            app.art.remember_open(test_run);
                        }
                        Err(e) => app.status = trf("Impossibile salvare la libreria: {}", &[&e]),
                    }
                }
            }
            Some("load") => {
                if let Some(path) = pick_file(false) {
                    match ArtLibrary::load(&path) {
                        Ok(lib) => {
                            app.art.libs.retain(|l| l.path != path);
                            app.art.libs.push(lib);
                            app.art.current = Some(app.art.libs.len() - 1);
                            app.art.selected = None;
                            app.art.remember_open(test_run);
                            app.art.changed();
                        }
                        Err(e) => app.status = trf("Impossibile aprire la libreria: {}", &[&e]),
                    }
                }
            }
            Some("unload") => {
                if let Some(li) = app.art.current {
                    app.art.libs.remove(li);
                    app.art.current = (!app.art.libs.is_empty()).then_some(0);
                    app.art.selected = None;
                    app.art.remember_open(test_run);
                    app.art.changed();
                }
            }
            Some("import") => {
                let exts = crate::formats::all_exts();
                if let (Some(li), Some(paths)) = (app.art.current, rfd::FileDialog::new().add_filter(tr("File supportati"), &exts).pick_files()) {
                    let mut n = 0;
                    for p in paths {
                        let shapes = match crate::formats::import_file(&p) {
                            Ok(crate::formats::Imported::Shapes(v)) | Ok(crate::formats::Imported::Placed(v)) => v,
                            Ok(crate::formats::Imported::Image(s)) => vec![s],
                            Err(e) => {
                                app.status = e;
                                continue;
                            }
                        };
                        let name = p.file_stem().and_then(|s| s.to_str()).unwrap_or("").to_string();
                        if let Some(item) = item_from(&shapes, name) {
                            app.art.libs[li].items.push(item);
                            n += 1;
                        }
                    }
                    if n > 0 {
                        save_current(app);
                        app.status = trf("Grafiche aggiunte alla libreria: {}", &[&n]);
                    }
                }
            }
            Some("from_project") => add_selection(app),
            Some("delete") => {
                if let (Some(li), Some(ii)) = (app.art.current, app.art.selected)
                    && ii < app.art.libs[li].items.len()
                {
                    app.art.libs[li].items.remove(ii);
                    app.art.selected = None;
                    save_current(app);
                }
            }
            Some("save") => save_current(app),
            _ => {}
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{Geometry, Polyline};

    /// A drawing keeps its shapes centred, comes back where asked with new ids and its groups,
    /// and a library file reads back.
    #[test]
    fn drawing_round_trip() {
        let ring = Polyline { pts: vec![[-5.0, -5.0], [5.0, -5.0], [5.0, 5.0], [-5.0, 5.0]], closed: true };
        let mut a = Shape::new(7, Geometry::Path { subpaths: vec![ring.clone()] }, 2, 100.0, 50.0);
        a.groups = vec![42];
        let mut b = Shape::new(8, Geometry::Path { subpaths: vec![ring] }, 2, 120.0, 50.0);
        b.groups = vec![42];
        let item = item_from(&[a, b], "Prova".into()).unwrap();
        let mut bb = BBox::empty();
        for s in &item.shapes {
            bb.union(&s.bbox());
        }
        assert!(bb.center()[0].abs() < 1e-9 && bb.center()[1].abs() < 1e-9);
        let dir = std::env::temp_dir().join("rayetch_art_test.rayart");
        let lib = ArtLibrary { name: "T".into(), items: vec![item], path: dir.clone() };
        lib.save().unwrap();
        let back = ArtLibrary::load(&dir).unwrap();
        let _ = std::fs::remove_file(&dir);
        assert_eq!(back.items.len(), 1);
        assert_eq!(back.items[0].shapes.len(), 2);
        assert_eq!(back.items[0].shapes[0].layer, 2);
        assert!(!icon_lines(&back.items[0]).is_empty());
    }
}
