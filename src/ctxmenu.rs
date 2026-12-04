//! The drawing area's right-click menu (reference pictures 34, 35 and 37): the edit actions on the
//! selection, a Finestra submenu with the toolbars and panels, and for a picture its own actions
//! (Traccia immagine, Regola Immagine, Salva bitmap elaborata), or with other shapes selected too
//! (picture 40) Applica maschera all'immagine and Ritaglia immagine. Right-clicking a shape that isn't
//! selected selects it first, as the original does; right-clicking empty space keeps the selection.

use crate::app::{RayEtch, RightTab};
use crate::i18n::tr;
use crate::panels::TbIcon;
use eframe::egui::{self, Color32, Pos2, Stroke, StrokeKind, pos2, vec2};

/// The icon drawn left of a row (the original shows one beside the edit actions only).
#[derive(Clone, Copy)]
enum Icon {
    None,
    Tb(TbIcon),
    Ic(crate::icons::Ic),
    SelectAll,
    Group,
    Ungroup,
}

/// One row: an action id from the menus, its label, its icon. None is a separator.
type Row = Option<(&'static str, &'static str, Icon)>;

/// The rows for what is selected now, in the original's order.
fn rows(app: &RayEtch) -> Vec<Row> {
    let has_sel = !app.selection.is_empty();
    let image = app.selected_image().is_some();
    let all_locked = has_sel && app.doc.shapes.iter().filter(|s| app.selection.contains(&s.id)).all(|s| s.locked);
    let mut v: Vec<Row> = vec![
        Some(("cut", tr("Taglia"), Icon::Tb(TbIcon::Cut))),
        Some(("copy", tr("Copia"), Icon::Tb(TbIcon::Copy))),
        Some(("paste", tr("Incolla"), Icon::Tb(TbIcon::Paste))),
        Some(("paste_in_place", tr("Incolla in posizione"), Icon::None)),
        Some(("duplicate", tr("Duplica"), Icon::Tb(TbIcon::Copy))),
        None,
        Some(("delete", tr("Elimina"), Icon::Tb(TbIcon::Delete))),
        None,
        Some(("select_all", tr("Seleziona tutto"), Icon::SelectAll)),
        Some(("group", tr("Raggruppa"), Icon::Group)),
        Some(("ungroup", tr("Separa"), Icon::Ungroup)),
    ];
    // with something selected: lock it (or unlock it when it is all locked already)
    if has_sel {
        v.push(if all_locked {
            Some(("unlock_shapes", tr("Sblocca le forme selezionate"), Icon::Ic(crate::icons::Ic::Lock(false))))
        } else {
            Some(("lock", tr("Blocca le forme selezionate"), Icon::Ic(crate::icons::Ic::Lock(true))))
        });
    }
    v.extend([None, Some(("convert_path", tr("Converti in percorso"), Icon::None)), Some(("convert_bitmap", tr("Converti in bitmap"), Icon::None))]);
    // a picture selected together with other shapes (reference picture 40): mask or crop the
    // picture with them, instead of the picture-only actions
    let with_shapes = image && app.doc.shapes.iter().any(|s| app.selection.contains(&s.id) && !matches!(s.geom, crate::model::Geometry::Image { .. }) && !app.doc.is_live_mask(s));
    if image {
        // RayEtch has no art library yet: shown greyed out, as in the Finestra menu
        v.extend([None, Some(("art_library_add", tr("Aggiungi alla nuova libreria artistica"), Icon::None))]);
    }
    if with_shapes {
        v.extend([Some(("img_mask", tr("Applica maschera all'immagine"), Icon::None)), Some(("img_crop", tr("Ritaglia immagine"), Icon::None))]);
    }
    // a masked picture, or its mask (reference picture 55)
    if app.masked_target().is_some() {
        if !image {
            v.extend([None, Some(("art_library_add", tr("Aggiungi alla nuova libreria artistica"), Icon::None))]);
        }
        v.extend([
            Some(("img_unmask", tr("Rimuovi maschera dall'immagine"), Icon::None)),
            Some(("img_flatten", tr("Ritaglia immagine con la maschera"), Icon::None)),
        ]);
    }
    v.extend([None, Some(("preview", tr("Anteprima"), Icon::Ic(crate::icons::Ic::Monitor)))]);
    if image && !with_shapes {
        v.extend([
            Some(("img_trace", tr("Traccia immagine"), Icon::None)),
            Some(("img_adjust", tr("Regola Immagine"), Icon::None)),
            Some(("img_save", tr("Salva bitmap elaborata"), Icon::None)),
        ]);
    }
    v.extend([None, Some(("show_properties", tr("Mostra proprietà"), Icon::None))]);
    v
}

/// Whether a row can run now.
fn enabled(app: &RayEtch, id: &str) -> bool {
    match id {
        "art_library_add" => !app.selection.is_empty(),
        "show_properties" => true,
        _ => app.can(id),
    }
}

fn paint_icon(p: &egui::Painter, c: Pos2, icon: Icon, fg: Color32) {
    let st = Stroke::new(1.3, fg);
    match icon {
        Icon::None => {}
        Icon::Tb(t) => crate::panels::paint_tb(p, c, 0.72, t, fg),
        Icon::Ic(i) => crate::icons::paint(p, c, 14.0, i, fg),
        Icon::SelectAll => {
            // the four corners of a selection box
            for (sx, sy) in [(-1.0f32, -1.0f32), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)] {
                let corner = pos2(c.x + sx * 6.5, c.y + sy * 6.5);
                p.line_segment([corner, pos2(corner.x - sx * 4.0, corner.y)], st);
                p.line_segment([corner, pos2(corner.x, corner.y - sy * 4.0)], st);
            }
        }
        Icon::Group => {
            let r = |x0: f32, y0: f32, x1: f32, y1: f32| egui::Rect::from_min_max(pos2(c.x + x0, c.y + y0), pos2(c.x + x1, c.y + y1));
            p.rect_stroke(r(-6.5, -6.5, 1.0, 1.0), 1.0, st, StrokeKind::Middle);
            p.rect_stroke(r(-1.0, -1.0, 6.5, 6.5), 1.0, st, StrokeKind::Middle);
        }
        Icon::Ungroup => {
            let r = |x0: f32, y0: f32, x1: f32, y1: f32| egui::Rect::from_min_max(pos2(c.x + x0, c.y + y0), pos2(c.x + x1, c.y + y1));
            p.rect_stroke(r(-7.0, -7.0, -1.5, -1.5), 1.0, st, StrokeKind::Middle);
            p.rect_stroke(r(1.5, 1.5, 7.0, 7.0), 1.0, st, StrokeKind::Middle);
        }
    }
}

/// A menu row with room for an icon on its left; true when clicked.
fn row(ui: &mut egui::Ui, label: &str, icon: Icon, on: bool) -> bool {
    let slot = egui::IdSalt::new("ctx_icon");
    let r = ui.add_enabled_ui(on, |ui| egui::Button::new((egui::Atom::custom(slot, vec2(16.0, 16.0)), label)).atom_ui(ui)).inner;
    if let Some(rect) = r.rect(slot) {
        let fg = if on { crate::theme::p().ink } else { crate::theme::p().text_dim.gamma_multiply(0.6) };
        paint_icon(ui.painter(), rect.center(), icon, fg);
    }
    on && r.response.clicked()
}

/// The menu of the drawing area (`resp`), opened by a right click there.
pub fn canvas_menu(app: &mut RayEtch, resp: &egui::Response) {
    let ctx = resp.ctx.clone();
    let popup = egui::Popup::context_menu(resp).id(egui::Id::unique("canvas_context_menu"));
    if !popup.is_open() && !resp.secondary_clicked() {
        return;
    }
    let rows: Vec<(Row, bool)> = rows(app).into_iter().map(|r| (r, r.is_some_and(|(id, _, _)| enabled(app, id)))).collect();
    let panels = crate::windowmenu::panel_list(app);
    let mut action: Option<&'static str> = None;
    let mut panel: Option<&'static str> = None;
    popup.show(|ui| {
        ui.set_min_width(230.0);
        ui.menu_button(tr("Finestra"), |ui| {
            for (id, label, checked, on) in &panels {
                let mut c = *checked;
                if ui.add_enabled(*on, egui::Checkbox::new(&mut c, *label)).clicked() {
                    panel = Some(id);
                    ui.close();
                }
            }
        });
        for (r, on) in &rows {
            match r {
                None => {
                    ui.separator();
                }
                Some((id, label, icon)) => {
                    if row(ui, label, *icon, *on) {
                        action = Some(id);
                        ui.close();
                    }
                }
            }
        }
    });
    if let Some(id) = panel {
        crate::windowmenu::run(app, &ctx, id);
    }
    match action {
        // "Mostra proprietà": the Proprietà forma panel, in front
        Some("show_properties") => {
            app.prefs.shown.shape = true;
            app.prefs.shown.side_panels = true;
            app.right_tab = RightTab::Shape;
            if app.screenshot.is_none() {
                app.prefs.save();
            }
            crate::prefs::set_current(&app.prefs);
            app.menu_dirty = true;
        }
        Some("art_library_add") => crate::artlib::add_selection(app),
        Some(id) => crate::sysmenu::run(app, &ctx, id),
        None => {}
    }
}
