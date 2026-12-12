//! "Regola Immagine" (reference pictures 41 and 42): the picture as imported on the left and the
//! final one on the right, as it will be engraved (its own adjustments, then its row's image
//! mode, interval and Negativo: in picture 42 Negativo turns the right one over, the person said),
//! with the picture row's settings (Impostazioni Livello) and the picture's own settings
//! (Impostazioni immagine) below. Every change shows at once, on the canvas too; Annulla puts
//! both back as they were. The two pictures zoom and pan together (the person asked): the wheel
//! or a pinch over either zooms both about the pointer, dragging pans both, a double click (or
//! Adatta) shows them whole again. "Impostazioni predefinite" (reference pictures 42 and 56) keeps
//! named presets of all these settings: pick one to apply it, save the current ones under a
//! name, delete one, or bring presets in from a file and save them to one. The list has the
//! built-in presets first, then the person's own (reference picture 57).

use crate::app::RayEtch;
use crate::i18n::{tr, trf};
use crate::model::{CutSetting, Geometry, IMAGE_ROW, ImageAdjust, ImageMode, Shape};
use eframe::egui::{self, Color32, vec2};

/// Most cells of the final (right) preview; a larger engraving is previewed at a coarser interval.
const PREVIEW_CELLS: usize = 3_000_000;
/// Longest side of the original (left) preview, in pixels: its own pixels, so zooming shows them.
const PREVIEW_SIDE: usize = 4096;
/// Width of every number box in the window (points): wide enough for "-100" and "317,5", so
/// a changing value never changes the layout.
const VALUE_BOX_W: f32 = 64.0;
/// Deepest zoom of the previews.
const MAX_ZOOM: f32 = 32.0;

/// A named set of Regola Immagine settings ("Impostazioni predefinite").
#[derive(serde::Serialize, serde::Deserialize, Clone, Debug, PartialEq)]
pub struct ImagePreset {
    pub name: String,
    pub adjust: ImageAdjust,
    pub image_mode: ImageMode,
    pub negative: bool,
    pub interval: f64,
    pub cells_per_inch: f64,
    pub halftone_angle: f64,
}

impl ImagePreset {
    fn from(name: &str, adj: &ImageAdjust, cs: &CutSetting) -> ImagePreset {
        ImagePreset { name: name.to_string(), adjust: *adj, image_mode: cs.image_mode, negative: cs.negative, interval: cs.interval, cells_per_inch: cs.cells_per_inch, halftone_angle: cs.halftone_angle }
    }

    fn apply(&self, adj: &mut ImageAdjust, cs: &mut CutSetting) {
        *adj = self.adjust;
        cs.image_mode = self.image_mode;
        cs.negative = self.negative;
        cs.interval = self.interval;
        cs.cells_per_inch = self.cells_per_inch;
        cs.halftone_angle = self.halftone_angle;
    }
}

/// The presets file beside the settings.
const PRESETS_FILE: &str = "image_presets.json";

/// The built-in presets, listed first under "Impostazioni predefinite integrate" (reference
/// picture 57, there "Basic" and "Black Paint on White", named in the language in use): Base (no
/// adjustments, a layer's default image settings; estimated) and Vernice nera su bianco with the
/// values reference picture 42 shows (Stucki, Negativo, 0.08 mm,
/// contrast 5, brightness -5, gamma 1.5, enhance 4 / 250). They can't be deleted.
pub fn builtin_presets() -> Vec<ImagePreset> {
    let cs = CutSetting::default();
    vec![
        // their names in the language in use (the person asked)
        ImagePreset { name: tr("Base").into(), adjust: ImageAdjust::default(), image_mode: cs.image_mode, negative: false, interval: cs.interval, cells_per_inch: cs.cells_per_inch, halftone_angle: cs.halftone_angle },
        ImagePreset {
            name: tr("Vernice nera su bianco").into(),
            adjust: ImageAdjust { brightness: -5.0, contrast: 5.0, gamma: 1.5, sharpen_radius: 4, sharpen_amount: 250.0, denoise: 0 },
            image_mode: ImageMode::Stucki,
            negative: true,
            interval: 0.08,
            cells_per_inch: 50.0,
            halftone_angle: 22.5,
        },
    ]
}

/// The person's own presets ("Impostazioni predefinite utente"), saved beside the settings.
pub fn load_presets() -> Vec<ImagePreset> {
    crate::i18n::load_json::<Vec<ImagePreset>>(PRESETS_FILE).unwrap_or_default()
}

/// A small icon button of the toolbar's style.
fn icon_button(ui: &mut egui::Ui, icon: crate::panels::TbIcon, tip: &str, enabled: bool) -> bool {
    let (rect, resp) = ui.allocate_exact_size(vec2(28.0, 26.0), if enabled { egui::Sense::click() } else { egui::Sense::hover() });
    let p = crate::theme::p();
    ui.painter().rect_filled(rect, 4.0, if resp.hovered() && enabled { p.btn_hover } else { p.field });
    crate::panels::paint_tb(ui.painter(), rect.center(), 0.75, icon, if enabled { p.ink } else { p.text_dim.gamma_multiply(0.6) });
    enabled && resp.on_hover_text(tip).clicked()
}

/// What part of the picture both previews show: `zoom` 1 is the whole picture, `center` is the
/// middle of what shows, in the picture's 0..1 coordinates.
#[derive(Clone, Copy)]
struct View {
    zoom: f32,
    center: egui::Pos2,
}

impl View {
    const WHOLE: View = View { zoom: 1.0, center: egui::pos2(0.5, 0.5) };

    /// The part of the picture shown, in 0..1 coordinates.
    fn uv(&self) -> egui::Rect {
        egui::Rect::from_center_size(self.center, egui::Vec2::splat(1.0 / self.zoom))
    }

    /// Keep what shows inside the picture.
    fn clamp(&mut self) {
        self.zoom = self.zoom.clamp(1.0, MAX_ZOOM);
        let h = 0.5 / self.zoom;
        self.center.x = self.center.x.clamp(h, 1.0 - h);
        self.center.y = self.center.y.clamp(h, 1.0 - h);
    }
}
/// Each preview's box in the window (points).
const PREVIEW_BOX: egui::Vec2 = egui::Vec2::new(440.0, 400.0);

struct Preview {
    key: u64,
    left: egui::TextureHandle,
    right: egui::TextureHandle,
    right_px: [usize; 2],
}

pub struct AdjustWin {
    pub image: u64,
    orig: ImageAdjust,
    orig_cs: CutSetting,
    row: usize,
    invert: bool,
    preview: Option<Preview>,
    view: View,
    presets: Vec<ImagePreset>,
    /// the preset picked in the list: (built-in, name)
    preset: Option<(bool, String)>,
    /// the name being typed for "save as preset"
    naming: Option<String>,
}

impl AdjustWin {
    pub fn new(app: &RayEtch, image: u64) -> Option<AdjustWin> {
        let s = app.doc.find(image)?;
        let row = IMAGE_ROW + s.layer;
        Some(AdjustWin { image, orig: s.adjust, orig_cs: app.doc.row_cut(row).clone(), row, invert: false, preview: None, view: View::WHOLE, presets: load_presets(), preset: None, naming: None })
    }
}

/// The picture as its row will engrave it, `cols` × `rows` grey pixels (black = burned), at most
/// `max_cells` (a coarser interval for previews); None when it would be larger still.
pub(crate) fn processed_bitmap(s: &Shape, cs: &CutSetting, max_cells: usize) -> Option<(usize, usize, Vec<u8>)> {
    let Geometry::Image { w, h, px_w, px_h, .. } = &s.geom else { return None };
    if *px_w == 0 || *px_h == 0 {
        return None;
    }
    let gray = s.shown_gray();
    let mut interval = cs.interval.max(0.02);
    let (ww, hh) = (w * s.sx.abs(), h * s.sy.abs());
    let cells = (ww / interval).ceil() * (hh / interval).ceil();
    if cells > max_cells as f64 {
        if max_cells >= 40_000_000 {
            return None;
        }
        interval *= (cells / max_cells as f64).sqrt();
    }
    let (cols, rows) = ((ww / interval).ceil().max(1.0) as usize, (hh / interval).ceil().max(1.0) as usize);
    let mut grid = vec![0.0f64; cols * rows];
    for r in 0..rows {
        for c in 0..cols {
            let (u, v) = (((c as f64 + 0.5) / cols as f64 * *px_w as f64) as usize, ((r as f64 + 0.5) / rows as f64 * *px_h as f64) as usize);
            let i = v.min(*px_h as usize - 1) * *px_w as usize + u.min(*px_w as usize - 1);
            // a transparent pixel is off the picture (never burned)
            if s.image_alpha().is_some_and(|a| a[i] < crate::model::SOLID_ALPHA) {
                grid[r * cols + c] = -1.0;
                continue;
            }
            let g = gray[i] as f64 / 255.0;
            grid[r * cols + c] = if cs.negative { g } else { 1.0 - g };
        }
    }
    crate::imageproc::apply(cs, &mut grid, cols, rows, 0.0, rows as f64 * interval, interval);
    Some((cols, rows, grid.iter().map(|v| (255.0 - v.clamp(0.0, 1.0) * 255.0).round() as u8).collect()))
}

/// `crisp`: each cell drawn as it is, without smoothing. The final picture needs it: smoothed
/// down to the window, every dither looked like the same grey and changing Modalità Immagine
/// seemed to do nothing (the person noticed). The original picture is smoothed.
fn texture(ctx: &egui::Context, name: &str, w: usize, h: usize, px: &[u8], invert: bool, crisp: bool) -> egui::TextureHandle {
    let px: Vec<u8> = if invert { px.iter().map(|v| 255 - v).collect() } else { px.to_vec() };
    let options = if crisp { egui::TextureOptions::NEAREST } else { egui::TextureOptions { mipmap_mode: Some(egui::TextureFilter::Linear), ..egui::TextureOptions::LINEAR } };
    ctx.load_texture(name, egui::ColorImage::from_gray([w, h], &px), options)
}

/// The picture as imported (before its adjustments), shrunk to at most PREVIEW_SIDE on its
/// longest side.
fn original_small(s: &Shape) -> Option<(usize, usize, Vec<u8>)> {
    let Geometry::Image { px_w, px_h, gray, .. } = &s.geom else { return None };
    let (pw, ph) = (*px_w as usize, *px_h as usize);
    if pw == 0 || ph == 0 || gray.len() < pw * ph {
        return None;
    }
    let k = (pw.max(ph) as f64 / PREVIEW_SIDE as f64).max(1.0);
    let (w, h) = (((pw as f64 / k).round() as usize).max(1), ((ph as f64 / k).round() as usize).max(1));
    let mut out = Vec::with_capacity(w * h);
    for y in 0..h {
        for x in 0..w {
            let (u, v) = (((x as f64 + 0.5) * k) as usize, ((y as f64 + 0.5) * k) as usize);
            out.push(gray[v.min(ph - 1) * pw + u.min(pw - 1)]);
        }
    }
    Some((w, h, out))
}

/// A preview fitted in its box, centred, with its size in pixels under it, showing `view`'s part
/// of the picture; the wheel, a pinch, a drag or a double click over it change `view` (which
/// both previews share).
fn preview_box(ui: &mut egui::Ui, tex: &egui::TextureHandle, px: [usize; 2], view: &mut View) {
    let (rect, resp) = ui.allocate_exact_size(PREVIEW_BOX + vec2(0.0, 26.0), egui::Sense::click_and_drag());
    let area = egui::Rect::from_min_size(rect.min, PREVIEW_BOX);
    let s = tex.size_vec2();
    let k = (PREVIEW_BOX.x / s.x).min(PREVIEW_BOX.y / s.y);
    let r = egui::Rect::from_center_size(area.center(), s * k);
    // the pointer's place in the picture (0..1) for what shows now
    let to_uv = |v: &View, p: egui::Pos2| {
        let uv = v.uv();
        egui::pos2(uv.min.x + (p.x - r.min.x) / r.width() * uv.width(), uv.min.y + (p.y - r.min.y) / r.height() * uv.height())
    };
    if let Some(p) = resp.hover_pos().filter(|p| r.contains(*p)) {
        let (scroll, pinch) = ui.input(|i| (i.smooth_scroll_delta.y, i.zoom_delta()));
        let factor = pinch * (scroll * 0.003).exp();
        if (factor - 1.0).abs() > 1e-4 {
            let before = to_uv(view, p);
            view.zoom *= factor;
            view.clamp();
            // the point under the pointer stays under it
            let after = to_uv(view, p);
            view.center += before - after;
            view.clamp();
        }
    }
    if resp.dragged() {
        let d = resp.drag_delta();
        view.center -= vec2(d.x / r.width(), d.y / r.height()) / view.zoom;
        view.clamp();
    }
    if resp.double_clicked() {
        *view = View::WHOLE;
    }
    if resp.hovered() && view.zoom > 1.0 {
        ui.ctx().set_cursor_icon(if resp.dragged() { egui::CursorIcon::Grabbing } else { egui::CursorIcon::Grab });
    }
    ui.painter().rect_filled(r, 10.0, Color32::WHITE);
    egui::Image::new((tex.id(), s * k)).uv(view.uv()).corner_radius(10.0).paint_at(ui, r);
    ui.painter().text(egui::pos2(area.center().x, area.bottom() + 14.0), egui::Align2::CENTER_CENTER, format!("{} x {}", px[0], px[1]), egui::FontId::proportional(14.0), crate::theme::p().text);
}

/// Draw the window; Some(it) while it stays open.
pub fn show(app: &mut RayEtch, ctx: &egui::Context, mut w: AdjustWin) -> Option<AdjustWin> {
    let Some(shape) = app.doc.find(w.image).cloned() else { return None };
    let Geometry::Image { px_w, px_h, .. } = &shape.geom else { return None };
    let (px_w, px_h) = (*px_w as usize, *px_h as usize);
    let mut adj = shape.adjust;
    let mut cs = app.doc.row_cut(w.row).clone();
    // the previews, made again only when something that shows in them changed
    let key = {
        use std::hash::{Hash, Hasher};
        let mut h = std::collections::hash_map::DefaultHasher::new();
        serde_json::to_string(&adj).unwrap_or_default().hash(&mut h);
        serde_json::to_string(&cs).unwrap_or_default().hash(&mut h);
        w.invert.hash(&mut h);
        h.finish()
    };
    if w.preview.as_ref().is_none_or(|p| p.key != key) {
        // left: as imported; right: the final picture, as it will be engraved
        let left = original_small(&shape);
        let mut shown = shape.clone();
        shown.adjust = adj;
        let right = processed_bitmap(&shown, &cs, PREVIEW_CELLS);
        if let (Some((lw, lh, lpx)), Some((rw, rh, rpx))) = (left, right) {
            w.preview = Some(Preview {
                key,
                // Inverti Display turns only the final picture over, as the original does
                left: texture(ctx, "adjust_left", lw, lh, &lpx, false, false),
                right: texture(ctx, "adjust_right", rw, rh, &rpx, w.invert, true),
                right_px: [rw, rh],
            });
        }
    }
    let mut open = true;
    let mut action: Option<bool> = None;
    let mut changed_adj = false;
    let mut changed_cs = false;
    crate::theme::centered(ctx, "adjust_image", egui::Window::new(tr("Regola Immagine")).open(&mut open).resizable(false).collapsible(false)).show(ctx, |ui| {
        ui.set_width(PREVIEW_BOX.x * 2.0 + 40.0);
        if let Some(p) = &w.preview {
            ui.horizontal(|ui| {
                preview_box(ui, &p.left, [px_w, px_h], &mut w.view);
                ui.separator();
                preview_box(ui, &p.right, p.right_px, &mut w.view);
            });
        }
        ui.horizontal(|ui| {
            // everything back: the picture's settings to none, the row's as they were when the
            // window opened (Negativo, mode, interval…)
            if ui.button(tr("Ripristina tutto")).clicked() {
                adj = ImageAdjust::default();
                cs = w.orig_cs.clone();
                changed_adj = true;
                changed_cs = true;
            }
            ui.add_space(16.0);
            // zoom of both pictures together
            if ui.button("−").on_hover_text(tr("Riduci entrambe le immagini")).clicked() {
                w.view.zoom /= 1.5;
                w.view.clamp();
            }
            ui.label(format!("{:.0} %", w.view.zoom * 100.0));
            if ui.button("+").on_hover_text(tr("Ingrandisci entrambe le immagini")).clicked() {
                w.view.zoom *= 1.5;
                w.view.clamp();
            }
            if ui.button(tr("Adatta")).on_hover_text(tr("Mostra le immagini intere (anche doppio clic)")).clicked() {
                w.view = View::WHOLE;
            }
            ui.label(egui::RichText::new(tr("Rotellina: zoom · trascina: sposta")).small().color(crate::theme::p().text_dim));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                crate::panels::switch(ui, &mut w.invert, tr("Inverti Display")).on_hover_text(tr("Mostra l'immagine finale con i colori invertiti, solo sullo schermo: utile per vedere come apparirà su un materiale scuro, dove il laser schiarisce invece di scurire. Non cambia l'incisione."));
            });
        });
        // "Impostazioni predefinite": pick, save, delete, bring in, save to a file
        let mut presets_changed = false;
        ui.horizontal(|ui| {
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                use crate::panels::TbIcon;
                let builtins = builtin_presets();
                let picked = w.preset.clone().filter(|(b, n)| if *b { builtins.iter().any(|p| &p.name == n) } else { w.presets.iter().any(|p| &p.name == n) });
                // only the person's own presets can be deleted
                let user_pick = picked.clone().filter(|(b, _)| !*b).map(|(_, n)| n);
                if icon_button(ui, TbIcon::Export, tr("Salva le impostazioni predefinite in un file"), !w.presets.is_empty()) {
                    if let Some(path) = rfd::FileDialog::new().add_filter("JSON", &["json"]).set_file_name("impostazioni-immagine.json").save_file() {
                        let ok = serde_json::to_string_pretty(&w.presets).ok().is_some_and(|t| std::fs::write(&path, t).is_ok());
                        app.status = if ok { trf("Impostazioni predefinite salvate in {}", &[&path.display()]) } else { tr("Salvataggio non riuscito").to_string() };
                    }
                }
                if icon_button(ui, TbIcon::Import, tr("Carica impostazioni predefinite da un file"), true) {
                    if let Some(path) = rfd::FileDialog::new().add_filter("JSON", &["json"]).pick_file() {
                        match std::fs::read_to_string(&path).ok().and_then(|t| serde_json::from_str::<Vec<ImagePreset>>(&t).ok()) {
                            Some(list) => {
                                let n = list.len();
                                for p in list {
                                    w.presets.retain(|q| q.name != p.name);
                                    w.presets.push(p);
                                }
                                presets_changed = true;
                                app.status = trf("Impostazioni predefinite caricate: {}", &[&n]);
                            }
                            None => app.status = tr("Il file non contiene impostazioni predefinite").to_string(),
                        }
                    }
                }
                if icon_button(ui, TbIcon::Delete, tr("Elimina l'impostazione predefinita scelta"), user_pick.is_some()) {
                    w.presets.retain(|p| Some(&p.name) != user_pick.as_ref());
                    w.preset = None;
                    presets_changed = true;
                }
                if icon_button(ui, TbIcon::Save, tr("Salva le impostazioni attuali come predefinite"), true) {
                    w.naming = Some(user_pick.clone().unwrap_or_default());
                }
                egui::ComboBox::from_id_salt("adj_presets").width(260.0).selected_text(picked.clone().map(|p| p.1).unwrap_or_default()).show_ui(ui, |ui| {
                    // two groups, as the original lists them (reference picture 57)
                    let user = w.presets.clone();
                    for (builtin, header, list) in [(true, tr("-----Impostazioni predefinite integrate-----"), &builtins), (false, tr("-------Impostazioni predefinite utente-------"), &user)] {
                        ui.add_enabled(false, egui::Label::new(header));
                        for p in list {
                            let on = picked.as_ref().is_some_and(|(b, n)| *b == builtin && n == &p.name);
                            if ui.selectable_label(on, &p.name).clicked() {
                                p.apply(&mut adj, &mut cs);
                                w.preset = Some((builtin, p.name.clone()));
                                changed_adj = true;
                                changed_cs = true;
                            }
                        }
                    }
                });
                ui.label(tr("Impostazioni predefinite"));
            });
        });
        // the name for the current settings, when saving them
        let mut save_as: Option<String> = None;
        if let Some(name) = w.naming.as_mut() {
            ui.horizontal(|ui| {
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.button(crate::i18n::cancel()).clicked() {
                        save_as = Some(String::new());
                    }
                    let ok = !name.trim().is_empty();
                    if ui.add_enabled(ok, egui::Button::new(tr("Salva"))).clicked() {
                        save_as = Some(name.trim().to_string());
                    }
                    let r = ui.add(egui::TextEdit::singleline(name).desired_width(260.0).hint_text(tr("Nome")));
                    if ok && r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                        save_as = Some(name.trim().to_string());
                    }
                    ui.label(tr("Salva come:"));
                });
            });
        }
        if let Some(name) = save_as {
            w.naming = None;
            if !name.is_empty() {
                // a preset of the same name is replaced
                let p = ImagePreset::from(&name, &adj, &cs);
                match w.presets.iter_mut().find(|q| q.name == name) {
                    Some(q) => *q = p,
                    None => w.presets.push(p),
                }
                w.preset = Some((false, name));
                presets_changed = true;
            }
        }
        // a test run (--screenshot) never writes the person's settings
        if presets_changed && app.screenshot.is_none() {
            crate::i18n::save_json(PRESETS_FILE, &w.presets);
        }
        ui.add_space(4.0);
        ui.columns(2, |c| {
            // ---- the picture row's settings
            c[0].label(egui::RichText::new(tr("Impostazioni Livello")).strong());
            egui::Frame::group(c[0].style()).show(&mut c[0], |ui| {
                egui::Grid::new("adj_layer").num_columns(4).spacing(vec2(8.0, 6.0)).show(ui, |ui| {
                    ui.spacing_mut().interact_size.x = VALUE_BOX_W;
                    ui.label(tr("Modalità Immagine:"));
                    egui::ComboBox::from_id_salt("adj_mode").selected_text(crate::panels::image_mode_it(cs.image_mode)).show_ui(ui, |ui| {
                        for m in ImageMode::ALL {
                            changed_cs |= ui.selectable_value(&mut cs.image_mode, m, crate::panels::image_mode_it(m)).changed();
                        }
                    });
                    ui.label(tr("Negativo"));
                    changed_cs |= crate::panels::switch(ui, &mut cs.negative, "").changed();
                    ui.end_row();
                    let halftone = matches!(cs.image_mode, ImageMode::Halftone | ImageMode::Newsprint);
                    ui.label(tr("Celle per pollice"));
                    changed_cs |= ui.add_enabled(halftone, crate::i18n::dv(&mut cs.cells_per_inch).speed(0.5).range(1.0..=200.0).max_decimals(1)).changed();
                    ui.label(tr("Intervallo Linea (mm)"));
                    changed_cs |= ui.add(crate::i18n::dv(&mut cs.interval).speed(0.001).range(0.01..=5.0).max_decimals(3)).changed();
                    ui.end_row();
                    ui.label(tr("Angolo di mezzitoni"));
                    changed_cs |= ui.add_enabled(halftone, crate::i18n::dv(&mut cs.halftone_angle).speed(0.5).range(0.0..=180.0).max_decimals(1)).changed();
                    // DPI and the line interval are the same setting
                    ui.label(tr("DPI"));
                    let mut dpi = 25.4 / cs.interval.max(0.01);
                    // a typed number applies when the box is left: applied while typing, the first digit fell
                    // below the minimum and came back as 5 (the person, 12 December 2026)
                    if ui.add(crate::i18n::dv(&mut dpi).speed(1.0).range(5.0..=2540.0).max_decimals(1).update_while_editing(false)).changed() {
                        cs.interval = 25.4 / dpi;
                        changed_cs = true;
                    }
                    ui.end_row();
                });
            });
            // ---- the picture's own settings
            c[1].label(egui::RichText::new(tr("Impostazioni immagine")).strong());
            egui::Frame::group(c[1].style()).show(&mut c[1], |ui| {
                egui::Grid::new("adj_image").num_columns(4).spacing(vec2(8.0, 6.0)).show(ui, |ui| {
                    // the number boxes keep one width whatever the value ("-100", "0,700"), so
                    // dragging a slider doesn't push the rest of the window about (the person saw
                    // the gamma box grow and shrink)
                    ui.spacing_mut().interact_size.x = VALUE_BOX_W;
                    ui.label(tr("Contrasto:"));
                    changed_adj |= ui.add(egui::Slider::new(&mut adj.contrast, -100.0..=100.0).fixed_decimals(0)).changed();
                    ui.label(tr("Ottimizza Raggio:"));
                    changed_adj |= ui.add(egui::Slider::new(&mut adj.sharpen_radius, 0..=20)).changed();
                    ui.end_row();
                    ui.label(tr("Luminosità:"));
                    changed_adj |= ui.add(egui::Slider::new(&mut adj.brightness, -100.0..=100.0).fixed_decimals(0)).changed();
                    ui.label(tr("Ottimizza Quantità:"));
                    changed_adj |= ui.add(egui::Slider::new(&mut adj.sharpen_amount, 0.0..=500.0).fixed_decimals(0)).changed();
                    ui.end_row();
                    ui.label(tr("Gamma:"));
                    // always three decimals, as the original shows it ("1,000")
                    changed_adj |= ui
                        .add(
                            egui::Slider::new(&mut adj.gamma, 0.1..=4.0)
                                .fixed_decimals(3)
                                // the language's decimal mark, as the other boxes ("1,000")
                                .custom_formatter(|v, _| format!("{v:.3}").replace('.', &crate::i18n::decimal_char().to_string()))
                                .custom_parser(|t| t.replace(',', ".").trim().parse().ok()),
                        )
                        .changed();
                    ui.end_row();
                });
            });
        });
        ui.add_space(8.0);
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if ui.add(egui::Button::new(egui::RichText::new(tr("OK")).strong()).min_size(vec2(96.0, 26.0))).clicked() {
                action = Some(true);
            }
            if ui.add(egui::Button::new(crate::i18n::cancel()).min_size(vec2(96.0, 26.0))).clicked() {
                action = Some(false);
            }
        });
    });
    if changed_adj
        && let Some(s) = app.doc.find_mut(w.image)
    {
        s.adjust = adj;
        app.dirty = true;
    }
    if changed_cs {
        *app.doc.row_cut_mut(w.row) = cs;
        app.dirty = true;
    }
    if !open && action.is_none() {
        action = Some(false);
    }
    match action {
        Some(true) => {
            app.status = tr("Immagine regolata").into();
            None
        }
        Some(false) => {
            // Annulla: the picture's settings and its row's as they were when the window opened
            if let Some(s) = app.doc.find_mut(w.image) {
                s.adjust = w.orig;
            }
            *app.doc.row_cut_mut(w.row) = w.orig_cs.clone();
            app.undo.pop();
            app.status = trf("Regolazioni annullate ({})", &[&crate::model::layer_name(crate::model::row_layer(w.row))]);
            None
        }
        None => Some(w),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A preset keeps every Regola Immagine setting and puts them all back.
    #[test]
    fn preset_round_trip() {
        let adj = ImageAdjust { brightness: -5.0, contrast: 5.0, gamma: 0.7, sharpen_radius: 4, sharpen_amount: 250.0, denoise: 0 };
        let mut cs = CutSetting::default();
        cs.image_mode = ImageMode::Stucki;
        cs.negative = true;
        cs.interval = 0.08;
        let p = ImagePreset::from("Prova", &adj, &cs);
        let text = serde_json::to_string(&vec![p.clone()]).unwrap();
        let back: Vec<ImagePreset> = serde_json::from_str(&text).unwrap();
        let (mut a2, mut c2) = (ImageAdjust::default(), CutSetting::default());
        back[0].apply(&mut a2, &mut c2);
        assert_eq!(a2, adj);
        assert_eq!((c2.image_mode, c2.negative, c2.interval), (ImageMode::Stucki, true, 0.08));
        assert_eq!(builtin_presets().len(), 2);
    }

    /// The final picture follows Modalità Immagine: each mode gives different cells (the person
    /// saw the right picture stay the same while changing it).
    #[test]
    fn final_picture_follows_the_image_mode() {
        // a grey ramp, 64 x 8 pixels, 6.4 x 0.8 mm at 0.1 mm
        let gray: Vec<u8> = (0..8).flat_map(|_| (0..64).map(|x| (x * 4) as u8)).collect();
        let s = Shape::new(1, Geometry::Image { w: 6.4, h: 0.8, px_w: 64, px_h: 8, gray }, 0, 0.0, 0.0);
        let out = |mode: ImageMode| {
            let mut cs = CutSetting::default();
            cs.image_mode = mode;
            cs.interval = 0.1;
            processed_bitmap(&s, &cs, PREVIEW_CELLS).unwrap().2
        };
        let modes = [ImageMode::Threshold, ImageMode::Ordered, ImageMode::Dithered, ImageMode::Grayscale, ImageMode::Newsprint];
        let pics: Vec<Vec<u8>> = modes.iter().map(|m| out(*m)).collect();
        for i in 0..pics.len() {
            for j in i + 1..pics.len() {
                assert_ne!(pics[i], pics[j], "{:?} and {:?} look the same", modes[i], modes[j]);
            }
        }
    }
}
