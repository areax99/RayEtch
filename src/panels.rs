//! Menus, toolbars, docks and dialogs (Italian labels, like the original's Italian UI).

use crate::i18n::{tr, trf};
use crate::app::{RayEtch, RightTab, Tool};
use crate::canvas::layer_color;
use crate::gcode::StartFrom;
use crate::model::*;
use crate::theme::{self, ACCENT};
use eframe::egui::{self, Color32, Pos2, Rect, Sense, Stroke, StrokeKind, pos2, vec2};

/// "Unità di controllo" of the laser in use (device settings): speeds shown in mm/s instead of
/// mm/min. Set by the app each frame; speeds are always kept in mm/min inside.
pub static SPEED_MM_S: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

fn speed_mm_s() -> bool {
    SPEED_MM_S.load(std::sync::atomic::Ordering::Relaxed)
}

/// "Velocità (mm/min)" or "Velocità (mm/s)", as the laser's control units say.
pub fn speed_label() -> &'static str {
    if speed_mm_s() { tr("Velocità (mm/s)") } else { tr("Velocità (mm/min)") }
}

/// A speed with its unit, in the laser's control units ("600 mm/min" or "10 mm/s").
pub fn speed_text(v: f64) -> String {
    if speed_mm_s() { format!("{:.0} mm/s", v / 60.0) } else { format!("{:.0} mm/min", v) }
}

/// A speed shown in the laser's control units; `v` stays in mm/min.
pub fn speed_value(v: f64) -> f64 {
    if speed_mm_s() { v / 60.0 } else { v }
}

/// An editable speed in the laser's control units; `v` stays in mm/min.
pub fn speed_field(ui: &mut egui::Ui, v: &mut f64, decimals: usize, width: Option<f32>) -> egui::Response {
    let k = if speed_mm_s() { 60.0 } else { 1.0 };
    let mut shown = *v / k;
    let dv = crate::i18n::dv(&mut shown).speed(10.0 / k).range(0.1 / k..=60000.0 / k).min_decimals(decimals).max_decimals(decimals.max(2));
    let r = match width {
        Some(w) => ui.add_sized(vec2(w, 20.0), dv),
        None => ui.add(dv),
    };
    if r.changed() {
        *v = shown * k;
    }
    r
}

pub fn mode_it(m: CutMode) -> &'static str {
    match m {
        CutMode::Line => tr("Linea"),
        CutMode::Fill => tr("Riempimento"),
        CutMode::OffsetFill => tr("Riempimento offset"),
        CutMode::Image => tr("Immagine"),
    }
}

/// The cut-mode list, holding only the modes the layer may use (the person's request).
/// A picture layer has no list at all: it just reads "Immagine". A vector layer's list has
/// Line, Fill and Offset Fill, without Image. Pictures and vectors together keep their mode.
fn mode_combo(ui: &mut egui::Ui, id: &str, cs: &mut CutSetting, art: LayerArt, width: Option<f32>) -> bool {
    let allowed: Vec<CutMode> = [CutMode::Line, CutMode::Fill, CutMode::OffsetFill, CutMode::Image]
        .into_iter()
        .filter(|&m| art.allows(m))
        .collect();
    if allowed.len() <= 1 {
        // nothing to choose: show the mode as plain text, in the combo's place
        let w = width.unwrap_or(ui.spacing().combo_width);
        let hint = if art == LayerArt::Image {
            tr("Un'immagine resta in modalità Immagine")
        } else {
            tr("Immagini e forme vettoriali insieme: la modalità resta com'è")
        };
        ui.add_sized(vec2(w, ui.spacing().interact_size.y), egui::Label::new(mode_it(cs.mode)).selectable(false))
            .on_hover_text(hint);
        return false;
    }
    let mut changed = false;
    let mut combo = egui::ComboBox::from_id_salt(id).selected_text(mode_it(cs.mode));
    if let Some(w) = width {
        combo = combo.width(w);
    }
    combo.show_ui(ui, |ui| {
        for m in allowed {
            changed |= ui.selectable_value(&mut cs.mode, m, mode_it(m)).changed();
        }
    });
    changed
}

pub(crate) fn image_mode_it(m: ImageMode) -> &'static str {
    match m {
        ImageMode::Threshold => tr("Soglia"),
        ImageMode::Ordered => tr("Ordinato"),
        ImageMode::Atkinson => tr("Atkinson"),
        ImageMode::Dithered => tr("Dithering"),
        ImageMode::Stucki => tr("Stucki"),
        ImageMode::Jarvis => tr("Jarvis"),
        ImageMode::Newsprint => tr("Carta di giornale"),
        ImageMode::Halftone => tr("Mezzitoni"),
        ImageMode::Sketch => tr("Schizzo"),
        ImageMode::Grayscale => tr("Scala di grigi"),
        ImageMode::Dot => tr("Modalità punto"),
        ImageMode::Slice3D => tr("Spaccato 3D"),
    }
}

fn image_mode_blurb(m: ImageMode) -> &'static str {
    match m {
        ImageMode::Threshold => tr("Soglia: ogni punto è acceso o spento. Adatto a loghi e disegni già in bianco e nero."),
        ImageMode::Ordered => tr("Ordinato: motivo a matrice regolare. Veloce, con un reticolo visibile, adatto a immagini semplici."),
        ImageMode::Atkinson => tr("Atkinson: diffonde solo parte dell'errore. Conserva i chiari e gli scuri, utile per immagini contrastate."),
        ImageMode::Dithered => tr("Dithering: Floyd-Steinberg. Un buon equilibrio tra velocità e dettaglio per la maggior parte delle immagini."),
        ImageMode::Stucki => tr("Stucki: Dithering di alta qualità. Leggermente più veloce di Jarvis, un'ottima scelta per ombreggiature uniformi o immagini fotografiche."),
        ImageMode::Jarvis => tr("Jarvis: la diffusione più morbida. Più lenta di Stucki, ottima per fotografie con molti toni vicini."),
        ImageMode::Newsprint => tr("Carta di giornale: punti raggruppati come la stampa dei quotidiani. Dà alle foto un aspetto stampato."),
        ImageMode::Halftone => tr("Mezzitoni: punti di dimensione variabile, ruotati dell'angolo di mezzitoni. La dimensione delle celle segue le celle per pollice."),
        ImageMode::Sketch => tr("Schizzo: tiene i contorni e lascia il resto vuoto, come un disegno a matita."),
        ImageMode::Grayscale => tr("Scala di grigi: la potenza segue la luminosità, senza puntini. Serve un controller che regoli la potenza lungo la linea."),
        ImageMode::Dot => tr("Modalità punto: si ferma su ogni punto e accende il laser a potenza costante, per un tempo che segue i grigi. Simile alla scala di grigi, più lento, ma con risultati eccellenti."),
        ImageMode::Slice3D => tr("Spaccato 3D: per incisioni profonde da un'immagine in rilievo 3D in scala di grigi. Ogni passaggio incide una fetta: più scuro è il grigio, più passaggi lo incidono. Con 256 passaggi ogni livello di grigio ha il suo; con meno i livelli si raggruppano, con di più si ripetono per scavare più a fondo."),
    }
}

fn start_it(s: StartFrom) -> &'static str {
    match s {
        StartFrom::AbsoluteCoords => tr("Coordinate assolute"),
        StartFrom::UserOrigin => tr("Origine utente"),
        StartFrom::CurrentPosition => tr("Posizione corrente"),
    }
}

/// The drawing tools, in the order of the toolbar on the left (the shapes are its Rettangolo
/// button's menu). The Strumenti menus list exactly these, with the same names.
pub const TOOLBAR_TOOLS: [Tool; 16] = [
    Tool::Select,
    Tool::Line,
    Tool::Rect,
    Tool::Ellipse,
    Tool::Triangle,
    Tool::Pentagon,
    Tool::Polygon,
    Tool::Octagon,
    Tool::Star,
    Tool::DualStar,
    Tool::Trim,
    Tool::Text,
    Tool::Barcode,
    Tool::Measure,
    Tool::PositionLaser,
    Tool::Tabs,
];

/// Menu id for a tool ("tool_<index in TOOLBAR_TOOLS>").
pub fn tool_menu_id(t: Tool) -> String {
    format!("tool_{}", TOOLBAR_TOOLS.iter().position(|x| *x == t).unwrap_or(0))
}

/// One menu row: an action id and its label, or a separator (None).
pub type MenuRow = Option<(String, &'static str)>;

/// The toolbar's tools, then its edit buttons (the Strumenti menu before it followed the
/// original's, picture 28; kept for tests and tools).
#[allow(dead_code)]
pub fn tools_menu_rows() -> Vec<MenuRow> {
    let mut v: Vec<MenuRow> = TOOLBAR_TOOLS.iter().map(|t| Some((tool_menu_id(*t), tool_it(*t)))).collect();
    v.push(None);
    for (id, l) in [
        ("offset", tr("Offset…")),
        ("combine_assist", tr("Assistente combinazione…")),
        ("mirror_h", tr("Specchia orizzontalmente")),
        ("mirror_v", tr("Specchia verticalmente")),
        ("rot_cw", tr("Ruota 90° in senso orario")),
    ] {
        v.push(Some((id.into(), l)));
    }
    v.push(None);
    for (id, l) in [("align_0", tr("Allinea a sinistra")), ("align_1", tr("Allinea a destra")), ("align_2", tr("Allinea in alto")), ("align_3", tr("Allinea in basso"))] {
        v.push(Some((id.into(), l)));
    }
    v
}

/// The File menu's rows in the window's own menu bar (Windows, Linux).
fn file_rows(app: &mut RayEtch, ui: &mut egui::Ui, rows: Vec<crate::filemenu::FileRow>) {
    use crate::filemenu::FileRow;
    let ctx = ui.ctx().clone();
    for row in rows {
        match row {
            FileRow::Sep => {
                ui.separator();
            }
            FileRow::Item(id, label, keys, on) => {
                if ui.add_enabled(on && app.can(&id), egui::Button::new(label).shortcut_text(keys)).clicked() {
                    ui.close();
                    crate::sysmenu::run(app, &ctx, &id);
                }
            }
            FileRow::Sub(title, items) => {
                ui.menu_button(title, |ui| file_rows(app, ui, items));
            }
        }
    }
}

/// One row of the Modifica menu.
pub enum EditRow {
    Sep,
    /// action id, label, key shown beside it
    Item(&'static str, &'static str, &'static str),
    Sub(&'static str, Vec<(&'static str, &'static str)>),
}

/// The Modifica menu, in the original's order and words (reference picture 25). The same rows
/// in the window's menu and the macOS menu bar.
pub fn edit_menu_rows() -> Vec<EditRow> {
    use EditRow::*;
    let cmd = if cfg!(target_os = "macos") { "⌘" } else { "Ctrl+" };
    let shift_cmd = if cfg!(target_os = "macos") { "⇧⌘" } else { "Ctrl+Maiusc+" };
    let alt = if cfg!(target_os = "macos") { "⌥" } else { "Alt+" };
    let alt_shift = if cfg!(target_os = "macos") { "⌥⇧" } else { "Alt+Maiusc+" };
    let k = |a: &str, b: &str| -> &'static str { Box::leak(format!("{a}{b}").into_boxed_str()) };
    vec![
        Item("undo", tr("Annulla"), k(cmd, "Z")),
        Item("redo", tr("Ripristina"), k(shift_cmd, "Z")),
        Item("undo_history", tr("Annulla cronologia"), ""),
        Sep,
        Item("select_all", tr("Seleziona tutto"), k(cmd, "A")),
        Item("invert_selection", tr("Inverti selezione"), k(shift_cmd, "I")),
        Item("cut", tr("Taglia"), k(cmd, "X")),
        Item("copy", tr("Copia"), k(cmd, "C")),
        Item("duplicate", tr("Duplica"), k(cmd, "D")),
        Item("paste", tr("Incolla"), k(cmd, "V")),
        Item("paste_in_place", tr("Incolla in posizione"), k(alt, "V")),
        Item("delete", tr("Elimina"), if cfg!(target_os = "macos") { "⌫" } else { "Canc" }),
        Sep,
        Item("convert_path", tr("Converti in percorso"), k(shift_cmd, "C")),
        Item("convert_bitmap", tr("Converti in bitmap"), k(shift_cmd, "B")),
        Item("cut_path", tr("Genera percorso da taglio"), ""),
        Item("close_path", tr("Chiudi tracciato"), ""),
        Item("close_tolerance", tr("Chiudi i percorsi selezionati con tolleranza"), ""),
        Item("auto_join", tr("Unisci automaticamente le forme selezionate"), k(alt, "J")),
        Item("optimize", tr("Ottimizza le forme selezionate"), k(alt_shift, "O")),
        Item("delete_dups", tr("Elimina duplicati"), k(alt, "D")),
        Item("reverse", tr("Inverti direzione forma"), ""),
        Sep,
        Item("select_open", tr("Seleziona forme aperte"), ""),
        Item("select_open_fill", tr("Seleziona le forme aperte impostate per il riempimento"), ""),
        Item("select_layer", tr("Seleziona tutte le forme nel livello corrente"), ""),
        Item("flash_layer", tr("Mostra forme nel livello corrente"), ""),
        Item("select_contained", tr("Seleziona le forme contenute"), ""),
        Item("select_smaller", tr("Seleziona forme più piccole di quelle selezionate"), ""),
        Item("select_circles", tr("Seleziona cerchi"), ""),
        Sep,
        Sub(
            tr("Opzioni immagine"),
            vec![
                ("img_trace", tr("Traccia immagine")),
                ("img_adjust", tr("Regola immagine")),
                ("img_replace", tr("Sostituisci immagine")),
                ("img_mask", tr("Applica maschera all'immagine")),
                ("img_save", tr("Salva bitmap elaborata")),
            ],
        ),
        Sep,
        Item("settings", tr("Impostazioni"), if cfg!(target_os = "macos") { "⌘," } else { "" }),
    ]
    .into_iter()
    .map(|r| match r {
        // the person's keys (Modifica tasti di scelta rapida)
        Item(id, label, keys) => Item(id, label, crate::hotkeys::label(id, keys)),
        r => r,
    })
    .collect()
}

/// "Annulla <ultima azione>" as the original shows it; RayEtch names steps by count.
pub fn undo_label(app: &RayEtch) -> String {
    if app.undo.is_empty() { tr("Annulla").to_string() } else { trf("Annulla ({} passi)", &[&app.undo.len()]) }
}

/// "Annulla cronologia" (UndoHistoryDialog, on_actionUndo_History_triggered 0x10068e274): the
/// steps that can be undone, newest first; picking one goes back to it.
fn undo_history_window(app: &mut RayEtch, ctx: &egui::Context) {
    if !app.show_undo_history {
        return;
    }
    let mut open = true;
    let mut back: Option<usize> = None;
    let mut fwd: Option<usize> = None;
    theme::centered(ctx, "undo_history", egui::Window::new(tr("Annulla cronologia")).open(&mut open).resizable(false).collapsible(false)).show(ctx, |ui| {
        ui.set_min_width(320.0);
        egui::ScrollArea::vertical().max_height(380.0).show(ui, |ui| {
            for i in 0..app.redo.len() {
                let steps = app.redo.len() - i;
                if ui.selectable_label(false, egui::RichText::new(trf("Passo successivo +{}", &[&steps])).color(crate::theme::p().text_dim)).clicked() {
                    fwd = Some(steps);
                }
            }
            let _ = ui.selectable_label(true, egui::RichText::new(trf("Stato attuale · {} forme", &[&app.doc.shapes.len()])).strong());
            for k in 1..=app.undo.len() {
                let d = &app.undo[app.undo.len() - k];
                if ui.selectable_label(false, trf("Indietro di {} · {} forme", &[&k, &d.shapes.len()])).clicked() {
                    back = Some(k);
                }
            }
        });
        ui.add_space(6.0);
        if ui.add_enabled(!app.undo.is_empty() || !app.redo.is_empty(), egui::Button::new(tr("Svuota cronologia"))).clicked() {
            app.undo.clear();
            app.redo.clear();
        }
    });
    for _ in 0..back.unwrap_or(0) {
        app.do_undo();
    }
    for _ in 0..fwd.unwrap_or(0) {
        app.do_redo();
    }
    if !open {
        app.show_undo_history = false;
    }
}

/// Strumenti laser before the menu followed the original's (picture 32; lasertools.rs).
#[allow(dead_code)]
pub fn laser_menu_rows() -> Vec<MenuRow> {
    let r = |id: &str, l: &'static str| Some((id.to_string(), l));
    vec![
        r(&tool_menu_id(Tool::PositionLaser), tool_it(Tool::PositionLaser)),
        None,
        r("preview", tr("Anteprima")),
        r("frame", tr("Inquadra")),
        r("frame_outline", tr("Inquadra forme")),
        None,
        r("interval_test", tr("Test intervallo")),
        r("material_test", tr("Test materiale")),
        None,
        r("devices", tr("Periferiche…")),
        r("device", tr("Impostazioni dispositivo…")),
        None,
        r("home", tr("Home ($H)")),
        r("unlock", tr("Sblocca ($X)")),
        None,
        r("fire_on", tr("Fuoco acceso")),
        r("fire_off", tr("Fuoco spento")),
    ]
}

/// Draw a top-toolbar or left-tool button greyed out and unclickable when its action can't run now
/// (same rule as the menus: MainWindow::UpdateActionsStatus 0x100c39980 disables the shared QAction).
fn gated(app: &RayEtch, ui: &mut egui::Ui, id: &str, f: impl FnOnce(&mut egui::Ui) -> bool) -> bool {
    let on = app.can(id);
    ui.add_enabled_ui(on, |ui| {
        if !on {
            ui.multiply_opacity(DISABLED_OPACITY);
        }
        f(ui)
    })
    .inner
        && on
}

/// Laser-panel buttons stay clickable (the person's choice): the action itself says what's missing.
fn always(_app: &RayEtch, ui: &mut egui::Ui, _id: &str, f: impl FnOnce(&mut egui::Ui) -> bool) -> bool {
    f(ui)
}

/// How visible an unavailable button stays (RayEtch's choice; the original greys its Qt icons).
const DISABLED_OPACITY: f32 = 0.3;

/// Draw menu rows inside the window's menu; a click runs the same action as the menu bar.
#[allow(dead_code)]
fn menu_rows(app: &mut RayEtch, ui: &mut egui::Ui, rows: Vec<MenuRow>) {
    for row in rows {
        match row {
            None => {
                ui.separator();
            }
            Some((id, label)) => {
                let selected = id.strip_prefix("tool_").and_then(|n| n.parse::<usize>().ok()).map(|n| TOOLBAR_TOOLS[n] == app.tool);
                let enabled = app.can(&id);
                let clicked = match selected {
                    Some(s) => ui.add_enabled(enabled, egui::Button::selectable(s, label)).clicked(),
                    None => ui.add_enabled(enabled, egui::Button::new(label)).clicked(),
                };
                if clicked {
                    let ctx = ui.ctx().clone();
                    crate::sysmenu::run(app, &ctx, &id);
                    ui.close();
                }
            }
        }
    }
}

pub fn tool_it(t: Tool) -> &'static str {
    match t {
        Tool::Select => tr("Seleziona"),
        Tool::Line => tr("Disegna linee"),
        Tool::Rect => tr("Rettangolo"),
        Tool::Ellipse => tr("Ellisse"),
        Tool::Polygon => tr("Poligono"),
        Tool::Triangle => tr("Triangolo"),
        Tool::Pentagon => tr("Pentagono"),
        Tool::Octagon => tr("Ottagono"),
        Tool::Star => tr("Stella"),
        Tool::DualStar => tr("Stella doppia"),
        Tool::Text => tr("Testo"),
        Tool::Barcode => tr("Crea codice a barre"),
        Tool::Trim => tr("Regola forme"),
        Tool::Nodes => tr("Modifica nodi"),
        Tool::Warp => tr("Selezione distorsione"),
        Tool::Tangent => tr("Genera cerchio tangente"),
        Tool::TwoPoint => tr("Rotazione / scala a due punti"),
        Tool::Measure => tr("Misura"),
        Tool::PositionLaser => tr("Posiziona laser"),
        Tool::Tabs => tr("Linguette"),
        Tool::StartPoint => tr("Imposta il punto iniziale della forma"),
        Tool::Fillet => tr("Arrotonda angoli"),
    }
}

fn top_frame() -> egui::Frame {
    theme::bar_frame(crate::theme::p().bg)
}

// ---------------------------------------------------------------- menu

pub fn menu_bar(app: &mut RayEtch, ui: &mut egui::Ui) {
    egui::Panel::top("menu").frame(theme::bar_frame(crate::theme::p().field).inner_margin(egui::Margin::symmetric(8, 3))).show(ui, |ui| {
        egui::MenuBar::new().ui(ui, |ui| {
            // The app menu on Linux and Windows: what the running original shows in its app menu
            // (About, Quit; Settings is under Modifica: MECHANICS.md round 65).
            ui.menu_button(egui::RichText::new("RayEtch").color(ACCENT).strong().size(14.0), |ui| {
                let ctx = ui.ctx().clone();
                for row in [
                    Some(("about", tr("Informazioni su RayEtch"))),
                    None,
                    Some(("quit", tr("Esci da RayEtch"))),
                ] {
                    match row {
                        None => {
                            ui.separator();
                        }
                        Some((id, label)) => {
                            if ui.button(label).clicked() {
                                ui.close();
                                crate::sysmenu::run(app, &ctx, id);
                            }
                        }
                    }
                }
            });
            ui.add_space(8.0);
            ui.menu_button(tr("File"), |ui| {
                let image = app.doc.shapes.iter().any(|s| app.selection.contains(&s.id) && matches!(s.geom, crate::model::Geometry::Image { .. }));
                let rows = crate::filemenu::rows(image, !app.doc.shapes.is_empty());
                file_rows(app, ui, rows);
            });
            ui.menu_button(tr("Modifica"), |ui| {
                let ctx = ui.ctx().clone();
                for row in edit_menu_rows() {
                    match row {
                        EditRow::Sep => {
                            ui.separator();
                        }
                        EditRow::Item(id, label, keys) => {
                            let label = if id == "undo" { undo_label(app) } else { label.to_string() };
                            if ui.add_enabled(app.can(id), egui::Button::new(label).shortcut_text(keys)).clicked() {
                                ui.close();
                                crate::sysmenu::run(app, &ctx, id);
                            }
                        }
                        EditRow::Sub(title, items) => {
                            ui.menu_button(title, |ui| {
                                for (id, label) in items {
                                    if ui.add_enabled(app.can(id), egui::Button::new(label)).clicked() {
                                        ui.close();
                                        crate::sysmenu::run(app, &ctx, id);
                                    }
                                }
                            });
                        }
                    }
                }
            });
            ui.menu_button(tr("Strumenti"), |ui| {
                let image = app.doc.shapes.iter().any(|s| app.selection.contains(&s.id) && matches!(s.geom, crate::model::Geometry::Image { .. }));
                let rows = crate::toolsmenu::rows(app.tool, !app.selection.is_empty(), image);
                file_rows(app, ui, rows);
            });
            ui.menu_button(tr("Organizza"), |ui| {
                let rows = crate::organize::rows(!app.selection.is_empty(), app.connected.is_some());
                file_rows(app, ui, rows);
            });
            ui.menu_button(tr("Strumenti laser"), |ui| {
                let rows = crate::lasertools::rows(&|id| app.can(id));
                file_rows(app, ui, rows);
            });
            ui.menu_button(tr("Strumenti Web"), |ui| file_rows(app, ui, crate::webtools::rows()));
            ui.menu_button(tr("Finestra"), |ui| {
                let rows = crate::windowmenu::rows(app);
                // a long menu: it scrolls when the window is shorter than it
                let max_h = (ui.ctx().content_rect().height() - 60.0).max(200.0);
                egui::ScrollArea::vertical().id_salt("window_menu").max_height(max_h).min_scrolled_height(max_h).show(ui, |ui| file_rows(app, ui, rows));
            });
            ui.menu_button(tr("Guida"), |ui| {
                if ui.button(tr("Aggiornamenti…")).clicked() {
                    let ctx = ui.ctx().clone();
                    crate::sysmenu::run(app, &ctx, "updates");
                }
                ui.separator();
                for (id, label) in [("report_bug", tr("Segnala un problema…")), ("github", tr("RayEtch su GitHub"))] {
                    if ui.button(label).clicked() {
                        ui.close();
                        let ctx = ui.ctx().clone();
                        crate::sysmenu::run(app, &ctx, id);
                    }
                }
            });
            // no system title bar on Linux and Windows: the window buttons live here, and the
            // empty part of the bar moves the window
            if !crate::system_frame() {
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    window_buttons(ui);
                    window_drag_area(ui);
                });
            }
        });
    });
}

/// The empty rest of a bar: drag it to move the window, double-click it to maximise or restore.
pub fn window_drag_area(ui: &mut egui::Ui) {
    if crate::system_frame() {
        return;
    }
    let size = vec2(ui.available_width().max(0.0), ui.available_height().max(20.0));
    let (_, resp) = ui.allocate_exact_size(size, Sense::click_and_drag());
    if resp.drag_started_by(egui::PointerButton::Primary) {
        ui.ctx().send_viewport_cmd(egui::ViewportCommand::StartDrag);
    }
    if resp.double_clicked() {
        let maximized = ui.ctx().input(|i| i.viewport().maximized.unwrap_or(false));
        ui.ctx().send_viewport_cmd(egui::ViewportCommand::Maximized(!maximized));
    }
}

/// Close, maximise and minimise, drawn by RayEtch (laid out right to left).
fn window_buttons(ui: &mut egui::Ui) {
    let ctx = ui.ctx().clone();
    let ink = crate::theme::p().ink;
    let button = |ui: &mut egui::Ui, hover: Color32, tip: &str| {
        let (rect, resp) = ui.allocate_exact_size(vec2(34.0, 24.0), Sense::click());
        if resp.hovered() {
            ui.painter().rect_filled(rect, 3.0, hover);
        }
        (rect.center(), resp.on_hover_text(tip))
    };
    let st = Stroke::new(1.3, ink);
    let (c, r) = button(ui, Color32::from_rgb(196, 43, 28), tr("Chiudi"));
    ui.painter().line_segment([c + vec2(-5.0, -5.0), c + vec2(5.0, 5.0)], st);
    ui.painter().line_segment([c + vec2(-5.0, 5.0), c + vec2(5.0, -5.0)], st);
    if r.clicked() {
        ctx.send_viewport_cmd(egui::ViewportCommand::Close);
    }
    let maximized = ctx.input(|i| i.viewport().maximized.unwrap_or(false));
    let (c, r) = button(ui, crate::theme::p().btn_hover, if maximized { tr("Ripristina") } else { tr("Ingrandisci finestra") });
    ui.painter().rect_stroke(Rect::from_center_size(c, vec2(10.0, 10.0)), 0.0, st, StrokeKind::Middle);
    if r.clicked() {
        ctx.send_viewport_cmd(egui::ViewportCommand::Maximized(!maximized));
    }
    let (c, r) = button(ui, crate::theme::p().btn_hover, tr("Riduci a icona"));
    ui.painter().line_segment([c + vec2(-5.0, 0.0), c + vec2(5.0, 0.0)], st);
    if r.clicked() {
        ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(true));
    }
}

/// Width of the edge band that resizes a frameless window (estimated, MECHANICS.md round 59).
pub(crate) const RESIZE_BAND_PX: f32 = 5.0;

/// Without a system frame (Linux, Windows) the window is resized from a thin band along its edges.
pub fn window_resize_edges(ctx: &egui::Context) {
    if cfg!(target_os = "macos") || ctx.input(|i| i.viewport().maximized.unwrap_or(false)) {
        return;
    }
    const BAND: f32 = RESIZE_BAND_PX;
    let screen = ctx.content_rect();
    let Some(p) = ctx.input(|i| i.pointer.hover_pos()) else { return };
    let (l, r) = (p.x - screen.left() < BAND, screen.right() - p.x < BAND);
    let (t, b) = (p.y - screen.top() < BAND, screen.bottom() - p.y < BAND);
    use egui::viewport::ResizeDirection as D;
    let dir = match (l, r, t, b) {
        (true, _, true, _) => D::NorthWest,
        (_, true, true, _) => D::NorthEast,
        (true, _, _, true) => D::SouthWest,
        (_, true, _, true) => D::SouthEast,
        (true, ..) => D::West,
        (_, true, ..) => D::East,
        (_, _, true, _) => D::North,
        (_, _, _, true) => D::South,
        _ => return,
    };
    let icon = match dir {
        D::North | D::South => egui::CursorIcon::ResizeVertical,
        D::East | D::West => egui::CursorIcon::ResizeHorizontal,
        D::NorthWest | D::SouthEast => egui::CursorIcon::ResizeNwSe,
        D::NorthEast | D::SouthWest => egui::CursorIcon::ResizeNeSw,
    };
    ctx.set_cursor_icon(icon);
    if ctx.input(|i| i.pointer.primary_pressed()) {
        ctx.send_viewport_cmd(egui::ViewportCommand::BeginResize(dir));
    }
}

// ---------------------------------------------------------------- main toolbar

#[derive(Clone, Copy)]
pub(crate) enum TbIcon {
    New,
    Open,
    Save,
    Import,
    Export,
    Undo,
    Redo,
    Cut,
    Copy,
    Paste,
    Delete,
    Fit,
    ZoomIn,
    ZoomOut,
    ZoomSel,
    Preview,
    Device,
    Center,
}

const TB_ICON_STROKE: f32 = 1.4;
/// Icon scale for each "Dimensione icone" step: Piccola, Normale (the original size), Grande, Più grande, Enorme.
const TB_ICON_SCALES: [f32; 5] = [0.85, 1.0, 1.2, 1.4, 1.6];

/// White outline icons drawn with thin strokes and filled folded corners.
fn tb(ui: &mut egui::Ui, icon: TbIcon, tip: &str) -> bool {
    // "Dimensione icone nella barra degli strumenti" (Impostazioni > Schermo): the whole icon,
    // its button and its line width grow together
    let k = TB_ICON_SCALES[crate::prefs::with(|p| p.toolbar_icon_size as usize).min(TB_ICON_SCALES.len() - 1)];
    let (rect, resp) = ui.allocate_exact_size(vec2(30.0, 28.0) * k, Sense::click());
    let p = ui.painter();
    if resp.hovered() {
        p.rect_filled(rect, 4.0, crate::theme::p().btn_hover);
    }
    let fg = if resp.is_pointer_button_down_on() { crate::theme::p().text_dim } else { crate::theme::p().ink };
    paint_tb(p, rect.center(), k, icon, fg);
    resp.on_hover_text(tip).clicked()
}

/// Draw a toolbar icon centred on `c`, `k` times its toolbar size (the toolbar, and the canvas's
/// right-click menu).
pub(crate) fn paint_tb(p: &egui::Painter, c: Pos2, k: f32, icon: TbIcon, fg: Color32) {
    let st = Stroke::new(TB_ICON_STROKE * k, fg);
    let q = |x: f32, y: f32| pos2(c.x + x * k, c.y + y * k);
    let path = |pts: &[[f32; 2]], closed: bool| {
        let v: Vec<Pos2> = pts.iter().map(|a| q(a[0], a[1])).collect();
        if closed {
            p.add(egui::Shape::closed_line(v, st));
        } else {
            p.add(egui::Shape::line(v, st));
        }
    };
    let seg = |a: [f32; 2], b: [f32; 2]| {
        p.line_segment([q(a[0], a[1]), q(b[0], b[1])], st);
    };
    let arc = |cx: f32, cy: f32, r: f32, a0: f32, a1: f32| -> Vec<Pos2> {
        (0..=16).map(|i| {
            let a = a0 + (a1 - a0) * i as f32 / 16.0;
            q(cx + r * a.cos(), cy + r * a.sin())
        }).collect()
    };
    let rrect = |x0: f32, y0: f32, x1: f32, y1: f32| {
        p.rect_stroke(Rect::from_min_max(q(x0, y0), q(x1, y1)), 2.0, st, StrokeKind::Middle);
    };
    // a page with a filled folded corner, like the attached style
    let doc = |dx: f32, dy: f32, w: f32, h: f32| {
        let f = 4.0;
        path(&[[dx, dy], [dx + w - f, dy], [dx + w, dy + f], [dx + w, dy + h], [dx, dy + h]], true);
        p.add(egui::Shape::convex_polygon(vec![q(dx + w - f, dy), q(dx + w, dy + f), q(dx + w - f, dy + f)], fg, Stroke::NONE));
    };
    let arrow_head = |tip: [f32; 2], dir: [f32; 2]| {
        let (dx, dy) = (dir[0], dir[1]);
        let (nx, ny) = (-dy, dx);
        p.add(egui::Shape::convex_polygon(
            vec![q(tip[0], tip[1]), q(tip[0] - dx * 4.5 + nx * 3.5, tip[1] - dy * 4.5 + ny * 3.5), q(tip[0] - dx * 4.5 - nx * 3.5, tip[1] - dy * 4.5 - ny * 3.5)],
            fg,
            Stroke::NONE,
        ));
    };
    use std::f32::consts::PI;
    match icon {
        TbIcon::New => {
            doc(-7.0, -9.0, 14.0, 18.0);
        }
        TbIcon::Open => {
            path(&[[-9.0, 7.0], [-9.0, -7.0], [-4.0, -7.0], [-2.0, -5.0], [7.0, -5.0], [7.0, -2.0]], false);
            path(&[[-9.0, 7.0], [-6.0, -2.0], [10.0, -2.0], [7.0, 7.0]], true);
        }
        TbIcon::Save => {
            path(&[[-8.0, -8.0], [5.0, -8.0], [8.0, -5.0], [8.0, 8.0], [-8.0, 8.0]], true);
            rrect(-4.5, -8.0, 3.5, -3.0);
            rrect(-4.5, 2.0, 4.5, 8.0);
        }
        TbIcon::Import => {
            path(&[[-9.0, 2.0], [-9.0, 8.0], [9.0, 8.0], [9.0, 2.0]], false);
            seg([0.0, -9.0], [0.0, 1.0]);
            arrow_head([0.0, 4.5], [0.0, 1.0]);
        }
        TbIcon::Export => {
            path(&[[-9.0, 2.0], [-9.0, 8.0], [9.0, 8.0], [9.0, 2.0]], false);
            seg([0.0, 4.0], [0.0, -5.0]);
            arrow_head([0.0, -9.0], [0.0, -1.0]);
        }
        TbIcon::Undo | TbIcon::Redo => {
            let m = if matches!(icon, TbIcon::Undo) { 1.0 } else { -1.0 };
            let pts: Vec<Pos2> = arc(0.0, 2.0, 7.0, PI, PI * 2.2).into_iter().map(|v| pos2(c.x + (v.x - c.x) * m, v.y)).collect();
            p.add(egui::Shape::line(pts, st));
            arrow_head([-7.0 * m, 6.0], [0.0, 1.0]);
        }
        TbIcon::Cut => {
            p.circle_stroke(q(-4.5, 6.0), 3.0 * k, st);
            p.circle_stroke(q(4.5, 6.0), 3.0 * k, st);
            seg([-2.8, 3.5], [5.0, -9.0]);
            seg([2.8, 3.5], [-5.0, -9.0]);
        }
        TbIcon::Copy => {
            path(&[[-3.0, 9.0], [-9.0, 9.0], [-9.0, -5.0]], false);
            doc(-4.0, -9.0, 12.0, 14.5);
        }
        TbIcon::Paste => {
            path(&[[-3.5, -7.0], [-8.0, -7.0], [-8.0, 9.0], [8.0, 9.0], [8.0, -7.0], [3.5, -7.0]], false);
            rrect(-3.5, -9.5, 3.5, -5.0);
            seg([-4.0, 0.0], [4.0, 0.0]);
            seg([-4.0, 4.5], [4.0, 4.5]);
        }
        TbIcon::Delete => {
            seg([-9.0, -6.0], [9.0, -6.0]);
            path(&[[-3.0, -6.0], [-3.0, -9.0], [3.0, -9.0], [3.0, -6.0]], false);
            path(&[[-7.0, -6.0], [-6.0, 9.0], [6.0, 9.0], [7.0, -6.0]], false);
            seg([-2.0, -2.0], [-2.0, 5.5]);
            seg([2.0, -2.0], [2.0, 5.5]);
        }
        TbIcon::Fit => {
            for (sx, sy) in [(-1.0f32, -1.0f32), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)] {
                path(&[[sx * 9.0, sy * 3.5], [sx * 9.0, sy * 9.0], [sx * 3.5, sy * 9.0]], false);
            }
            rrect(-4.0, -4.0, 4.0, 4.0);
        }
        TbIcon::ZoomIn | TbIcon::ZoomOut => {
            p.circle_stroke(q(-2.0, -2.0), 6.5 * k, st);
            p.line_segment([q(2.8, 2.8), q(9.0, 9.0)], st);
            seg([-5.0, -2.0], [1.0, -2.0]);
            if matches!(icon, TbIcon::ZoomIn) {
                seg([-2.0, -5.0], [-2.0, 1.0]);
            }
        }
        TbIcon::ZoomSel => {
            // the lens with a selection's dashed box in it
            p.circle_stroke(q(-2.0, -2.0), 6.5 * k, st);
            p.line_segment([q(2.8, 2.8), q(9.0, 9.0)], st);
            let b = [q(-5.0, -5.0), q(1.0, -5.0), q(1.0, 1.0), q(-5.0, 1.0), q(-5.0, -5.0)];
            p.extend(egui::Shape::dashed_line(&b, Stroke::new(1.0 * k, crate::theme::ACCENT), 1.6 * k, 1.4 * k));
        }
        TbIcon::Preview => {
            let top = arc(0.0, 7.0, 13.0, PI * 1.22, PI * 1.78);
            let bot = arc(0.0, -7.0, 13.0, PI * 0.22, PI * 0.78);
            p.add(egui::Shape::line(top, st));
            p.add(egui::Shape::line(bot, st));
            p.circle_filled(c, 3.2 * k, fg);
        }
        TbIcon::Device => {
            p.circle_stroke(c, 3.0 * k, st);
            let ring = arc(0.0, 0.0, 6.5, 0.0, PI * 2.0);
            p.add(egui::Shape::closed_line(ring, st));
            for k in 0..8 {
                let a = k as f32 * PI / 4.0;
                p.line_segment([q(6.5 * a.cos(), 6.5 * a.sin()), q(9.5 * a.cos(), 9.5 * a.sin())], st);
            }
        }
        TbIcon::Center => {
            rrect(-9.0, -9.0, 9.0, 9.0);
            p.circle_stroke(c, 3.5 * k, st);
            seg([0.0, -9.0], [0.0, -5.5]);
            seg([0.0, 9.0], [0.0, 5.5]);
            seg([-9.0, 0.0], [-5.5, 0.0]);
            seg([9.0, 0.0], [5.5, 0.0]);
        }
    }
}

/// Room left for the macOS close/minimise/zoom buttons at the toolbar's left end (estimated).
pub(crate) const MAC_WINDOW_BUTTONS_WIDTH: f32 = 70.0;

pub fn main_toolbar(app: &mut RayEtch, ui: &mut egui::Ui) {
    egui::Panel::top("main_toolbar").frame(top_frame()).show(ui, |ui| {
        ui.horizontal(|ui| {
            // icons and separators a little closer together, so the whole bar fits a 1440-wide
            // window with the "Sposta" button at its end (picture 33)
            ui.spacing_mut().item_spacing.x = 3.0;
            // macOS: the three window buttons sit over this bar's left end (no title bar)
            if cfg!(target_os = "macos") {
                ui.add_space(MAC_WINDOW_BUTTONS_WIDTH);
            }
            let shown = app.prefs.shown.clone();
            if shown.main {
                if tb(ui, TbIcon::New, tr("Nuovo progetto")) {
                    app.new_doc(ui.ctx());
                }
                if tb(ui, TbIcon::Open, tr("Apri progetto")) {
                    app.open_dialog(ui.ctx());
                }
                if tb(ui, TbIcon::Save, tr("Salva")) {
                    app.save(false);
                }
                if tb(ui, TbIcon::Import, tr("Importa SVG o immagine")) {
                    app.import_dialog();
                }
                if gated(app, ui, "export_gcode", |ui| tb(ui, TbIcon::Export, tr("Esporta G-code"))) {
                    app.save_gcode();
                }
                ui.add(egui::Separator::default().spacing(4.0));
                if gated(app, ui, "undo", |ui| tb(ui, TbIcon::Undo, tr("Annulla"))) {
                    app.do_undo();
                }
                if gated(app, ui, "redo", |ui| tb(ui, TbIcon::Redo, tr("Ripeti"))) {
                    app.do_redo();
                }
                ui.add(egui::Separator::default().spacing(4.0));
                if gated(app, ui, "cut", |ui| tb(ui, TbIcon::Cut, tr("Taglia"))) {
                    app.cut();
                }
                if gated(app, ui, "copy", |ui| tb(ui, TbIcon::Copy, tr("Copia"))) {
                    app.copy();
                }
                if gated(app, ui, "paste", |ui| tb(ui, TbIcon::Paste, tr("Incolla"))) {
                    app.paste(5.0);
                }
                if gated(app, ui, "delete", |ui| tb(ui, TbIcon::Delete, tr("Elimina"))) {
                    app.delete_selection();
                }
                ui.add(egui::Separator::default().spacing(4.0));
                if tb(ui, TbIcon::Fit, tr("Adatta alla pagina")) {
                    app.view.fit_pending = true;
                }
                if tb(ui, TbIcon::ZoomIn, tr("Ingrandisci")) {
                    crate::canvas::zoom_relative(app, crate::canvas::ZOOM_IN_FACTOR);
                }
                if tb(ui, TbIcon::ZoomOut, tr("Riduci")) {
                    crate::canvas::zoom_relative(app, crate::canvas::ZOOM_OUT_FACTOR);
                }
                if gated(app, ui, "zoom_sel", |ui| tb(ui, TbIcon::ZoomSel, tr("Zoom sulla selezione (senza selezione: su tutto il disegno)"))) {
                    crate::windowmenu::zoom_to_selection(app);
                }
                ui.add(egui::Separator::default().spacing(4.0));
                if gated(app, ui, "preview", |ui| tb(ui, TbIcon::Preview, tr("Anteprima del lavoro (Alt+P)"))) {
                    app.open_preview();
                }
                if tb(ui, TbIcon::Device, tr("Impostazioni dispositivo")) {
                    app.show_device = true;
                }
                ui.add(egui::Separator::default().spacing(4.0));
            }
            if shown.modifiers {
                if gated(app, ui, "mirror_h", |ui| mirror_icon(ui, false, vec2(30.0, 28.0), tr("Specchia orizzontalmente"))) {
                    app.mirror(true);
                }
                if gated(app, ui, "mirror_v", |ui| mirror_icon(ui, true, vec2(30.0, 28.0), tr("Specchia verticalmente"))) {
                    app.mirror(false);
                }
                if gated(app, ui, "center_page", |ui| tb(ui, TbIcon::Center, tr("Centra nella pagina"))) {
                    app.center_on_page();
                }
                ui.add(egui::Separator::default().spacing(4.0));
            }
            arrange_toolbar(app, ui);
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let (txt, col) = match &app.connected {
                    Some(p) => (format!("● {}  {}", p, app.machine_state), Color32::from_rgb(90, 210, 110)),
                    None => (tr("○ Nessun laser collegato").to_string(), crate::theme::p().text_dim),
                };
                // when the toolbar is full only the status dot stays, the words move to its tooltip
                let room = ui.available_width();
                let full = egui::WidgetText::from(egui::RichText::new(&txt)).into_galley(ui, Some(egui::TextWrapMode::Extend), f32::INFINITY, egui::TextStyle::Body).size().x;
                if room >= full + 8.0 {
                    ui.label(egui::RichText::new(txt).color(col));
                } else {
                    let dot = if app.connected.is_some() { "●" } else { "○" };
                    ui.label(egui::RichText::new(dot).color(col)).on_hover_text(txt);
                }
                // macOS has no title bar to grab: the toolbar's empty part moves the window
                if cfg!(target_os = "macos") {
                    window_drag_area(ui);
                }
            });
        });
    });
}

// ---------------------------------------------------------------- numeric edits

fn anchor_grid(ui: &mut egui::Ui, value: &mut usize, id: &str) -> bool {
    let mut changed = false;
    ui.push_id(id, |ui| {
        const STEP: f32 = 16.0;
        let (rect, resp) = ui.allocate_exact_size(vec2(STEP * 3.0 + 4.0, STEP * 3.0 + 4.0), Sense::click());
        let dot = |i: usize| pos2(rect.min.x + 2.0 + STEP * (0.5 + (i % 3) as f32), rect.min.y + 2.0 + STEP * (0.5 + (i / 3) as f32));
        // the whole cell answers a click, not only the small dot
        let cell_of = |pp: Pos2| -> usize {
            let cx = (((pp.x - rect.min.x - 2.0) / STEP).floor() as i32).clamp(0, 2) as usize;
            let cy = (((pp.y - rect.min.y - 2.0) / STEP).floor() as i32).clamp(0, 2) as usize;
            cy * 3 + cx
        };
        let hover = resp.hover_pos().map(cell_of);
        if resp.clicked() {
            if let Some(pp) = resp.interact_pointer_pos() {
                let i = cell_of(pp);
                if i != *value {
                    *value = i;
                    changed = true;
                }
            }
        }
        let p = ui.painter();
        p.rect_filled(rect, 4.0, crate::theme::p().field);
        for i in 0..9 {
            let c = dot(i);
            if i == *value {
                p.circle_filled(c, 5.0, ACCENT);
            } else if hover == Some(i) {
                p.circle_filled(c, 4.5, Color32::from_rgb(120, 70, 40));
                p.circle_stroke(c, 4.5, Stroke::new(1.0, ACCENT));
            } else {
                p.circle_stroke(c, 4.5, Stroke::new(1.0, crate::theme::p().text_dim));
            }
        }
        if resp.hovered() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        }
        resp.on_hover_text(tr("Punto di riferimento: posizione, dimensioni e rotazione partono da qui"));
    });
    changed
}

/// Height of one row of the numeric bar; every group uses two rows so all labels line up.
const NB_ROW: f32 = 24.0;
const NB_GAP: f32 = 4.0;

fn nb_grid(id: &str) -> egui::Grid {
    egui::Grid::new(id).num_columns(2).spacing(vec2(6.0, NB_GAP)).min_row_height(NB_ROW)
}

fn nb_label(ui: &mut egui::Ui, text: &str) {
    ui.add_sized(vec2(0.0, NB_ROW), egui::Label::new(egui::RichText::new(text).color(crate::theme::p().text_dim)));
}

/// A number box of the bar in a place of fixed size: whatever its value ("0,000 mm",
/// "1234,567 mm"), the box never takes more room, so moving or resizing a shape doesn't shake
/// the bar (the person saw it tremble while PosX / PosY changed).
fn nb_field(ui: &mut egui::Ui, w: f32, dv: egui::DragValue<'_>) -> egui::Response {
    let (rect, _) = ui.allocate_exact_size(vec2(w * NB_FIELD_SCALE, NB_ROW), Sense::hover());
    let mut child = ui.new_child(egui::UiBuilder::new().max_rect(rect).layout(egui::Layout::centered_and_justified(egui::Direction::LeftToRight)));
    child.add(dv)
}

/// The bar's fields are this much narrower than they used to be, and its gaps smaller, so the
/// shape's numbers and the text options fit one bar (the original packs them the same way).
const NB_FIELD_SCALE: f32 = 0.76;
const NB_SPACING: f32 = 5.0;
/// Type size inside the bar (the original's toolbar text is small).
const NB_FONT: f32 = 11.5;

fn compact_bar_style(ui: &mut egui::Ui) {
    let st = ui.style_mut();
    for (ts, f) in st.text_styles.iter_mut() {
        if matches!(ts, egui::TextStyle::Body | egui::TextStyle::Button | egui::TextStyle::Monospace) {
            f.size = NB_FONT;
        }
    }
    st.spacing.button_padding = vec2(4.0, 2.0);
}

pub fn numeric_bar(app: &mut RayEtch, ui: &mut egui::Ui) {
    let frame_nr = ui.ctx().cumulative_frame_nr();
    let shown = app.prefs.shown.clone();
    if !shown.numeric && !shown.text_options {
        app.text_caret = None;
        return;
    }
    let bar_h = NB_ROW * 2.0 + NB_GAP;
    egui::Panel::top("numeric").frame(top_frame().fill(crate::theme::p().panel).inner_margin(egui::Margin::symmetric(10, 6))).show(ui, |ui| {
        // every group is exactly two rows tall and starts at the top, so labels and fields line up;
        // one bar holds the shape's numbers and the text options, as in the original (picture 40):
        // compact type and fields, and when the window is narrower than the bar it scrolls sideways
        egui::ScrollArea::horizontal().id_salt("numeric_scroll").scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden).show(ui, |ui| {
        compact_bar_style(ui);
        ui.with_layout(egui::Layout::left_to_right(egui::Align::Min), |ui| {
            ui.spacing_mut().item_spacing.x = NB_SPACING;
            ui.spacing_mut().interact_size.y = NB_ROW;
            let b = app.doc.bbox_of(&app.selection);
            let has = b.is_valid();
            let a = if has { b.anchor(app.anchor) } else { [0.0, 0.0] };
            let (mut x, mut y, mut w, mut h) = (a[0], a[1], if has { b.w() } else { 0.0 }, if has { b.h() } else { 0.0 });
            // the Ruota box shows the selection's angle (its first shape's, -180..180) and setting it
            // turns the selection to exactly that angle (the person's request: before, each typed
            // digit turned it again and the amount was added to the angle it already had)
            let cur_angle = app.selection.first().and_then(|id| app.doc.find(*id)).map(|s| {
                let r = s.rot.rem_euclid(360.0);
                if r > 180.0 { r - 360.0 } else { r }
            }).unwrap_or(0.0);
            let rot_focus: Option<egui::Id> = ui.ctx().data(|d| d.get_temp(egui::Id::unique("nb_rot_id")));
            let editing_rot = rot_focus.is_some_and(|id| ui.ctx().memory(|m| m.has_focus(id)) || ui.ctx().is_being_dragged(id));
            if app.rot_for != app.selection || !editing_rot {
                app.rot_for = app.selection.clone();
                app.rot_input = (cur_angle * 100.0).round() / 100.0;
            }
            // a typed value counts on Enter / leaving the box, a dragged one when the drag ends
            let committed = |r: &egui::Response| r.drag_stopped() || (r.changed() && !r.dragged());
            // PosX, PosY, Larghezza and Altezza take a typed number when the box is left (Enter, Tab
            // or a click elsewhere), dragging still moves live. Applied while typing, "150" went
            // through 1 and 15 mm, each its own undo step, so Annulla only went back one digit
            // (the person, with a picture, 11 December 2026)
            if shown.numeric {
                ui.add_enabled_ui(has, |ui| {
                    ui.spacing_mut().item_spacing.x = NB_SPACING;
                    nb_grid("pos").show(ui, |ui| {
                        nb_label(ui, "PosX");
                        let rx = nb_field(ui, 100.0, crate::i18n::dv(&mut x).speed(0.1).fixed_decimals(3).suffix(" mm").update_while_editing(false));
                        ui.end_row();
                        nb_label(ui, "PosY");
                        let ry = nb_field(ui, 100.0, crate::i18n::dv(&mut y).speed(0.1).fixed_decimals(3).suffix(" mm").update_while_editing(false));
                        ui.end_row();
                        if rx.changed() || ry.changed() {
                            let (dx, dy) = (x - a[0], y - a[1]);
                            app.checkpoint(frame_nr);
                            let sel = app.selection.clone();
                            for s in app.doc.shapes.iter_mut().filter(|s| sel.contains(&s.id)) {
                                s.tx += dx;
                                s.ty += dy;
                            }
                        }
                    });
                    if crate::icons::button(ui, crate::icons::Ic::Lock(app.lock_ratio), vec2(30.0, bar_h), 18.0, tr("Blocca proporzioni")) {
                        app.lock_ratio = !app.lock_ratio;
                    }
                    nb_grid("size").show(ui, |ui| {
                        nb_label(ui, tr("Larghezza"));
                        let rw = nb_field(ui, 100.0, crate::i18n::dv(&mut w).speed(0.1).fixed_decimals(3).range(0.0..=10000.0).suffix(" mm").update_while_editing(false));
                        ui.end_row();
                        nb_label(ui, tr("Altezza"));
                        let rh = nb_field(ui, 100.0, crate::i18n::dv(&mut h).speed(0.1).fixed_decimals(3).range(0.0..=10000.0).suffix(" mm").update_while_editing(false));
                        ui.end_row();
                        if (rw.changed() || rh.changed()) && has && w > 0.001 && h > 0.001 {
                            let mut fx = if b.w() < 1e-9 { 1.0 } else { w / b.w() };
                            let mut fy = if b.h() < 1e-9 { 1.0 } else { h / b.h() };
                            if app.lock_ratio {
                                if rw.changed() {
                                    fy = fx;
                                } else {
                                    fx = fy;
                                }
                            }
                            app.checkpoint(frame_nr);
                            let sel = app.selection.clone();
                            for s in app.doc.shapes.iter_mut().filter(|s| sel.contains(&s.id)) {
                                s.scale_about(fx, fy, a);
                            }
                        }
                    });
                    // scale in %, about the reference point (QXY_ValueChanged 0x100c540e0)
                    nb_grid("scale").show(ui, |ui| {
                        let rx = nb_field(ui, 92.0, crate::i18n::dv(&mut app.scale_pct[0]).speed(0.5).max_decimals(3).range(0.001..=100000.0).suffix(" %"));
                        ui.end_row();
                        let ry = nb_field(ui, 92.0, crate::i18n::dv(&mut app.scale_pct[1]).speed(0.5).max_decimals(3).range(0.001..=100000.0).suffix(" %"));
                        ui.end_row();
                        let (cx, cy) = (committed(&rx), committed(&ry));
                        if (cx || cy) && has {
                            let mut fx = app.scale_pct[0] / 100.0;
                            let mut fy = app.scale_pct[1] / 100.0;
                            if !cx {
                                fx = 1.0;
                            }
                            if !cy {
                                fy = 1.0;
                            }
                            if app.lock_ratio {
                                if cx {
                                    fy = fx;
                                } else {
                                    fx = fy;
                                }
                            }
                            if fx != 1.0 || fy != 1.0 {
                                app.checkpoint(frame_nr);
                                let sel = app.selection.clone();
                                for s in app.doc.shapes.iter_mut().filter(|s| sel.contains(&s.id)) {
                                    s.scale_about(fx, fy, a);
                                }
                            }
                            // the boxes go back to 100 % after scaling (estimated)
                            app.scale_pct = [100.0, 100.0];
                        } else if !rx.dragged() && !ry.dragged() && !rx.has_focus() && !ry.has_focus() {
                            app.scale_pct = [100.0, 100.0];
                        }
                    });
                    nb_grid("rot").show(ui, |ui| {
                        nb_label(ui, tr("Ruota"));
                        let r = ui.push_id("nb_rot", |ui| nb_field(ui, 72.0, crate::i18n::dv(&mut app.rot_input).speed(0.5).max_decimals(2).range(-360.0..=360.0).suffix("°"))).inner;
                        // remember the box's id so the angle isn't refreshed under the person's typing
                        ui.ctx().data_mut(|d| d.insert_temp(egui::Id::unique("nb_rot_id"), r.id));
                        // turned around the reference point chosen in the 9-dot grid, to the typed angle:
                        // a typed value counts on Enter or leaving the box, a dragged one as it moves
                        let apply = r.lost_focus() || r.dragged() || r.drag_stopped();
                        let d = app.rot_input - cur_angle;
                        if apply && d.abs() > 1e-6 && has {
                            app.checkpoint(frame_nr);
                            let sel = app.selection.clone();
                            for s in app.doc.shapes.iter_mut().filter(|s| sel.contains(&s.id)) {
                                s.rotate_about(d, a);
                            }
                        }
                        ui.end_row();
                        ui.label("");
                        ui.label("");
                        ui.end_row();
                    });
                });
                anchor_grid(ui, &mut app.anchor, "anchor");
                ui.add(egui::Separator::default().vertical().spacing(6.0));
                // "Lati": the polygon and star tools' number of sides, only while one of them is in use
                if matches!(app.tool, Tool::Polygon | Tool::Star | Tool::DualStar) || matches!(app.shape_tool, Tool::Polygon) && app.tool == app.shape_tool {
                    nb_grid("sides").show(ui, |ui| {
                        nb_label(ui, tr("Lati"));
                        nb_field(ui, 50.0, crate::i18n::dv(&mut app.polygon_sides).range(3..=64)).on_hover_text(tr("Lati del poligono"));
                        ui.end_row();
                    });
                }
                ui.add(egui::Separator::default().vertical().spacing(6.0));
            }
            if shown.text_options {
                // text options, like the original's text toolbar
                let mut sel_text: Option<u64> = None;
                if app.selection.len() == 1 {
                    if let Some(s) = app.doc.find(app.selection[0]) {
                        if let Geometry::Text { text, size, font, style, .. } = &s.geom {
                            sel_text = Some(s.id);
                            if app.tool == Tool::Select && app.rot_for == app.selection && !ui.ctx().egui_wants_keyboard_input() {
                                app.new_text = text.clone();
                                app.text_size = *size;
                                app.text_font = font.clone();
                                app.text_style = style.clone();
                            }
                        }
                    }
                }
                let mut changed = false;
                nb_grid("textopts").show(ui, |ui| {
                    nb_label(ui, tr("Carattere"));
                    egui::ComboBox::from_id_salt("font").width(158.0).selected_text(app.text_font.clone()).show_ui(ui, |ui| {
                        for f in crate::text::fonts() {
                            if ui.selectable_label(app.text_font == f.name, &f.name).clicked() {
                                app.text_font = f.name.clone();
                                changed = true;
                            }
                        }
                    });
                    ui.end_row();
                    nb_label(ui, tr("Altezza"));
                    // the Testo box beside the height, so the whole text bar fits the one row
                    ui.horizontal(|ui| {
                        changed |= nb_field(ui, 80.0, crate::i18n::dv(&mut app.text_size).speed(0.2).range(0.5..=1000.0).suffix(" mm")).changed();
                        let out = egui::TextEdit::singleline(&mut app.new_text).hint_text(tr("Testo")).align(egui::Align2::LEFT_CENTER).desired_width(100.0).min_size(vec2(100.0, NB_ROW)).show(ui);
                        changed |= out.response.changed();
                        // typing in here edits the selected text on the canvas, where a cursor shows the spot
                        app.text_caret = match (sel_text, out.response.has_focus(), out.cursor_range) {
                            (Some(id), true, Some(r)) => Some((id, r.primary.index.into())),
                            _ => None,
                        };
                        // a text picked for editing on the canvas: the cursor goes in here with all of it selected
                        if std::mem::take(&mut app.focus_text_box) {
                            // the box shows the picked text before it's selected for typing over
                            if let Some(id) = sel_text
                                && let Some(Geometry::Text { text, size, font, style, .. }) = app.doc.find(id).map(|s| &s.geom)
                            {
                                app.new_text = text.clone();
                                app.text_size = *size;
                                app.text_font = font.clone();
                                app.text_style = style.clone();
                            }
                            out.response.request_focus();
                            let mut st = out.state;
                            let n = app.new_text.chars().count();
                            let range = match app.focus_text_at.take() {
                                // clicked on the canvas: the cursor at that spot
                                Some(i) => egui::text::CCursorRange::one(egui::text::CCursor::new(i.min(n))),
                                None => egui::text::CCursorRange::two(egui::text::CCursor::new(0), egui::text::CCursor::new(n)),
                            };
                            st.cursor.set_char_range(Some(range));
                            st.store(ui.ctx(), out.response.id);
                        }
                    });
                    ui.end_row();
                });
                // Grassetto, Maiuscolo, Saldato / Corsivo, Distorsione (picture 40), and the
                // person's "Separa lettere" in the free place beside Distorsione
                let has_text = app.selection.iter().any(|id| app.doc.find(*id).is_some_and(|s| matches!(s.geom, Geometry::Text { .. })));
                let mut split = false;
                {
                    let st = &mut app.text_style;
                    egui::Grid::new("textflags").num_columns(3).spacing(vec2(8.0, NB_GAP)).min_row_height(NB_ROW).show(ui, |ui| {
                        changed |= switch(ui, &mut st.bold, tr("Grassetto")).changed();
                        changed |= switch(ui, &mut st.upper, tr("Maiuscolo")).changed();
                        changed |= switch(ui, &mut st.welded, tr("Saldato")).changed();
                        ui.end_row();
                        changed |= switch(ui, &mut st.italic, tr("Corsivo")).changed();
                        changed |= switch(ui, &mut st.distort, tr("Distorsione")).on_hover_text(tr("Acceso: ridimensionando il testo le lettere si allungano; spento: il testo mantiene le proporzioni")).changed();
                        split = ui
                            .add_enabled(has_text, egui::Button::new(egui::RichText::new(tr("Separa lettere")).size(12.0)).small())
                            .on_hover_text(tr("Trasforma il testo selezionato in un tracciato per ogni lettera, così le lettere si spostano e si modificano una per una"))
                            .on_disabled_hover_text(tr("Seleziona un testo"))
                            .clicked();
                        ui.end_row();
                    });
                }
                if split {
                    app.split_letters();
                }
                ui.add(egui::Separator::default().vertical().spacing(6.0));
                // Spaziatura orizzontale / verticale, Allinea X / Y, the text type and Offset (picture 40)
                nb_grid("textspace").show(ui, |ui| {
                    let st = &mut app.text_style;
                    nb_label(ui, tr("Spaziatura orizzontale"));
                    changed |= nb_field(ui, 70.0, crate::i18n::dv(&mut st.hspace).speed(0.05).range(-1000.0..=1000.0).fixed_decimals(2)).changed();
                    nb_label(ui, tr("Allinea X"));
                    let xs = [tr("Sinistra"), tr("Centrale"), tr("Destra")];
                    egui::ComboBox::from_id_salt("text_align_x").width(72.0).selected_text(xs[(st.align_x as usize).min(2)]).show_ui(ui, |ui| {
                        for (i, n) in xs.iter().enumerate() {
                            changed |= ui.selectable_value(&mut st.align_x, i as u8, *n).changed();
                        }
                    });
                    let names = crate::vartext::EVAL_TYPES;
                    let before = st.eval;
                    egui::ComboBox::from_id_salt("text_eval").width(86.0).selected_text(tr(names[st.eval.min(names.len() - 1)])).show_ui(ui, |ui| {
                        for (i, n) in names.iter().enumerate() {
                            changed |= ui.selectable_value(&mut st.eval, i, tr(n)).changed();
                        }
                    })
                    .response
                    .on_hover_text(tr("Testo variabile: il testo è un modello che RayEtch riempie da solo a ogni lavoro.\nData/Ora: la data e l'ora attuali (es. dd/MM/yyyy hh:mm; il testo fisso va tra apici, es. 'Lotto' dd/MM).\nNumero di serie: un numero che cresce a ogni lavoro (es. 0dddd → 0001, 0002…).\nUnione/CSV: una colonna della riga attuale di un file CSV (%0 la prima, %1 la seconda…).\nContatore e file CSV si impostano nella scheda Testo variabile."));
                    // a text that isn't a pattern for the chosen type yet gets one to start from, so its
                    // letters aren't read as codes ("RayEtch" would turn into numbers with Data/Ora)
                    if st.eval != before && !crate::vartext::looks_like_pattern(&app.new_text, st.eval) {
                        app.new_text = crate::vartext::starter_pattern(st.eval).to_string();
                    }
                    ui.end_row();
                    nb_label(ui, tr("Spaziatura verticale"));
                    changed |= nb_field(ui, 70.0, crate::i18n::dv(&mut st.vspace).speed(0.05).range(-1000.0..=1000.0).fixed_decimals(2)).changed();
                    nb_label(ui, tr("Allinea Y"));
                    let ys = [tr("Alto"), tr("Centrale"), tr("Basso")];
                    egui::ComboBox::from_id_salt("text_align_y").width(72.0).selected_text(ys[(st.align_y as usize).min(2)]).show_ui(ui, |ui| {
                        for (i, n) in ys.iter().enumerate() {
                            changed |= ui.selectable_value(&mut st.align_y, i as u8, *n).changed();
                        }
                    });
                    ui.horizontal(|ui| {
                        // "Offset testo" is only the key of its short translations (Spanish "Despl."); Italian shows "Offset"
                        nb_label(ui, if crate::i18n::current() == crate::i18n::Lang::It { "Offset" } else { tr("Offset testo") });
                        // on a path: how far along it the text sits (mm); otherwise the variable-text offset
                        if st.path.is_some() {
                            changed |= ui
                                .add(crate::i18n::dv(&mut st.path_offset).speed(0.2).fixed_decimals(1).suffix(" mm"))
                                .on_hover_text(tr("Sposta il testo lungo il tracciato (si può anche trascinare il testo)"))
                                .changed();
                        } else {
                            changed |= ui
                                .add_enabled(st.eval != 0, crate::i18n::dv(&mut st.offset).speed(0.2).min_decimals(0))
                                .on_hover_text(tr("Si somma al contatore o alla riga CSV per questo testo"))
                                .changed();
                        }
                    });
                    ui.end_row();
                });
                if changed {
                    if let Some(id) = sel_text {
                        app.checkpoint(frame_nr);
                        let (t, sz, f, style) = (app.new_text.clone(), app.text_size, app.text_font.clone(), app.text_style.clone());
                        if let Some(s) = app.doc.find_mut(id) {
                            // typing or deleting letters keeps the start of the text where it is (the
                            // person's request): only the words changed, so the shape is moved back by
                            // however much the first letter's spot moved
                            let keep = match &s.geom {
                                Geometry::Text { text: old, size: osz, font: of, style: ost, .. }
                                    if *old != t && *osz == sz && *of == f && *ost == style && style.path.is_none() =>
                                {
                                    crate::text::caret_at(old, sz, &f, &style, 0).map(|c| c.0)
                                }
                                _ => None,
                            };
                            s.geom = Geometry::Text { text: t.clone(), size: sz, font: f.clone(), outline: Vec::new(), style: style.clone() };
                            s.geom.rebuild_text();
                            if let (Some(before), Some((after, _))) = (keep, crate::text::caret_at(&t, sz, &f, &style, 0)) {
                                let (wb, wa) = (s.to_world(before), s.to_world(after));
                                s.tx += wb[0] - wa[0];
                                s.ty += wb[1] - wa[1];
                            }
                        }
                    }
                }
            } else {
                app.text_caret = None;
            }

        });
        });
    });
}

// ---------------------------------------------------------------- status & palette

pub fn status_bar(app: &mut RayEtch, ui: &mut egui::Ui) {
    egui::Panel::bottom("status").frame(theme::bar_frame(crate::theme::p().field).inner_margin(egui::Margin::symmetric(10, 3))).show(ui, |ui| {
        ui.horizontal(|ui| {
            // the pointer's coordinates in a box of fixed width (the person's request): numbers are
            // right-aligned to the same number of characters, so the rest of the bar never moves
            let pos = app.cursor_world
                .map(|p| format!("x:{:>9.2}  y:{:>9.2} mm", p[0], p[1]))
                .unwrap_or_else(|| format!("x:{:>9}  y:{:>9} mm", "–", "–"));
            let font = egui::FontId::monospace(ui.style().text_styles.get(&egui::TextStyle::Monospace).map(|f| f.size).unwrap_or(13.0));
            // the widest line the box ever shows: 9 places each side, as in "-12345.67"
            let w = ui.fonts_mut(|f| f.layout_no_wrap("x:-12345.67  y:-12345.67 mm".into(), font.clone(), Color32::WHITE).size().x);
            ui.allocate_ui_with_layout(vec2(w, ui.available_height()), egui::Layout::left_to_right(egui::Align::Center), |ui| {
                ui.set_min_width(w);
                ui.label(egui::RichText::new(pos).font(font).color(crate::theme::p().text_dim));
            });
            ui.separator();
            // the original's Sposta / Dimensione / Ruota switches: what the mouse may do to a selection
            let before = app.edit_switches;
            // Finestra › Modalità
            // "Modalità principiante": the switches are hidden and all on
            let modes = app.prefs.shown.modes && !app.prefs.beginner_mode;
            if app.prefs.beginner_mode {
                app.edit_switches = [true; 3];
            }
            for (i, l) in [tr("Sposta"), tr("Dimensione"), tr("Ruota")].into_iter().enumerate() {
                if !modes {
                    break;
                }
                switch(ui, &mut app.edit_switches[i], l);
            }
            if app.edit_switches != before && app.prefs.save_move_rotate_scale_switches {
                // "Salva lo stato degli interruttori Sposta / Ruota / Scala"
                app.prefs.saved_switches = Some(app.edit_switches);
                crate::prefs::set_current(&app.prefs);
                app.prefs.save();
            }
            ui.separator();
            ui.label(egui::RichText::new(trf("{} forme · {} selezionate", &[&app.doc.shapes.len(), &app.selection.len()])).color(crate::theme::p().text_dim));
            ui.separator();
            ui.label(&app.status);
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.label(egui::RichText::new(tr("RayEtch 1.0 · software libero, licenza Apache 2.0")).color(crate::theme::p().text_dim));
            });
        });
    });
}

pub fn palette_bar(app: &mut RayEtch, ui: &mut egui::Ui) {
    // Finestra › Tavolozza colori
    if !app.prefs.shown.palette {
        return;
    }
    egui::Panel::bottom("palette").frame(theme::bar_frame(crate::theme::p().bg).inner_margin(egui::Margin::symmetric(8, 5))).show(ui, |ui| {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 3.0;
            for i in 0..LAYER_COUNT {
                if i == CUT_LAYER_COUNT {
                    ui.add_space(8.0);
                }
                let (rect, resp) = ui.allocate_exact_size(vec2(30.0, 24.0), Sense::click());
                let c = layer_color(i);
                let p = ui.painter();
                p.rect_filled(rect, 3.0, c);
                if app.current_layer == i {
                    p.rect_stroke(rect.expand(1.5), 4.0, Stroke::new(2.0, Color32::WHITE), StrokeKind::Outside);
                } else if resp.hovered() {
                    p.rect_stroke(rect, 3.0, Stroke::new(1.0, ACCENT), StrokeKind::Outside);
                }
                let lum = 0.299 * c.r() as f32 + 0.587 * c.g() as f32 + 0.114 * c.b() as f32;
                let tc = if lum > 140.0 { Color32::BLACK } else { Color32::WHITE };
                // "Mostra etichette pulsanti tavolozza" (Impostazioni > Schermo)
                if app.prefs.palette_labels {
                    p.text(rect.center(), egui::Align2::CENTER_CENTER, if i < CUT_LAYER_COUNT { format!("{:02}", i) } else { layer_name(i) }, egui::FontId::proportional(13.0), tc);
                }
                let resp = resp.on_hover_text(if is_tool_layer(i) { tr("Livello strumento (non viene inciso)") } else { tr("Assegna il livello alle forme selezionate") });
                if resp.clicked() {
                    app.set_layer_of_selection(i);
                }
            }
            // the page tabs at the row's right end: they take no room from the drawing
            crate::pages::page_tabs(app, ui);
        });
    });
}

// ---------------------------------------------------------------- left tools

fn tool_button(ui: &mut egui::Ui, t: Tool, active: bool) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(vec2(36.0, 34.0), Sense::click());
    let p = ui.painter();
    if active {
        p.rect_filled(rect, 6.0, Color32::from_rgb(120, 52, 18));
        p.rect_stroke(rect, 6.0, Stroke::new(1.0, ACCENT), StrokeKind::Inside);
    } else if resp.hovered() {
        p.rect_filled(rect, 4.0, crate::theme::p().btn_hover);
    }
    let col = if active { Color32::WHITE } else { crate::theme::p().icon };
    paint_tool_icon(p, rect.center(), t, col, 1.0);
    // the scissors' tooltip says how to use them (as the original's: picture 20)
    let tip = match t {
        Tool::Trim => tr("Ritaglia le sezioni di tracciati facendo clic (⌘K)\nTieni premuto ⌘ mentre fai clic per impedire l'unione automatica del risultato\nTieni premuto Maiusc per spostare il tratto sul livello selezionato"),
        Tool::Barcode => tr("Crea codice a barre: fai clic e trascina per crearlo e dimensionarlo"),
        // the original's Modifica nodi tooltip lists its keys (picture 23)
        Tool::Nodes => tr("Modifica nodi\nS  Leviga nodo o linea\nL  Converti curva in linea\nC  Converti nodo in angolo\nD  Elimina nodo o linea\nI  Inserisci punto nodo\nM  Inserisci nodo nel punto medio\nB  Interrompi forma in un punto\nA  Allinea la selezione"),
        _ => tool_it(t),
    };
    resp.on_hover_text(tip)
}

/// The shapes button (like the original's MultiActionButton): it shows the last shape picked,
/// with a small corner mark; a click picks that shape and opens the menu of all eight.
/// How long a press on a button with a menu must last before the menu opens, seconds
/// (MultiActionButton::mousePressEvent 0x1008a2464: startTimer(250 ms) → timerEvent 0x1008a24e0 →
/// DoMenuPopup 0x1008a255c).
const MENU_HOLD_SECS: f64 = 0.250;

/// RayEtch's rule for a button with a menu, simpler than the original's at the person's request
/// (the original opens it only on a 250 ms hold or a click in its corner, MultiActionButton
/// button_clicked 0x1008a293c): any click opens or closes the menu at once, and a press held
/// MENU_HOLD_SECS opens it while still held. Returns true when a click (not a hold) happened.
fn multi_button_input(ui: &egui::Ui, resp: &egui::Response, menu_open: &mut bool, hold_opened: &mut bool) -> bool {
    if resp.is_pointer_button_down_on() && !*hold_opened {
        let held = ui.input(|i| i.pointer.press_start_time().map(|t| i.time - t)).unwrap_or(0.0);
        if held >= MENU_HOLD_SECS {
            *hold_opened = true;
            *menu_open = true;
        } else {
            // the app only redraws on input: ask for a redraw so a still, held press opens on time
            ui.ctx().request_repaint_after(std::time::Duration::from_secs_f64(MENU_HOLD_SECS - held));
        }
    }
    if !(resp.clicked() || resp.secondary_clicked()) {
        return false;
    }
    if !std::mem::take(hold_opened) {
        *menu_open = !*menu_open; // a release after a hold leaves the menu open
    }
    true
}

/// Row height of the tool bar's menus and their frame margin (points).
const MENU_ROW_H: f32 = 28.0;
const MENU_MARGIN: f32 = 4.0;

/// Size of a tool bar menu with `rows` rows of `row_w` points.
fn menu_size(rows: usize, row_w: f32) -> egui::Vec2 {
    vec2(row_w + 2.0 * MENU_MARGIN, rows as f32 * (MENU_ROW_H + 4.0) + 2.0 * MENU_MARGIN)
}

/// Where a button's menu opens (MultiActionButton::GetBestMenuPosition 0x1008a26e4, vertical tool
/// bar, left-to-right layout): just right of the button, its top 1 point below the button's top;
/// on the left of the button when it would pass the right edge of the window; moved up or down to
/// stay inside the window.
fn menu_position(ctx: &egui::Context, button: Rect, size: egui::Vec2) -> Pos2 {
    let screen = ctx.content_rect();
    let x = if button.right() + size.x <= screen.right() { button.right() } else { button.left() - size.x };
    let y = (button.top() + 1.0).min(screen.bottom() - size.y).max(screen.top());
    pos2(x, y)
}

fn shapes_button(app: &mut RayEtch, ui: &mut egui::Ui) {
    let shape_active = crate::app::SHAPE_TOOLS.contains(&app.tool);
    let resp = tool_button(ui, app.shape_tool, shape_active);
    let r = resp.rect;
    // corner mark: there are more shapes behind this button
    ui.painter().add(egui::Shape::convex_polygon(vec![r.right_bottom() + vec2(-3.0, -10.0), r.right_bottom() + vec2(-3.0, -3.0), r.right_bottom() + vec2(-10.0, -3.0)], ACCENT, Stroke::NONE));
    let resp = resp.on_hover_text(tr("Clicca per scegliere la forma"));
    let (mut open, mut hold) = (app.shape_menu_open, app.menu_hold_opened);
    if multi_button_input(ui, &resp, &mut open, &mut hold) {
        // the button also picks the shape it shows, ready to draw
        app.tool = app.shape_tool;
        app.line_pts.clear();
    }
    app.shape_menu_open = open;
    app.menu_hold_opened = hold;
    if !app.shape_menu_open {
        return;
    }
    let ctx = ui.ctx().clone();
    let pos = menu_position(&ctx, r, menu_size(crate::app::SHAPE_TOOLS.len(), 170.0));
    let area = egui::Area::new(egui::Id::unique("shapes_menu")).order(egui::Order::Foreground).fixed_pos(pos).show(&ctx, |ui| {
        egui::Frame::popup(ui.style()).inner_margin(egui::Margin::same(4)).show(ui, |ui| {
            ui.set_min_width(170.0);
            for t in crate::app::SHAPE_TOOLS {
                let (row, rr) = ui.allocate_exact_size(vec2(170.0, 28.0), Sense::click());
                let p = ui.painter();
                let ink = if t == app.tool {
                    p.rect_filled(row, 4.0, Color32::from_rgb(120, 52, 18));
                    Color32::WHITE
                } else if rr.hovered() {
                    p.rect_filled(row, 4.0, crate::theme::p().menu_hover);
                    crate::theme::p().menu_hover_text
                } else {
                    crate::theme::p().text
                };
                paint_tool_icon(p, pos2(row.left() + 16.0, row.center().y), t, ink, 0.75);
                p.text(pos2(row.left() + 34.0, row.center().y), egui::Align2::LEFT_CENTER, tool_it(t), egui::FontId::proportional(14.0), ink);
                if rr.clicked() {
                    app.tool = t;
                    app.shape_tool = t;
                    app.line_pts.clear();
                    app.shape_menu_open = false;
                }
            }
        });
    });
    // close on Esc or a click anywhere else
    // close on a press outside both the menu and its button (the menu's rows cover its area, so
    // the area itself never reports a hover: test the pointer position instead)
    let (menu_rect, button_rect) = (area.response.rect, resp.rect);
    let clicked_elsewhere = ctx.input(|i| i.pointer.any_pressed() && i.pointer.interact_pos().is_some_and(|p| !menu_rect.contains(p) && !button_rect.contains(p)));
    if clicked_elsewhere || ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
        app.shape_menu_open = false;
    }
}

/// The "Sposta" menu (picture 33): the selection to the work area's middle, corners and edges or to
/// the laser, and the laser to the selection's middle, corners and edges: (id, label, anchor
/// x and y from -1 to 1, the laser moves).
const MOVE_ITEMS: [(&str, &str, i8, i8, bool); 19] = [
    ("page_center", "Sposta a centro pagina", 0, 0, false),
    ("page_tl", "Sposta in alto a sinistra", -1, 1, false),
    ("page_tr", "Sposta in alto a destra", 1, 1, false),
    ("page_bl", "Sposta in basso a sinistra", -1, -1, false),
    ("page_br", "Sposta in basso a destra", 1, -1, false),
    ("move_to_laser", "Sposta in posizione laser", 0, 0, true),
    ("page_l", "Sposta a sinistra", -1, 0, false),
    ("page_r", "Sposta a destra", 1, 0, false),
    ("page_t", "Sposta sopra", 0, 1, false),
    ("page_b", "Sposta in basso", 0, -1, false),
    ("laser_sel_c", "Sposta il laser nel centro della selezione", 0, 0, true),
    ("laser_sel_tl", "Sposta il laser nella parte superiore sinistra della selezione", -1, 1, true),
    ("laser_sel_tr", "Sposta il laser in alto a destra nella selezione", 1, 1, true),
    ("laser_sel_bl", "Sposta il laser nella parte inferiore sinistra della selezione", -1, -1, true),
    ("laser_sel_br", "Sposta il laser nella parte inferiore destra della selezione", 1, -1, true),
    ("laser_sel_t", "Sposta il laser in cima alla selezione", 0, 1, true),
    ("laser_sel_b", "Sposta il laser nella parte inferiore della selezione", 0, -1, true),
    ("laser_sel_l", "Sposta il laser a sinistra della selezione", -1, 0, true),
    ("laser_sel_r", "Sposta il laser a destra della selezione", 1, 0, true),
];

/// A move icon: a dashed square with a cross where the move anchors (red when the laser moves).
/// `k` scales it: 1 in the menu, larger on the bar to match the other arrange icons (±10 px).
fn paint_move_icon(p: &egui::Painter, c: Pos2, ax: i8, ay: i8, laser: bool, ink: Color32, k: f32) {
    let s = 7.0 * k;
    let pts = [pos2(c.x - s, c.y - s), pos2(c.x + s, c.y - s), pos2(c.x + s, c.y + s), pos2(c.x - s, c.y + s), pos2(c.x - s, c.y - s)];
    p.extend(egui::Shape::dashed_line(&pts, Stroke::new(1.0 * k.min(1.4), ink.gamma_multiply(0.6)), 2.0 * k, 2.0 * k));
    let a = pos2(c.x + ax as f32 * s, c.y - ay as f32 * s);
    let mark = if laser { Color32::from_rgb(220, 40, 40) } else { ink };
    let arm = 4.0 * k;
    p.line_segment([a - vec2(arm, 0.0), a + vec2(arm, 0.0)], Stroke::new(1.6, mark));
    p.line_segment([a - vec2(0.0, arm), a + vec2(0.0, arm)], Stroke::new(1.6, mark));
}

/// The "Sposta" button at the end of the arrange bar: a click opens the move menu.
fn move_button(app: &mut RayEtch, ui: &mut egui::Ui) {
    let (rect, resp) = ui.allocate_exact_size(vec2(28.0, 28.0), Sense::click());
    let p = ui.painter();
    if resp.hovered() || app.move_menu_open {
        p.rect_filled(rect, 5.0, crate::theme::p().btn_hover);
    }
    paint_move_icon(p, rect.center(), 0, 0, false, crate::theme::p().icon, 10.0 / 7.0);
    let resp = resp.on_hover_text(tr("Sposta la selezione o il laser"));
    if resp.clicked() {
        app.move_menu_open = !app.move_menu_open;
    }
    if !app.move_menu_open {
        return;
    }
    let has_sel = !app.selection.is_empty();
    let connected = app.connected.is_some();
    let ctx = ui.ctx().clone();
    let width = 430.0;
    let pos = menu_position(&ctx, rect, vec2(width + 8.0, MOVE_ITEMS.len() as f32 * 26.0 + 16.0));
    let mut pick: Option<&str> = None;
    let area = egui::Area::new(egui::Id::unique("move_menu")).order(egui::Order::Foreground).fixed_pos(pos).show(&ctx, |ui| {
        egui::Frame::popup(ui.style()).inner_margin(egui::Margin::same(4)).show(ui, |ui| {
            ui.set_min_width(width);
            for (k, &(id, label, ax, ay, laser)) in MOVE_ITEMS.iter().enumerate() {
                if k == 10 {
                    ui.separator();
                }
                let on = has_sel && match id {
                    "move_to_laser" => app.head_pos.is_some(),
                    _ if laser => connected,
                    _ => true,
                };
                let (row, rr) = ui.allocate_exact_size(vec2(width, 26.0), if on { Sense::click() } else { Sense::hover() });
                let p = ui.painter();
                let ink = if !on {
                    crate::theme::p().text_dim
                } else if rr.hovered() {
                    p.rect_filled(row, 4.0, crate::theme::p().menu_hover);
                    crate::theme::p().menu_hover_text
                } else {
                    crate::theme::p().text
                };
                paint_move_icon(p, pos2(row.left() + 16.0, row.center().y), ax, ay, laser, ink, 1.0);
                p.text(pos2(row.left() + 34.0, row.center().y), egui::Align2::LEFT_CENTER, tr(label), egui::FontId::proportional(14.0), ink);
                if on && rr.clicked() {
                    pick = Some(id);
                }
            }
        });
    });
    let (menu_rect, button_rect) = (area.response.rect, resp.rect);
    let clicked_elsewhere = ctx.input(|i| i.pointer.any_pressed() && i.pointer.interact_pos().is_some_and(|p| !menu_rect.contains(p) && !button_rect.contains(p)));
    if clicked_elsewhere || ctx.input(|i| i.key_pressed(egui::Key::Escape)) || pick.is_some() {
        app.move_menu_open = false;
    }
    match pick {
        Some("move_to_laser") => app.move_to_laser(),
        Some(id) if id.starts_with("laser_sel_") => app.laser_to_selection(id),
        Some(id) => app.move_to_page(id),
        None => {}
    }
}

/// The combine-objects button: a click opens its menu (Unisci, Sottrai, Interseca, Assistente),
/// like the original's MultiActionButton for these actions.
fn combine_button(app: &mut RayEtch, ui: &mut egui::Ui) {
    let on = app.can("combine");
    if !on {
        app.combine_menu_open = false;
    }
    ui.add_enabled_ui(on, |ui| {
        if !on {
            ui.multiply_opacity(DISABLED_OPACITY);
        }
        combine_button_inner(app, ui)
    });
}

fn combine_button_inner(app: &mut RayEtch, ui: &mut egui::Ui) {
    use crate::combine::{CombineOp, paint_icon};
    let (rect, resp) = ui.allocate_exact_size(vec2(36.0, 34.0), Sense::click());
    let p = ui.painter();
    if app.combine_menu_open || app.combine_assist.is_some() {
        p.rect_filled(rect, 6.0, Color32::from_rgb(120, 52, 18));
        p.rect_stroke(rect, 6.0, Stroke::new(1.0, ACCENT), StrokeKind::Inside);
    } else if resp.hovered() {
        p.rect_filled(rect, 4.0, crate::theme::p().btn_hover);
    }
    paint_icon(p, rect.center(), app.combine_current, crate::theme::p().icon, 1.1);
    p.add(egui::Shape::convex_polygon(vec![rect.right_bottom() + vec2(-3.0, -10.0), rect.right_bottom() + vec2(-3.0, -3.0), rect.right_bottom() + vec2(-10.0, -3.0)], ACCENT, Stroke::NONE));
    let resp = resp.on_hover_text(tr("Combina forme (2 oggetti selezionati): clicca per scegliere l'operazione"));
    let (mut open, mut hold) = (app.combine_menu_open, app.menu_hold_opened);
    // a click only opens the menu: the operation runs when it is picked there
    multi_button_input(ui, &resp, &mut open, &mut hold);
    // "Modalità principiante": the button opens the Assistente booleano instead of the menu
    if open && app.prefs.beginner_mode {
        app.combine_menu_open = false;
        app.menu_hold_opened = false;
        app.open_combine_assistant();
        return;
    }
    app.combine_menu_open = open;
    app.menu_hold_opened = hold;
    if !app.combine_menu_open {
        return;
    }
    let ctx = ui.ctx().clone();
    let mut pick: Option<Option<CombineOp>> = None;
    let pos = menu_position(&ctx, rect, menu_size(4, 230.0));
    let area = egui::Area::new(egui::Id::unique("combine_menu")).order(egui::Order::Foreground).fixed_pos(pos).show(&ctx, |ui| {
        egui::Frame::popup(ui.style()).inner_margin(egui::Margin::same(4)).show(ui, |ui| {
            let rows: [(Option<CombineOp>, &str); 4] = [
                (Some(CombineOp::Union), CombineOp::Union.label()),
                (Some(CombineOp::Subtract), CombineOp::Subtract.label()),
                (Some(CombineOp::Intersect), CombineOp::Intersect.label()),
                (None, tr("Assistente combinazione…")),
            ];
            for (op, name) in rows {
                let (row, rr) = ui.allocate_exact_size(vec2(230.0, 28.0), Sense::click());
                let p = ui.painter();
                let ink = if rr.hovered() {
                    p.rect_filled(row, 4.0, crate::theme::p().menu_hover);
                    crate::theme::p().menu_hover_text
                } else {
                    crate::theme::p().text
                };
                paint_icon(p, pos2(row.left() + 16.0, row.center().y), op, ink, 0.8);
                p.text(pos2(row.left() + 34.0, row.center().y), egui::Align2::LEFT_CENTER, name, egui::FontId::proportional(14.0), ink);
                if rr.clicked() {
                    pick = Some(op);
                }
            }
        });
    });
    if let Some(op) = pick {
        // the picked operation becomes the one the button shows (SetCurrentAction 0x1008a1e3c)
        app.combine_current = op;
        app.combine_menu_open = false;
        match op {
            Some(op) => app.combine_selection(op),
            None => app.open_combine_assistant(),
        }
    }
    // close on a press outside both the menu and its button (the menu's rows cover its area, so
    // the area itself never reports a hover: test the pointer position instead)
    let (menu_rect, button_rect) = (area.response.rect, resp.rect);
    let clicked_elsewhere = ctx.input(|i| i.pointer.any_pressed() && i.pointer.interact_pos().is_some_and(|p| !menu_rect.contains(p) && !button_rect.contains(p)));
    if clicked_elsewhere || ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
        app.combine_menu_open = false;
    }
}

/// Regular n-gon outline oriented like the original's polygon tool (vertices at (i + 0.5)·2π/n,
/// see model::polygon_box_pts), radius `r` in screen units.
fn ngon_pts(c: Pos2, n: usize, r: f32) -> Vec<Pos2> {
    (0..n)
        .map(|i| {
            let a = (i as f32 + 0.5) * std::f32::consts::TAU / n as f32;
            pos2(c.x + r * a.sin(), c.y + r * a.cos())
        })
        .collect()
}

/// A tool's line icon centred on `c`; `k` scales it (1.0 = tool bar size).
fn paint_tool_icon(p: &egui::Painter, c: Pos2, t: Tool, col: Color32, k: f32) {
    let st = Stroke::new(1.8 * k.max(0.8), col);
    let o = |x: f32, y: f32| pos2(c.x + x * k, c.y + y * k);
    match t {
        Tool::Select => {
            let pts = vec![o(-6.0, -10.0), o(6.0, 2.0), o(1.0, 2.5), o(-6.0, 8.0)];
            p.add(egui::Shape::convex_polygon(pts, col, Stroke::NONE));
            p.line_segment([o(0.5, 2.0), o(4.0, 9.0)], Stroke::new(2.5, col));
        }
        Tool::Line => {
            p.line_segment([o(-8.0, 8.0), o(7.0, -7.0)], st);
            p.circle_filled(o(-8.0, 8.0), 2.5, ACCENT);
            p.circle_filled(o(7.0, -7.0), 2.5, ACCENT);
        }
        Tool::Rect => {
            p.rect_stroke(Rect::from_center_size(c, vec2(18.0, 14.0) * k), 1.0, st, StrokeKind::Middle);
        }
        Tool::Ellipse => {
            p.circle_stroke(c, 8.5 * k, st);
        }
        Tool::Polygon => {
            p.add(egui::Shape::closed_line(ngon_pts(c, 6, 9.0 * k), st));
        }
        Tool::Text => {
            p.text(c, egui::Align2::CENTER_CENTER, "A", egui::FontId::proportional(21.0 * k), col);
        }
        Tool::Barcode => {
            // a small QR-like square: three finder corners and a few modules
            let m = 3.0 * k;
            let o0 = c - vec2(9.0, 9.0) * k;
            for (x, y) in [(0.0, 0.0), (4.0, 0.0), (0.0, 4.0)] {
                let tl = o0 + vec2(x * m, y * m);
                p.rect_stroke(Rect::from_min_size(tl, vec2(2.0 * m, 2.0 * m)), 0.0, Stroke::new(1.3 * k, col), StrokeKind::Inside);
            }
            for (x, y) in [(4.0, 4.0), (5.0, 3.0), (3.0, 5.0), (5.0, 5.0), (3.0, 3.0)] {
                p.rect_filled(Rect::from_min_size(o0 + vec2(x * m, y * m), vec2(m * 0.9, m * 0.9)), 0.0, col);
            }
        }
        Tool::Nodes => {
            p.add(egui::Shape::closed_line(ngon_pts(c, 5, 8.0 * k), st));
            for q in ngon_pts(c, 5, 8.0 * k) {
                p.rect_filled(Rect::from_center_size(q, vec2(3.5, 3.5) * k), 0.0, col);
            }
        }
        Tool::Warp => {
            p.rect_stroke(Rect::from_center_size(c, vec2(16.0, 16.0) * k), 0.0, st, StrokeKind::Middle);
            p.line_segment([o(-8.0, 0.0), o(8.0, 0.0)], Stroke::new(1.0, col));
            p.line_segment([o(0.0, -8.0), o(0.0, 8.0)], Stroke::new(1.0, col));
        }
        Tool::TwoPoint => {
            p.circle_stroke(o(-6.0, 6.0), 2.5 * k, st);
            p.circle_stroke(o(6.0, -6.0), 2.5 * k, st);
            p.line_segment([o(-6.0, 6.0), o(6.0, -6.0)], Stroke::new(1.0, col));
        }
        Tool::Tangent => {
            p.line_segment([o(-10.0, 9.0), o(10.0, 9.0)], st);
            p.line_segment([o(-10.0, 9.0), o(4.0, -10.0)], st);
            p.circle_stroke(o(-1.0, 3.5), 5.0 * k, st);
        }
        Tool::Trim => {
            // scissors: two finger rings and crossing blades
            p.circle_stroke(o(-6.0, 5.0), 3.0 * k, st);
            p.circle_stroke(o(-6.0, -5.0), 3.0 * k, st);
            p.line_segment([o(-3.5, 3.5), o(9.0, -6.0)], st);
            p.line_segment([o(-3.5, -3.5), o(9.0, 6.0)], st);
        }
        Tool::Measure => {
            // ruler drawn diagonally with tick marks, like the original's ruler icon
            let (a, b) = (o(-10.0, 6.0), o(6.0, -10.0));
            let n = vec2(4.0, 4.0);
            p.add(egui::Shape::closed_line(vec![a, b, b + n, a + n], st));
            for k in 1..6 {
                let t = k as f32 / 6.0;
                let q = a + (b - a) * t;
                let l = if k % 2 == 0 { 3.0 } else { 1.8 };
                p.line_segment([q, q + n * (l / 4.0)], Stroke::new(1.2, col));
            }
        }
        Tool::PositionLaser => {
            p.circle_stroke(c, 7.0 * k, st);
            p.line_segment([o(-11.0, 0.0), o(11.0, 0.0)], Stroke::new(1.2, col));
            p.line_segment([o(0.0, -11.0), o(0.0, 11.0)], Stroke::new(1.2, col));
            p.circle_filled(c, 2.0 * k, Color32::from_rgb(90, 210, 110));
        }
        Tool::StartPoint => crate::shapetools::paint_icon(p, c, false, col, k),
        Tool::Fillet => crate::shapetools::paint_icon(p, c, true, col, k),
        Tool::Tabs => {
            p.rect_stroke(Rect::from_center_size(c, vec2(18.0, 14.0) * k), 1.0, st, StrokeKind::Middle);
            p.line_segment([o(-3.0, -7.0), o(3.0, -7.0)], Stroke::new(3.0, crate::theme::p().canvas_out));
            p.circle_filled(o(0.0, -7.0), 2.2, ACCENT);
        }
        Tool::Triangle | Tool::Pentagon | Tool::Octagon => {
            let n = t.fixed_sides().unwrap_or(3) as usize;
            let r = if n == 3 { 10.0 } else { 9.0 } * k;
            let cc = if n == 3 { c + vec2(0.0, 2.0 * k) } else { c };
            p.add(egui::Shape::closed_line(ngon_pts(cc, n, r), st));
        }
        Tool::Star | Tool::DualStar => {
            let middle = (t == Tool::DualStar).then_some(DUAL_STAR_MIDDLE);
            let pts: Vec<Pos2> = star_pts(STAR_POINTS, 10.0, 10.0, STAR_INNER, middle).into_iter().map(|q| o(q[0] as f32, -q[1] as f32 + 0.5)).collect();
            p.add(egui::Shape::closed_line(pts, st));
        }
    }
}

/// Offset tool button: a dashed shape with a rounded outline around it.
fn offset_icon(ui: &mut egui::Ui, active: bool, tip: &str) -> bool {
    let (rect, resp) = ui.allocate_exact_size(vec2(36.0, 34.0), Sense::click());
    let p = ui.painter();
    if active {
        p.rect_filled(rect, 6.0, Color32::from_rgb(120, 52, 18));
        p.rect_stroke(rect, 6.0, Stroke::new(1.0, ACCENT), StrokeKind::Inside);
    } else if resp.hovered() {
        p.rect_filled(rect, 4.0, crate::theme::p().btn_hover);
    }
    let c = rect.center();
    let col = if active { Color32::WHITE } else { crate::theme::p().icon };
    p.rect_stroke(Rect::from_center_size(c, vec2(22.0, 18.0)), 5.0, Stroke::new(1.6, col), StrokeKind::Middle);
    let inner = Rect::from_center_size(c, vec2(12.0, 8.0));
    p.extend(egui::Shape::dashed_line(&[inner.left_top(), inner.right_top(), inner.right_bottom(), inner.left_bottom(), inner.left_top()], Stroke::new(1.3, ACCENT), 2.0, 1.5));
    resp.on_hover_text(tip).clicked()
}

fn small_icon(ui: &mut egui::Ui, icon: &str, tip: &str) -> bool {
    ui.add(egui::Button::new(egui::RichText::new(icon).size(16.0)).min_size(vec2(36.0, 30.0)).frame_when_inactive(false)).on_hover_text(tip).clicked()
}

/// Mirror icon drawn with shapes: two triangles facing a dashed axis (no emoji font needed).
#[derive(Clone, Copy)]
enum ArrangeIcon {
    Group,
    Ungroup,
    Align(u8),
    Distribute(usize, bool),
    Together(usize),
    SameSize(usize),
    Nest,
}

/// Arrange buttons drawn with shapes (the original's "Arrange" toolbar).
fn arrange_icon(ui: &mut egui::Ui, kind: ArrangeIcon, tip: &str) -> bool {
    let (rect, resp) = ui.allocate_exact_size(vec2(28.0, 28.0), Sense::click());
    let p = ui.painter();
    if resp.hovered() {
        p.rect_filled(rect, 5.0, crate::theme::p().btn_hover);
    }
    let c = rect.center();
    let fg = crate::theme::p().icon;
    let st = Stroke::new(1.4, fg);
    let guide = Stroke::new(1.4, ACCENT);
    let r = |x0: f32, y0: f32, x1: f32, y1: f32| Rect::from_min_max(pos2(c.x + x0, c.y + y0), pos2(c.x + x1, c.y + y1));
    let bar = |x0: f32, y0: f32, x1: f32, y1: f32| {
        p.rect_filled(r(x0, y0, x1, y1), 1.0, fg);
    };
    let line = |a: [f32; 2], b: [f32; 2], s: Stroke| {
        p.line_segment([pos2(c.x + a[0], c.y + a[1]), pos2(c.x + b[0], c.y + b[1])], s);
    };
    match kind {
        ArrangeIcon::Group => {
            p.rect_stroke(r(-8.0, -8.0, 1.0, 1.0), 1.0, st, StrokeKind::Middle);
            p.rect_stroke(r(-1.0, -1.0, 8.0, 8.0), 1.0, st, StrokeKind::Middle);
            p.extend(egui::Shape::dashed_line(&[pos2(c.x - 10.0, c.y - 10.0), pos2(c.x + 10.0, c.y - 10.0), pos2(c.x + 10.0, c.y + 10.0), pos2(c.x - 10.0, c.y + 10.0), pos2(c.x - 10.0, c.y - 10.0)], guide, 2.0, 2.0));
        }
        ArrangeIcon::Ungroup => {
            p.rect_stroke(r(-10.0, -10.0, -2.0, -2.0), 1.0, st, StrokeKind::Middle);
            p.rect_stroke(r(2.0, 2.0, 10.0, 10.0), 1.0, st, StrokeKind::Middle);
            line([-2.0, 2.0], [2.0, -2.0], guide);
        }
        ArrangeIcon::Align(how) => match how {
            0 => {
                line([-9.0, -10.0], [-9.0, 10.0], guide);
                bar(-7.0, -7.0, 8.0, -2.0);
                bar(-7.0, 2.0, 3.0, 7.0);
            }
            1 => {
                line([9.0, -10.0], [9.0, 10.0], guide);
                bar(-8.0, -7.0, 7.0, -2.0);
                bar(-3.0, 2.0, 7.0, 7.0);
            }
            2 => {
                line([-10.0, -9.0], [10.0, -9.0], guide);
                bar(-7.0, -7.0, -2.0, 8.0);
                bar(2.0, -7.0, 7.0, 3.0);
            }
            3 => {
                line([-10.0, 9.0], [10.0, 9.0], guide);
                bar(-7.0, -8.0, -2.0, 7.0);
                bar(2.0, -3.0, 7.0, 7.0);
            }
            4 => {
                line([0.0, -10.0], [0.0, 10.0], guide);
                bar(-8.0, -7.0, 8.0, -2.0);
                bar(-5.0, 2.0, 5.0, 7.0);
            }
            5 => {
                line([-10.0, 0.0], [10.0, 0.0], guide);
                bar(-7.0, -8.0, -2.0, 8.0);
                bar(2.0, -5.0, 7.0, 5.0);
            }
            _ => {
                p.rect_stroke(r(-8.0, -8.0, 8.0, 8.0), 1.0, st, StrokeKind::Middle);
                p.rect_stroke(r(-4.0, -4.0, 4.0, 4.0), 1.0, st, StrokeKind::Middle);
                line([0.0, -11.0], [0.0, 11.0], guide);
                line([-11.0, 0.0], [11.0, 0.0], guide);
            }
        },
        ArrangeIcon::Distribute(axis, spaced) => {
            for k in [-1.0f32, 0.0, 1.0] {
                let o = k * 7.0;
                let (w, h) = if spaced { (2.5, 6.0) } else { (1.5, 7.0) };
                if axis == 0 {
                    bar(o - w, -h, o + w, h);
                } else {
                    bar(-h, o - w, h, o + w);
                }
            }
            if axis == 0 {
                line([-10.0, 10.0], [10.0, 10.0], guide);
            } else {
                line([10.0, -10.0], [10.0, 10.0], guide);
            }
        }
        ArrangeIcon::Together(axis) => {
            if axis == 0 {
                bar(-9.0, -5.0, -1.0, 5.0);
                bar(1.0, -5.0, 9.0, 5.0);
                line([-11.0, 8.0], [-3.0, 8.0], guide);
                line([11.0, 8.0], [3.0, 8.0], guide);
            } else {
                bar(-5.0, -9.0, 5.0, -1.0);
                bar(-5.0, 1.0, 5.0, 9.0);
                line([8.0, -11.0], [8.0, -3.0], guide);
                line([8.0, 11.0], [8.0, 3.0], guide);
            }
        }
        ArrangeIcon::SameSize(axis) => {
            // two objects of different size with an orange measure across the matching side
            if axis == 0 {
                p.rect_stroke(r(-9.0, -9.0, 9.0, -3.0), 1.0, st, StrokeKind::Inside);
                p.rect_stroke(r(-9.0, 0.0, 9.0, 9.0), 1.0, st, StrokeKind::Inside);
                line([-11.0, -11.0], [-11.0, 11.0], guide);
                line([11.0, -11.0], [11.0, 11.0], guide);
            } else {
                p.rect_stroke(r(-9.0, -9.0, -3.0, 9.0), 1.0, st, StrokeKind::Inside);
                p.rect_stroke(r(0.0, -9.0, 9.0, 9.0), 1.0, st, StrokeKind::Inside);
                line([-11.0, -11.0], [11.0, -11.0], guide);
                line([-11.0, 11.0], [11.0, 11.0], guide);
            }
        }
        ArrangeIcon::Nest => {
            // parts packed inside a dashed target (picture 45)
            p.extend(egui::Shape::dashed_line(&[pos2(c.x - 10.0, c.y - 10.0), pos2(c.x + 10.0, c.y - 10.0), pos2(c.x + 10.0, c.y + 10.0), pos2(c.x - 10.0, c.y + 10.0), pos2(c.x - 10.0, c.y - 10.0)], guide, 2.0, 2.0));
            let tri = |a: [f32; 2], b: [f32; 2], d: [f32; 2]| egui::Shape::convex_polygon(vec![pos2(c.x + a[0], c.y + a[1]), pos2(c.x + b[0], c.y + b[1]), pos2(c.x + d[0], c.y + d[1])], fg, Stroke::NONE);
            p.add(tri([-7.5, -7.5], [-1.0, -7.5], [-7.5, -1.0]));
            p.add(tri([-7.5, 7.5], [-1.0, 7.5], [-7.5, 1.0]));
            p.add(egui::Shape::convex_polygon(vec![pos2(c.x + 4.0, c.y - 7.5), pos2(c.x + 7.5, c.y + 7.5), pos2(c.x + 0.5, c.y + 7.5)], Color32::TRANSPARENT, st));
        }
    }
    resp.on_hover_text(tip).clicked()
}

fn arrange_toolbar(app: &mut RayEtch, ui: &mut egui::Ui) {
    ui.spacing_mut().item_spacing.x = 2.0;
    let shown = app.prefs.shown.clone();
    if shown.arrange {
        if gated(app, ui, "group", |ui| arrange_icon(ui, ArrangeIcon::Group, tr("Raggruppa (⌘G)"))) {
            app.group();
        }
        if gated(app, ui, "ungroup", |ui| arrange_icon(ui, ArrangeIcon::Ungroup, tr("Separa (⇧⌘G)"))) {
            app.ungroup();
        }
        ui.add(egui::Separator::default().spacing(4.0));
        let aligns = [
            (0u8, tr("Allinea a sinistra (all'ultimo selezionato)")),
            (4, tr("Allinea centri orizzontali")),
            (1, tr("Allinea a destra")),
            (2, tr("Allinea in alto")),
            (5, tr("Allinea centri verticali")),
            (3, tr("Allinea in basso")),
            (6, tr("Allinea centri")),
        ];
        if app.prefs.beginner_mode {
            // "Modalità principiante": one button opens the align window (Align Tools Helper)
            if gated(app, ui, "align_0", |ui| arrange_icon(ui, ArrangeIcon::Align(0), tr("Strumenti di allineamento: prova ogni allineamento prima di confermarlo"))) {
                crate::beginner::open_align(app);
            }
        } else {
            for (how, tip) in aligns {
                if gated(app, ui, "align_0", |ui| arrange_icon(ui, ArrangeIcon::Align(how), tip)) {
                    app.align(how);
                }
            }
        }
        ui.add(egui::Separator::default().spacing(4.0));
    }
    if shown.distribute {
        // "Modalità principiante": the distribute tools are hidden
        if !app.prefs.beginner_mode {
            if gated(app, ui, "dist_h_spaced", |ui| arrange_icon(ui, ArrangeIcon::Distribute(0, true), tr("Distribuisci spaziatura orizzontale"))) {
                app.distribute(0, true);
            }
            if gated(app, ui, "dist_v_spaced", |ui| arrange_icon(ui, ArrangeIcon::Distribute(1, true), tr("Distribuisci spaziatura verticale"))) {
                app.distribute(1, true);
            }
            if gated(app, ui, "dist_h_centered", |ui| arrange_icon(ui, ArrangeIcon::Distribute(0, false), tr("Distribuisci centri orizzontali"))) {
                app.distribute(0, false);
            }
            if gated(app, ui, "dist_v_centered", |ui| arrange_icon(ui, ArrangeIcon::Distribute(1, false), tr("Distribuisci centri verticali"))) {
                app.distribute(1, false);
            }
            ui.add(egui::Separator::default().spacing(4.0));
            if gated(app, ui, "together_h", |ui| arrange_icon(ui, ArrangeIcon::Together(0), tr("Avvicina orizzontalmente"))) {
                app.move_together(0);
            }
            if gated(app, ui, "together_v", |ui| arrange_icon(ui, ArrangeIcon::Together(1), tr("Avvicina verticalmente"))) {
                app.move_together(1);
            }
        }
        ui.add(egui::Separator::default().spacing(4.0));
        // Shift keeps the proportions (queryKeyboardModifiers & ShiftModifier in 0x100715fac)
        let shift = ui.input(|i| i.modifiers.shift);
        if gated(app, ui, "same_w", |ui| arrange_icon(ui, ArrangeIcon::SameSize(0), tr("Stessa larghezza (dell'ultimo selezionato; Maiusc: in proporzione)"))) {
            app.make_same_size(0, shift);
        }
        if gated(app, ui, "same_h", |ui| arrange_icon(ui, ArrangeIcon::SameSize(1), tr("Stessa altezza (dell'ultimo selezionato; Maiusc: in proporzione)"))) {
            app.make_same_size(1, shift);
        }
        ui.add(egui::Separator::default().spacing(4.0));
        if gated(app, ui, "nest", |ui| arrange_icon(ui, ArrangeIcon::Nest, tr("Incorpora selezione nella destinazione (⇧⌘N)"))) {
            app.open_nest_dialog();
        }
        move_button(app, ui);
    }
}

fn mirror_icon(ui: &mut egui::Ui, vertical: bool, size: egui::Vec2, tip: &str) -> bool {
    let (rect, resp) = ui.allocate_exact_size(size, Sense::click());
    let p = ui.painter();
    if resp.hovered() {
        p.rect_filled(rect, 4.0, crate::theme::p().btn_hover);
    }
    let c = rect.center();
    let col = crate::theme::p().icon;
    let tri = |a: [f32; 2], b: [f32; 2], d: [f32; 2], fill: Color32| {
        let m = |q: [f32; 2]| if vertical { pos2(c.x + q[1], c.y + q[0]) } else { pos2(c.x + q[0], c.y + q[1]) };
        egui::Shape::convex_polygon(vec![m(a), m(b), m(d)], fill, Stroke::new(1.2, col))
    };
    p.add(tri([-2.5, -7.0], [-2.5, 7.0], [-10.0, 7.0], col));
    p.add(tri([2.5, -7.0], [2.5, 7.0], [10.0, 7.0], Color32::TRANSPARENT));
    let (a, b) = if vertical { (pos2(c.x - 10.0, c.y), pos2(c.x + 10.0, c.y)) } else { (pos2(c.x, c.y - 10.0), pos2(c.x, c.y + 10.0)) };
    p.extend(egui::Shape::dashed_line(&[a, b], Stroke::new(1.0, ACCENT), 2.0, 2.0));
    resp.on_hover_text(tip).clicked()
}

pub fn tool_bar(app: &mut RayEtch, ui: &mut egui::Ui) {
    // Finestra: Strumenti di creazione, Modificatori, Docking; nothing shown, no bar
    let shown = app.prefs.shown.clone();
    if !shown.creation && !shown.modifiers && !(shown.docking && !app.prefs.beginner_mode) {
        app.tools_rect = None;
        return;
    }
    let tools = egui::Panel::left("tools").resizable(false).exact_size(54.0).frame(theme::bar_frame(crate::theme::p().bg).inner_margin(egui::Margin::symmetric(8, 8))).show(ui, |ui| {
        // a short window: the bar scrolls instead of cutting its last buttons off
        egui::ScrollArea::vertical().id_salt("tools_scroll").scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden).show(ui, |ui| {
        ui.vertical_centered(|ui| {
            ui.spacing_mut().item_spacing.y = 4.0;
            for t in [Tool::Select, Tool::Line, Tool::Rect, Tool::Nodes, Tool::Trim, Tool::Text, Tool::Barcode, Tool::Measure, Tool::PositionLaser, Tool::Tabs] {
                if !shown.creation {
                    break;
                }
                if t == Tool::Rect {
                    shapes_button(app, ui);
                    continue;
                }
                // "Modalità principiante": no Aggiungi linguette
                if t == Tool::Tabs && app.prefs.beginner_mode {
                    continue;
                }
                if tool_button(ui, t, app.tool == t).clicked() {
                    app.tool = t;
                    app.line_pts.clear();
                }
            }
            // the start point and corner tools (pictures 42-43)
            if shown.creation {
                ui.separator();
                for (t, fillet) in [(Tool::StartPoint, false), (Tool::Fillet, true)] {
                    // "Modalità principiante": no start point tool
                    if t == Tool::StartPoint && app.prefs.beginner_mode {
                        continue;
                    }
                    let active = app.tool == t;
                    let (rect, resp) = ui.allocate_exact_size(vec2(36.0, 34.0), Sense::click());
                    let p = ui.painter();
                    if active {
                        p.rect_filled(rect, 6.0, Color32::from_rgb(120, 52, 18));
                        p.rect_stroke(rect, 6.0, Stroke::new(1.0, ACCENT), StrokeKind::Inside);
                    } else if resp.hovered() {
                        p.rect_filled(rect, 4.0, crate::theme::p().btn_hover);
                    }
                    crate::shapetools::paint_icon(p, rect.center(), fillet, if active { Color32::WHITE } else { crate::theme::p().icon }, 1.0);
                    let tip = if fillet {
                        tr("Fai clic sugli angoli per arrotondarli (su un angolo arrotondato: con lo stesso raggio torna com'era, con un altro raggio cambia)")
                    } else {
                        tr("Imposta il punto iniziale della forma (⇧ + Fai clic per invertire la direzione, ⌘ + Fai clic per ripristinare il valore predefinito)")
                    };
                    if resp.on_hover_text(tip).clicked() {
                        app.tool = t;
                    }
                    if fillet && active {
                        ui.label(egui::RichText::new(tr("Raggio:")).size(11.0).color(crate::theme::p().text_dim));
                        ui.add_sized(vec2(44.0, 20.0), crate::i18n::dv(&mut app.fillet_radius).speed(0.1).range(0.01..=1000.0).max_decimals(2));
                    }
                }
            }
            if shown.creation && shown.modifiers {
                ui.separator();
            }
            let offset_open = app.offset_open;
            if shown.modifiers {
            if gated(app, ui, "offset", |ui| offset_icon(ui, offset_open, tr("Offset (crea un contorno a distanza dalle forme selezionate)"))) {
                app.open_offset();
            }
            combine_button(app, ui);
            if gated(app, ui, "rot_cw", |ui| small_icon(ui, "⟳", tr("Ruota 90° in senso orario"))) {
                app.rotate_sel(-90.0);
            }
            }
            // mirror and align live in the top bar only (the person asked to drop the copies here)
        });
        });
    });
    // where the bar is, so the node toolbar can float beside it
    app.tools_rect = Some(tools.response.rect);
}

// ---------------------------------------------------------------- right docks

/// Third-party components shown on the About page with their licences (from `cargo metadata`).
const THIRD_PARTY: &[(&str, &str, &str)] = &[
    ("egui / eframe", "MIT OR Apache-2.0", "https://github.com/emilk/egui"),
    ("resvg / usvg", "Apache-2.0 OR MIT", "https://github.com/linebender/resvg"),
    ("image", "MIT OR Apache-2.0", "https://github.com/image-rs/image"),
    ("serialport", "MPL-2.0", "https://github.com/serialport/serialport-rs"),
    ("ttf-parser", "MIT OR Apache-2.0", "https://github.com/harfbuzz/ttf-parser"),
    ("iOverlay", "MIT OR Apache-2.0", "https://github.com/iShape-Rust/iOverlay"),
    ("roxmltree", "MIT OR Apache-2.0", "https://github.com/RazrFalcon/roxmltree"),
    ("flate2", "MIT OR Apache-2.0", "https://github.com/rust-lang/flate2-rs"),
    ("zip", "MIT", "https://github.com/zip-rs/zip2"),
    ("muda", "Apache-2.0 OR MIT", "https://github.com/tauri-apps/muda"),
    ("rfd", "MIT", "https://github.com/PolyMeilex/rfd"),
    ("serde / serde_json", "MIT OR Apache-2.0", "https://github.com/serde-rs/serde"),
    ("sys-locale", "MIT OR Apache-2.0", "https://github.com/1Password/sys-locale"),
    ("epaint default fonts", "(MIT OR Apache-2.0) AND OFL-1.1 AND Ubuntu-font-1.0", "https://github.com/emilk/egui"),
];

/// Right options panel width (px): drag its left edge between these limits.
pub const RIGHT_WIDTH_DEFAULT: f32 = 512.0;
pub const RIGHT_WIDTH_MIN: f32 = 380.0;
pub const RIGHT_WIDTH_MAX: f32 = 1100.0;

pub fn right_panel(app: &mut RayEtch, ui: &mut egui::Ui) {
    // Finestra: F12 hides the side panels; with none of them shown there is no panel
    let tabs = crate::windowmenu::visible_tabs(app);
    if !app.prefs.shown.side_panels || (!app.prefs.shown.cuts && tabs.is_empty()) {
        return;
    }
    if !tabs.is_empty() && !tabs.contains(&app.right_tab) {
        app.right_tab = tabs[0];
    }
    let max_w = RIGHT_WIDTH_MAX.min((ui.available_width() - 260.0).max(RIGHT_WIDTH_MIN));
    let panel = egui::Panel::right("docks").resizable(true);
    // Reset to Default Layout (ResetWindowLayout 0x100c43d24 → ResetRightDockLayout 0x100c3f600
    // restores the dock state saved at start-up): force the default width for one frame.
    let panel = if std::mem::take(&mut app.reset_layout) {
        app.right_tab = RightTab::Laser;
        // "Reimposta layout predefinito": every bar and panel back
        app.prefs.shown = Default::default();
        if app.screenshot.is_none() {
            app.prefs.save();
        }
        crate::prefs::set_current(&app.prefs);
        app.menu_dirty = true;
        panel.exact_size(RIGHT_WIDTH_DEFAULT.min(max_w))
    } else {
        panel.default_size(app.right_width.min(max_w)).size_range(RIGHT_WIDTH_MIN..=max_w)
    };
    let resp = panel
        .frame(egui::Frame::new().fill(crate::theme::p().panel).stroke(Stroke::new(1.0, crate::theme::p().line)))
        .show(ui, |ui| {
        if app.prefs.shown.cuts {
            cuts_dock(app, ui);
            ui.add_space(6.0);
        }
        if tabs.is_empty() {
            return;
        }
        theme::dock_header(ui, match app.right_tab {
            RightTab::Laser => tr("Laser"),
            RightTab::Library => tr("Libreria dei materiali"),
            RightTab::Move => tr("Sposta"),
            RightTab::Console => tr("Console"),
            RightTab::Shape => tr("Proprietà forma"),
            RightTab::VarText => tr("Testo variabile"),
            RightTab::Cameras => tr("Telecamere/Sovrapposizioni"),
            RightTab::CameraPnc => tr("Telecamera Stampa e taglia (Labs)"),
            RightTab::Files => tr("Elenco file"),
            RightTab::Macros => tr("Macro"),
        });
        egui::Frame::new().inner_margin(egui::Margin::symmetric(10, 6)).show(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                for (t, l) in [(RightTab::Laser, tr("Laser")), (RightTab::Library, tr("Libreria dei materiali")), (RightTab::Move, tr("Sposta")), (RightTab::Console, tr("Console")), (RightTab::Shape, tr("Forma")), (RightTab::VarText, tr("Testo variabile")), (RightTab::Cameras, tr("Telecamere")), (RightTab::CameraPnc, tr("Stampa e taglia")), (RightTab::Files, tr("Elenco file")), (RightTab::Macros, tr("Macro"))] {
                    if !tabs.contains(&t) {
                        continue;
                    }
                    ui.selectable_value(&mut app.right_tab, t, l);
                }
            });
            ui.separator();
            egui::ScrollArea::vertical().id_salt("dock_scroll").show(ui, |ui| match app.right_tab {
                RightTab::Laser => laser_tab(app, ui),
                RightTab::Library => crate::material_lib::library_tab(app, ui),
                RightTab::Move => move_tab(app, ui),
                RightTab::Console => console_tab(app, ui),
                RightTab::Shape => shape_tab(app, ui),
                RightTab::VarText => crate::vartext::panel(app, ui),
                RightTab::Cameras => crate::camera_ui::panel(app, ui),
                RightTab::CameraPnc => crate::camera_pnc::panel(app, ui),
                RightTab::Files => crate::filelist::panel(app, ui),
                RightTab::Macros => crate::macros::panel(app, ui),
            });
        });
    });
    // remember the width once the person lets go of the edge
    let w = resp.response.rect.width();
    if (w - app.right_width).abs() > 0.5 && !ui.ctx().input(|i| i.pointer.any_down()) {
        app.right_width = w;
        // a --screenshot check never changes the person's own layout
        if app.screenshot.is_none() {
            crate::i18n::save_json("panel_width.json", &w);
        }
    }
}

fn cuts_dock(app: &mut RayEtch, ui: &mut egui::Ui) {
    theme::dock_header(ui, tr("Tagli / Livelli"));
    let frame_nr = ui.ctx().cumulative_frame_nr();
    egui::Frame::new().inner_margin(egui::Margin::symmetric(10, 6)).show(ui, |ui| {
        for l in app.doc.used_layers() {
            app.doc.lock_cut_mode(l);
        }
        // a layer with pictures and vectors gives two rows of the same colour (Image, then lines)
        let used = app.doc.cut_rows();
        // the person's request: when the canvas selection changes, select the row of the last selected
        // object's layer (the original only keeps the previous row: UpdateCutList 0x100c993a8)
        if app.selection != app.row_follows {
            app.row_follows = app.selection.clone();
            if let Some(row) = app.selection.last().and_then(|id| app.doc.shapes.iter().find(|s| s.id == *id)).map(|s| app.doc.row_of(s)) {
                app.selected_row = Some(row);
            }
        }
        if app.selected_row.is_none_or(|r| !used.contains(&r)) {
            app.selected_row = used.first().copied();
        }
        let sel_grid_row = app.selected_row.and_then(|r| used.iter().position(|&l| l == r)).map(|i| i + 1);
        ui.horizontal(|ui| {
            let table_w = (ui.available_width() - 56.0).max(200.0);
            egui::Frame::new().fill(crate::theme::p().field).corner_radius(4).inner_margin(egui::Margin::same(4)).show(ui, |ui| {
                ui.set_width(table_w - 8.0);
                ui.set_max_width(table_w - 8.0);
                ui.set_min_height(190.0);
                ui.vertical(|ui| egui::ScrollArea::both().id_salt("cuts").max_height(190.0).max_width(table_w - 8.0).auto_shrink([false, false]).show(ui, |ui| {
                    egui::Grid::new("cuts_grid")
                        .num_columns(7)
                        .with_row_color(move |row, style| {
                            if Some(row) == sel_grid_row {
                                Some(crate::theme::p().row_selected)
                            } else if row % 2 == 1 {
                                Some(style.visuals.faint_bg_color)
                            } else {
                                None
                            }
                        })
                        .spacing(vec2(12.0, 4.0))
                        .show(ui, |ui| {
                        for h in ["#", tr("Livello"), tr("Modalità"), if speed_mm_s() { tr("Vel./Pot. (mm/s / %)") } else { tr("Vel./Pot. (mm/min / %)") }, tr("Risultato"), tr("Mostra"), tr("Aria")] {
                            ui.label(egui::RichText::new(h).color(crate::theme::p().text_dim).strong());
                        }
                        ui.end_row();
                        for &row in &used {
                            let l = crate::model::row_layer(row);
                            let selected = app.selected_row == Some(row);
                            // the whole row is tinted (ROW_SELECTED) instead of an orange box per cell
                            let cell = |ui: &mut egui::Ui, text: String| {
                                let t = egui::RichText::new(text).color(if selected { crate::theme::p().row_selected_text } else { crate::theme::p().text });
                                ui.add(egui::Label::new(t).selectable(false).sense(Sense::click()))
                            };
                            let r1 = cell(ui, layer_name(l).to_string());
                            let (rect, r2) = ui.allocate_exact_size(vec2(46.0, 16.0), Sense::click());
                            ui.painter().rect_filled(rect, 3.0, layer_color(l));
                            let cs = app.doc.row_cut(row);
                            let r3 = cell(ui, mode_it(cs.mode).to_string());
                            let r4 = cell(ui, format!("{:.0} / {:.0}", speed_value(cs.speed), cs.max_power));
                            let (mut o, mut s, mut a) = (cs.output, cs.show, cs.air);
                            let mut ch = false;
                            ch |= switch(ui, &mut o, "").changed();
                            ch |= switch(ui, &mut s, "").changed();
                            ch |= switch(ui, &mut a, "").changed();
                            ui.end_row();
                            if ch {
                                app.checkpoint_now();
                                let cs = app.doc.row_cut_mut(row);
                                cs.output = o;
                                cs.show = s;
                                cs.air = a;
                            }
                            for r in [&r1, &r2, &r3, &r4] {
                                if r.clicked() {
                                    app.selected_row = Some(row);
                                }
                                if r.double_clicked() {
                                    app.editor_layer = Some(row);
                                }
                            }
                        }
                    });
                    if used.is_empty() {
                        ui.add_space(40.0);
                        ui.vertical_centered(|ui| {
                            ui.label(egui::RichText::new(tr("Disegna o importa qualcosa:\ni livelli compaiono qui.")).color(crate::theme::p().text_dim));
                        });
                    }
                }));
            });
            ui.vertical(|ui| {
                if crate::icons::button(ui, crate::icons::Ic::Arrow(0, -1), vec2(32.0, 26.0), 14.0, tr("Sposta su il livello selezionato")) {
                    move_layer(app, -1);
                }
                if crate::icons::button(ui, crate::icons::Ic::Arrow(0, 1), vec2(32.0, 26.0), 14.0, tr("Sposta giù il livello selezionato")) {
                    move_layer(app, 1);
                }
                ui.add_space(10.0);
                if crate::icons::button(ui, crate::icons::Ic::Trash, vec2(32.0, 26.0), 15.0, tr("Elimina il livello selezionato e il suo contenuto")) {
                    if let Some(row) = app.selected_row {
                        app.checkpoint_now();
                        let gone: Vec<u64> = app.doc.shapes.iter().filter(|s| app.doc.row_of(s) == row).map(|s| s.id).collect();
                        app.doc.shapes.retain(|s| !gone.contains(&s.id));
                        app.selection.clear();
                    }
                }
                ui.add_space(10.0);
                if crate::icons::button(ui, crate::icons::Ic::Pencil, vec2(32.0, 26.0), 15.0, tr("Modifica impostazioni di taglio")) {
                    app.editor_layer = app.selected_row;
                }
            });
        });
        ui.add_space(6.0);
        let Some(row) = app.selected_row else {
            quick_edit_disabled(ui);
            return;
        };
        let l = crate::model::row_layer(row);
        let mut cs = app.doc.row_cut(row).clone();
        let mut changed = false;
        egui::Grid::new("quick").num_columns(4).spacing(vec2(10.0, 4.0)).show(ui, |ui| {
            ui.label(tr("Colore livello"));
            let (rect, _) = ui.allocate_exact_size(vec2(90.0, 18.0), Sense::hover());
            ui.painter().rect_filled(rect, 3.0, layer_color(l));
            ui.label(speed_label());
            changed |= speed_field(ui, &mut cs.speed, 0, None).changed();
            ui.end_row();
            ui.label(tr("Numero passaggi"));
            changed |= ui.add(crate::i18n::dv(&mut cs.passes).range(1..=100)).changed();
            ui.label(tr("Potenza massima (%)"));
            changed |= ui.add(crate::i18n::dv(&mut cs.max_power).speed(0.5).range(0.0..=100.0).max_decimals(2)).changed();
            ui.end_row();
            ui.label(tr("Intervallo (mm)"));
            changed |= ui.add_enabled(cs.mode != CutMode::Line, crate::i18n::dv(&mut cs.interval).speed(0.005).range(0.01..=5.0).max_decimals(3)).changed();
            let min_on = app.doc.device.min_power_used(&cs);
            if !min_on && cs.mode != CutMode::Image {
                cs.min_power = cs.max_power;
            }
            ui.add_enabled(min_on, egui::Label::new(tr("Potenza min. (%)")));
            changed |= ui
                .add_enabled(min_on, crate::i18n::dv(&mut cs.min_power).speed(0.5).range(0.0..=100.0).max_decimals(2))
                .on_disabled_hover_text(tr("La potenza minima serve solo alle immagini in Scala di grigi o Pass-through: le altre modalità incidono alla potenza massima."))
                .changed();
            ui.end_row();
            ui.label(tr("Modalità"));
            changed |= mode_combo(ui, "quick_mode", &mut cs, app.doc.row_art(row), None);
            ui.end_row();
        });
        if ui.button(tr("Altre impostazioni…")).clicked() {
            app.editor_layer = Some(row);
        }
        if changed {
            if cs.min_power > cs.max_power {
                cs.min_power = cs.max_power;
            }
            app.checkpoint(frame_nr);
            *app.doc.row_cut_mut(row) = cs;
        }
    });
}

fn quick_edit_disabled(ui: &mut egui::Ui) {
    ui.add_enabled_ui(false, |ui| {
        egui::Grid::new("quick_off").num_columns(4).spacing(vec2(10.0, 4.0)).show(ui, |ui| {
            let mut z = 0.0;
            let mut one = 1u32;
            let mut iv = 0.1;
            ui.label(tr("Colore livello"));
            ui.label("");
            ui.label(speed_label());
            ui.add(crate::i18n::dv(&mut z));
            ui.end_row();
            ui.label(tr("Numero passaggi"));
            ui.add(crate::i18n::dv(&mut one));
            ui.label(tr("Potenza massima (%)"));
            ui.add(crate::i18n::dv(&mut z));
            ui.end_row();
            ui.label(tr("Intervallo (mm)"));
            ui.add(crate::i18n::dv(&mut iv));
            ui.label(tr("Potenza min. (%)"));
            ui.add(crate::i18n::dv(&mut z));
            ui.end_row();
            // the same rows as with a layer picked, so the dock keeps its height when the first
            // layer appears (the person's request: adding layers must not stretch the panel)
            ui.label(tr("Modalità"));
            egui::ComboBox::from_id_salt("quick_mode_off").selected_text(mode_it(CutMode::Line)).show_ui(ui, |_| {});
            ui.end_row();
        });
        let _ = ui.button(tr("Altre impostazioni…"));
    });
}

fn move_layer(app: &mut RayEtch, dir: i32) {
    let Some(l) = app.selected_row.map(crate::model::row_layer) else { return };
    let mut order = app.doc.used_layers();
    let Some(i) = order.iter().position(|x| *x == l) else { return };
    let j = i as i32 + dir;
    if j < 0 || j as usize >= order.len() {
        return;
    }
    app.checkpoint_now();
    order.swap(i, j as usize);
    let rest: Vec<usize> = app.doc.layer_order.iter().copied().filter(|x| !order.contains(x)).collect();
    order.extend(rest);
    app.doc.layer_order = order;
}

fn big_icon_button(ui: &mut egui::Ui, ic: crate::icons::Ic, text: &str, fill: Option<Color32>, w: f32) -> bool {
    crate::icons::text_button(ui, ic, text, vec2(w, 30.0), fill, 15.0, text)
}

fn big_button(ui: &mut egui::Ui, text: &str, fill: Option<Color32>, w: f32) -> bool {
    // fixed size: long translations are shortened with "…" instead of widening the panel
    // coloured buttons (Avvia, Ferma) keep white text in both themes
    let rt = egui::RichText::new(text).size(14.0);
    let rt = if fill.is_some() { rt.color(Color32::WHITE) } else { rt };
    let mut b = egui::Button::new(rt).truncate();
    if let Some(f) = fill {
        b = b.fill(f);
    }
    ui.add_sized(vec2(w, 30.0), b).on_hover_text(text).clicked()
}

fn laser_tab(app: &mut RayEtch, ui: &mut egui::Ui) {
    let w = (ui.available_width() - 16.0) / 3.0;
    ui.horizontal(|ui| {
        if always(app, ui, "start", |ui| big_button(ui, tr("Avvia"), Some(Color32::from_rgb(170, 70, 20)), w)) {
            app.start_job();
            // "Non lasciare che il pulsante Start mantenga il focus sulla tastiera": a later
            // Space or Enter must not start the job again
            if app.prefs.start_button_no_focus {
                ui.memory_mut(|m| {
                    if let Some(id) = m.focused() {
                        m.surrender_focus(id);
                    }
                });
            }
        }
        let pause_label = if app.paused { tr("Riprendi") } else { tr("Pausa") };
        if always(app, ui, "pause", |ui| big_button(ui, pause_label, None, w)) && app.can("pause") {
            if app.paused {
                app.laser.send(crate::laser::Cmd::Realtime(b'~'));
            } else {
                app.laser.send(crate::laser::Cmd::Realtime(b'!'));
            }
            app.paused = !app.paused;
        }
        if always(app, ui, "stop", |ui| big_button(ui, tr("Ferma"), Some(Color32::from_rgb(120, 30, 30)), w)) && app.can("stop") {
            app.laser.send(crate::laser::Cmd::StopJob);
            app.paused = false;
        }
    });
    let w2 = (3.0 * w + 8.0) / 2.0;
    ui.horizontal(|ui| {
        if always(app, ui, "frame", |ui| big_icon_button(ui, crate::icons::Ic::Frame, tr("Inquadra"), None, w2)) {
            app.frame_job();
        }
        if always(app, ui, "frame_outline", |ui| big_icon_button(ui, crate::icons::Ic::FrameOutline, tr("Inquadra forme"), None, w2)) {
            app.frame_outline_job();
        }
    });
    let beginner = app.prefs.beginner_mode;
    ui.horizontal(|ui| {
        // "Modalità principiante": no Salva / Esegui file macchina
        if !beginner && always(app, ui, "export_gcode", |ui| big_icon_button(ui, crate::icons::Ic::Save, tr("Salva G-code"), None, w)) {
            app.save_gcode();
        }
        if !beginner && always(app, ui, "run_gcode", |ui| big_button(ui, tr("Esegui G-code"), None, w)) {
            app.run_gcode_file();
        }
        if always(app, ui, "preview", |ui| big_icon_button(ui, crate::icons::Ic::Monitor, tr("Anteprima"), None, if beginner { 3.0 * w + 8.0 } else { w })) {
            app.open_preview();
        }
    });
    ui.horizontal(|ui| {
        if always(app, ui, "home", |ui| big_icon_button(ui, crate::icons::Ic::Home, tr("Home"), None, w2)) {
            app.send_lines(vec![crate::gcode::HOME_CMD.into()]);
        }
        if always(app, ui, "goto_origin", |ui| big_icon_button(ui, crate::icons::Ic::Origin, tr("Vai all'origine"), None, w2)) {
            app.send_lines(vec![crate::gcode::jog_line(true, 0.0, 0.0, app.jog_speed)]);
        }
    });
    /// Share of the job after which "Stimato" shows the total from the machine's real pace.
    const ESTIMATE_FROM_PACE: f64 = 0.05;
    if let Some((a, b)) = app.job_progress {
        // the bar follows the job's time, not its count of lines (an engraving has many short
        // lines, a cut a few long ones)
        let done = app.job_timer.as_ref().map(|t| t.time_done(a, b)).unwrap_or(a as f64 / b.max(1) as f64);
        ui.add(egui::ProgressBar::new(done as f32).text(trf("Invio {} / {} righe", &[&a, &b])).fill(ACCENT));
        // elapsed and remaining time of the running job (the person's request)
        if let Some(t) = &app.job_timer {
            use crate::app::clock_text;
            let elapsed = t.elapsed();
            let left = t.remaining(a, b);
            ui.horizontal(|ui| {
                ui.label(egui::RichText::new(trf("Trascorso: {}", &[&clock_text(elapsed)])).monospace());
                ui.add_space(12.0);
                let rest = left.map(|s| format!("~{}", clock_text(s))).unwrap_or_else(|| "–".into());
                ui.label(egui::RichText::new(trf("Rimanente: {}", &[&rest])).monospace().strong());
                if t.estimate > 0.0 {
                    ui.add_space(12.0);
                    // the plan's estimate at first, then the total the job is really heading for
                    // (elapsed + remaining), so the two times agree
                    let total = match left {
                        Some(l) if done >= ESTIMATE_FROM_PACE => elapsed + l,
                        _ => t.estimate,
                    };
                    ui.label(egui::RichText::new(trf("Stimato: {}", &[&clock_text(total)])).monospace().color(crate::theme::p().text_dim));
                }
                if app.paused {
                    ui.add_space(12.0);
                    ui.label(egui::RichText::new(tr("In pausa")).color(Color32::from_rgb(240, 180, 40)));
                }
            });
        }
    }
    ui.add_space(6.0);
    egui::Grid::new("laser_opts").num_columns(2).spacing(vec2(10.0, 6.0)).show(ui, |ui| {
        ui.label(tr("Inizia da:"));
        egui::ComboBox::from_id_salt("start_from").width(200.0).selected_text(start_it(app.job_opts.start_from)).show_ui(ui, |ui| {
            for s in [StartFrom::AbsoluteCoords, StartFrom::UserOrigin, StartFrom::CurrentPosition] {
                ui.selectable_value(&mut app.job_opts.start_from, s, start_it(s));
            }
        });
        ui.end_row();
        ui.label(tr("Origine lavoro"));
        ui.add_enabled_ui(app.job_opts.start_from != StartFrom::AbsoluteCoords, |ui| {
            anchor_grid(ui, &mut app.job_opts.job_origin, "job_origin");
        });
        ui.end_row();
    });
    // "Modalità principiante": Taglia la grafica selezionata (off) and the optimisation are hidden
    if beginner {
        app.job_opts.selected_only = false;
    } else {
        switch(ui, &mut app.job_opts.selected_only, tr("Taglia la grafica selezionata"));
    }
    // the original's "Usa origine selezione": the job origin from the selection's box
    ui.add_enabled_ui(app.job_opts.start_from != StartFrom::AbsoluteCoords, |ui| {
        switch(ui, &mut app.job_opts.selection_origin, tr("Usa origine selezione"));
    });
    if !beginner {
        switch(ui, &mut app.job_opts.optimize, tr("Ottimizza il percorso (interni prima, percorso più breve)"));
    }
    ui.add_space(8.0);
    ui.horizontal(|ui| {
        let r = ui.add(egui::Button::new(tr("Periferiche")).min_size(vec2(100.0, 26.0))).on_hover_text(tr("Clic destro: ricollega il laser (dopo una disconnessione o un allarme)"));
        if r.clicked() {
            app.open_devices();
        }
        // the LightBurn guide "Connecting to Your Laser": right-clicking Devices reconnects
        if r.secondary_clicked() {
            app.reconnect_laser();
        }
        let shown = app.device_sel.and_then(|i| app.device_list.devices.get(i)).map(|d| d.name.clone()).unwrap_or_else(|| tr("Nessuna macchina").to_string());
        let mut pick = None;
        egui::ComboBox::from_id_salt("device_pick").width((ui.available_width() - 8.0).max(120.0)).selected_text(shown).show_ui(ui, |ui| {
            for (i, d) in app.device_list.devices.iter().enumerate() {
                if ui.selectable_label(app.device_sel == Some(i), format!("{}  ({})", d.name, d.controller)).clicked() {
                    pick = Some(i);
                }
            }
            if app.device_list.devices.is_empty() {
                ui.label(egui::RichText::new(tr("Nessuna periferica: apri Periferiche")).color(crate::theme::p().text_dim));
            }
        });
        if let Some(i) = pick {
            app.checkpoint_now();
            app.use_device(i);
        }
    });
    ui.horizontal(|ui| {
        let auto = tr("Automatica (la prima trovata)").to_string();
        egui::ComboBox::from_id_salt("port").width(220.0).selected_text(if app.port_sel.is_empty() { auto.clone() } else { app.port_sel.clone() }).show_ui(ui, |ui| {
            ui.selectable_value(&mut app.port_sel, String::new(), auto);
            for p in app.ports.clone() {
                ui.selectable_value(&mut app.port_sel, p.clone(), p);
            }
        });
        if crate::icons::button(ui, crate::icons::Ic::Refresh, vec2(28.0, 22.0), 14.0, tr("Cerca di nuovo le porte")) {
            app.ports = crate::laser::list_ports();
            app.autocon.queue.clear();
            app.autocon.next_try = std::time::Instant::now();
        }
        let (dot, txt) = match (&app.connected, app.autocon.verified) {
            (Some(n), true) => (egui::Color32::from_rgb(70, 190, 90), trf("Collegato a {}", &[n])),
            _ => (egui::Color32::from_rgb(220, 160, 50), tr("In cerca del laser…").to_string()),
        };
        let (r, _) = ui.allocate_exact_size(vec2(10.0, 10.0), egui::Sense::hover());
        ui.painter().circle_filled(r.center(), 4.5, dot);
        ui.label(egui::RichText::new(txt).color(crate::theme::p().text_dim));
    });
    // no port at all: the guide's reasons
    if app.connected.is_none() && crate::laser::ports_ready() && app.ports.is_empty() && crate::devicetypes::is_serial_gcode(&app.doc.device) {
        ui.label(egui::RichText::new(tr("Nessuna porta trovata: il laser non è collegato bene, è spento o manca il driver USB (quasi sempre CH340).")).small().color(egui::Color32::from_rgb(255, 150, 30)));
    }
    ui.label(egui::RichText::new(trf("Dispositivo: {} ({} × {} mm) — stato: {}", &[&app.doc.device.name, &format!("{:.0}", app.doc.device.width), &format!("{:.0}", app.doc.device.height), &app.machine_state])).color(crate::theme::p().text_dim));
}

fn move_tab(app: &mut RayEtch, ui: &mut egui::Ui) {
    crate::movepanel::move_tab(app, ui);
}

fn console_tab(app: &mut RayEtch, ui: &mut egui::Ui) {
    egui::Frame::new().fill(crate::theme::p().field).corner_radius(4).inner_margin(egui::Margin::same(6)).show(ui, |ui| {
        ui.set_min_height(200.0);
        ui.set_width(ui.available_width());
        egui::ScrollArea::vertical().id_salt("console").max_height(240.0).stick_to_bottom(true).show(ui, |ui| {
            for l in &app.console {
                ui.label(egui::RichText::new(l).monospace().size(12.0));
            }
        });
    });
    ui.horizontal(|ui| {
        let r = ui.add(egui::TextEdit::singleline(&mut app.console_input).hint_text(tr("Comando G-code…")).desired_width((ui.available_width() - 90.0).max(100.0)));
        let enter = r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
        if (ui.button(tr("Invia")).clicked() || enter) && !app.console_input.trim().is_empty() {
            let c = std::mem::take(&mut app.console_input);
            app.send_lines(vec![c]);
        }
    });
    ui.horizontal(|ui| {
        for (l, c) in [("$$", "$$"), (tr("$X sblocca"), "$X"), (tr("$I info"), "$I"), (tr("? stato"), "?")] {
            if ui.small_button(l).clicked() {
                if c == "?" {
                    app.laser.send(crate::laser::Cmd::Realtime(b'?'));
                } else {
                    app.send_lines(vec![c.into()]);
                }
            }
        }
    });
}

fn shape_tab(app: &mut RayEtch, ui: &mut egui::Ui) {
    let frame_nr = ui.ctx().cumulative_frame_nr();
    if app.selection.len() != 1 {
        ui.label(egui::RichText::new(if app.selection.is_empty() { tr("Nessuna forma selezionata.") } else { tr("Più forme selezionate.") }).color(crate::theme::p().text_dim));
        return;
    }
    let id = app.selection[0];
    let Some(mut s) = app.doc.find(id).cloned() else { return };
    let old_layer = s.layer;
    let mut changed = false;
    egui::Grid::new("shape_props").num_columns(2).spacing(vec2(10.0, 6.0)).show(ui, |ui| {
        ui.label(tr("Tipo"));
        ui.label(match &s.geom {
            Geometry::Rect { .. } => tr("Rettangolo"),
            Geometry::Ellipse { .. } => tr("Ellisse"),
            Geometry::Polygon { .. } => tr("Poligono"),
            Geometry::Star { middle: None, .. } => tr("Stella"),
            Geometry::Star { .. } => tr("Stella doppia"),
            Geometry::Path { .. } | Geometry::Curves { .. } => tr("Percorso"),
            Geometry::Text { .. } => tr("Testo"),
            Geometry::Image { .. } => tr("Immagine"),
        });
        ui.end_row();
        ui.label(tr("Priorità ordine taglio"));
        changed |= ui.add(crate::i18n::dv(&mut s.priority).range(-1000..=1000)).changed();
        ui.end_row();
        ui.label(tr("Livello"));
        egui::ComboBox::from_id_salt("shape_layer").selected_text(layer_name(s.layer)).show_ui(ui, |ui| {
            for i in 0..LAYER_COUNT {
                changed |= ui.selectable_value(&mut s.layer, i, egui::RichText::new(format!("■ {}", layer_name(i))).color(layer_color(i))).changed();
            }
        });
        ui.end_row();
        match &mut s.geom {
            Geometry::Rect { radius, w, h } => {
                ui.label(tr("Raggio angoli"));
                let max = w.min(*h) / 2.0;
                changed |= ui.add(crate::i18n::dv(radius).speed(0.1).range(0.0..=max).suffix(" mm")).changed();
                ui.end_row();
            }
            Geometry::Polygon { sides, .. } => {
                ui.label(tr("Lati"));
                changed |= ui.add(crate::i18n::dv(sides).range(3..=64)).changed();
                ui.end_row();
            }
            Geometry::Text { text, size, font, outline, style } => {
                ui.label(tr("Testo"));
                let r = ui.add(egui::TextEdit::multiline(text).desired_rows(2).desired_width(240.0));
                ui.end_row();
                ui.label(tr("Altezza"));
                let r2 = ui.add(crate::i18n::dv(size).speed(0.2).range(0.5..=1000.0).suffix(" mm"));
                ui.end_row();
                ui.label(tr("Carattere"));
                let mut fc = false;
                egui::ComboBox::from_id_salt("shape_font").width(220.0).selected_text(font.clone()).show_ui(ui, |ui| {
                    for f in crate::text::fonts() {
                        if ui.selectable_label(*font == f.name, &f.name).clicked() {
                            *font = f.name.clone();
                            fc = true;
                        }
                    }
                });
                ui.end_row();
                if r.changed() || r2.changed() || fc {
                    *outline = crate::text::styled_outline(&crate::text::shown_text(text, style), *size, font, style);
                    changed = true;
                }
            }
            Geometry::Image { px_w, px_h, .. } => {
                ui.label(tr("Pixel"));
                ui.label(format!("{} × {}", px_w, px_h));
                ui.end_row();
                // the original's image properties (reference picture 39)
                let dv = crate::i18n::dv;
                ui.label(tr("Scala di potenza"));
                changed |= ui.add(dv(&mut s.power_scale).speed(0.5).range(0.0..=100.0).max_decimals(3)).changed();
                ui.end_row();
                ui.label(tr("Bloccato"));
                changed |= switch(ui, &mut s.locked, "").changed();
                ui.end_row();
                let a = &mut s.adjust;
                ui.label(tr("Gamma"));
                changed |= ui.add(dv(&mut a.gamma).speed(0.01).range(0.1..=4.0).max_decimals(3)).changed();
                ui.end_row();
                ui.label(tr("Contrasto"));
                changed |= ui.add(dv(&mut a.contrast).speed(0.5).range(-100.0..=100.0).max_decimals(3)).changed();
                ui.end_row();
                ui.label(tr("Luminosità"));
                changed |= ui.add(dv(&mut a.brightness).speed(0.5).range(-100.0..=100.0).max_decimals(3)).changed();
                ui.end_row();
                ui.label(tr("Ottimizza Raggio"));
                changed |= ui.add(crate::i18n::dv(&mut a.sharpen_radius).range(0..=20)).changed();
                ui.end_row();
                ui.label(tr("Ottimizza Quantità"));
                changed |= ui.add(dv(&mut a.sharpen_amount).speed(1.0).range(0.0..=500.0).max_decimals(3)).changed();
                ui.end_row();
                ui.label(tr("Ottimizza rimozione disturbi"));
                changed |= ui.add(crate::i18n::dv(&mut a.denoise).range(0..=5)).changed();
                ui.end_row();
            }
            Geometry::Path { subpaths } => {
                ui.label(tr("Sotto-percorsi"));
                ui.label(format!("{}", subpaths.len()));
                ui.end_row();
            }
            Geometry::Curves { subpaths } => {
                ui.label(tr("Sotto-percorsi"));
                ui.label(format!("{}", subpaths.len()));
                ui.end_row();
            }
            Geometry::Ellipse { .. } => {}
            Geometry::Star { points, inner, middle, .. } => {
                ui.label(tr("Punte"));
                changed |= ui.add(crate::i18n::dv(points).range(2..=64)).changed();
                ui.end_row();
                ui.label(tr("Raggio interno (%)"));
                let mut pct = *inner * 100.0;
                if ui.add(crate::i18n::dv(&mut pct).speed(0.5).range(1.0..=100.0)).changed() {
                    *inner = pct / 100.0;
                    changed = true;
                }
                ui.end_row();
                if let Some(m) = middle {
                    ui.label(tr("Raggio medio (%)"));
                    let mut pct = *m * 100.0;
                    if ui.add(crate::i18n::dv(&mut pct).speed(0.5).range(1.0..=100.0)).changed() {
                        *m = pct / 100.0;
                        changed = true;
                    }
                    ui.end_row();
                }
            }
        }
    });
    if changed {
        app.checkpoint(frame_nr);
        app.doc.touch_layer(s.layer);
        let new_layer = s.layer;
        if let Some(t) = app.doc.find_mut(id) {
            *t = s;
        }
        app.doc.lock_cut_mode(old_layer);
        app.doc.lock_cut_mode(new_layer);
    }
}

// ---------------------------------------------------------------- windows

/// The Offset dialog, laid out like the original's: distance on top, then Direzione, Stile angolo
/// and Opzioni side by side, Cancel / OK at the bottom. Every change redraws the preview.
fn offset_window(app: &mut RayEtch, ctx: &egui::Context) {
    use crate::offset::{Corner, Direction, OFFSET_MAX_MM, OFFSET_MIN_MM};
    if !app.offset_open {
        return;
    }
    let mut open = true;
    let mut changed = false;
    let mut action: Option<bool> = None;
    let s = &mut app.offset_settings;
    theme::centered(ctx, "offset", egui::Window::new(tr("Offset")).open(&mut open).resizable(false).collapsible(false)).show(ctx, |ui| {
        ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Extend);
        ui.vertical_centered(|ui| {
            ui.horizontal(|ui| {
                ui.label(tr("Distanza offset"));
                changed |= ui.add(crate::i18n::dv(&mut s.distance).speed(0.1).max_decimals(2).min_decimals(2).range(OFFSET_MIN_MM..=OFFSET_MAX_MM).suffix(" mm")).changed();
            });
        });
        ui.add_space(6.0);
        ui.horizontal_top(|ui| {
            let group = |ui: &mut egui::Ui, title: &str, add: &mut dyn FnMut(&mut egui::Ui)| {
                ui.vertical(|ui| {
                    ui.label(egui::RichText::new(title).strong());
                    egui::Frame::new().fill(crate::theme::p().field).corner_radius(4.0).inner_margin(egui::Margin::same(8)).show(ui, |ui| {
                        ui.set_min_height(92.0);
                        add(ui);
                    });
                });
            };
            group(ui, tr("Direzione"), &mut |ui| {
                for (d, l) in [(Direction::Outward, tr("Esterno")), (Direction::Inward, tr("Interno")), (Direction::Both, tr("Entrambe"))] {
                    changed |= ui.radio_value(&mut s.direction, d, l).changed();
                }
            });
            group(ui, tr("Stile angolo"), &mut |ui| {
                for (c, l) in [(Corner::Round, tr("Arrotondato")), (Corner::Square, tr("Smussatura")), (Corner::Miter, tr("Angolo vivo"))] {
                    changed |= ui.radio_value(&mut s.corner, c, l).changed();
                }
            });
            group(ui, tr("Opzioni"), &mut |ui| {
                changed |= switch(ui, &mut s.outer_only, tr("Solo forme esterne")).changed();
                changed |= switch(ui, &mut s.select_results, tr("Seleziona oggetti risultanti")).changed();
                changed |= switch(ui, &mut s.delete_originals, tr("Elimina oggetti originali")).changed();
                changed |= switch(ui, &mut s.optimize, tr("Ottimizza / Semplifica risultati")).changed();
            });
        });
        if app.offset_overlap {
            ui.add_space(4.0);
            ui.label(egui::RichText::new(tr("Alcune forme selezionate si sovrappongono: l'offset viene applicato a ciascuna separatamente.")).color(Color32::from_rgb(240, 180, 90)).small());
        }
        ui.add_space(8.0);
        ui.allocate_ui_with_layout(vec2(ui.available_width(), 28.0), egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if ui.add(egui::Button::new(egui::RichText::new("OK").strong()).min_size(vec2(90.0, 26.0))).clicked() {
                action = Some(true);
            }
            if ui.add(egui::Button::new(crate::i18n::cancel()).min_size(vec2(90.0, 26.0))).clicked() {
                action = Some(false);
            }
        });
    });
    if changed {
        app.update_offset_preview();
    }
    if !open {
        action = Some(false);
    }
    match action {
        Some(true) => app.commit_offset(),
        Some(false) => app.cancel_offset(),
        None => {}
    }
}

/// Common / Advanced tabs of the cut settings editor for Fill and Offset Fill
/// (CutSettingEdit::on_cbCutMode_currentIndexChanged 0x100b89f20 and the handlers it enables).
/// Returns whether anything changed.
fn fill_editor(ui: &mut egui::Ui, cs: &mut CutSetting, tab: u8) -> bool {
    let dv = crate::i18n::dv;
    let mut changed = false;
    let scan = cs.mode == CutMode::Fill;
    if tab == 0 {
        ui.horizontal_top(|ui| {
            // scan pattern picture (CutSettingEdit::UpdateScanPattern 0x100b87070)
            let (r, _) = ui.allocate_exact_size(vec2(120.0, 150.0), Sense::hover());
            scan_pattern(ui.painter(), r, cs);
            ui.vertical(|ui| {
                egui::Grid::new("editor_fill").num_columns(3).spacing(vec2(10.0, 6.0)).show(ui, |ui| {
                    ui.add_enabled_ui(scan, |ui| {
                        changed |= switch(ui, &mut cs.bidir, tr("Riempimento bidirezionale")).changed();
                    });
                    ui.add_enabled_ui(scan, |ui| {
                        changed |= switch(ui, &mut cs.crosshatch, tr("Tratteggio incrociato")).changed();
                    });
                    ui.label("");
                    ui.end_row();
                    ui.add_enabled_ui(scan, |ui| {
                        changed |= switch(ui, &mut cs.overscan, tr("Sovrascansione")).changed();
                    });
                    changed |= ui.add_enabled(scan && cs.overscan, dv(&mut cs.overscan_percent).speed(0.1).range(0.0..=50.0).max_decimals(1).suffix("%")).changed();
                    // CutSettingEdit::UpdateOverscanDistance 0x100b877f4: speed (mm/s) × % / 100, "%2.2f"
                    ui.label(egui::RichText::new(format!("{:.2}mm", overscan_mm(cs))).color(crate::theme::p().text_dim));
                    ui.end_row();
                    ui.label(tr("Intervallo linea (mm)"));
                    changed |= ui.add(dv(&mut cs.interval).speed(0.005).range(0.01..=5.0).min_decimals(4).max_decimals(4)).changed();
                    ui.label("");
                    ui.end_row();
                    // on_sbLinesPerInch_valueChanged 0x100b8a7dc: interval = 25.4 / lines per inch
                    ui.label(tr("Linee per pollice"));
                    let mut lpi = lines_per_inch(cs.interval);
                    // applied when the field is left, as the image's DPI (typing went through the minimum)
                    if ui.add(dv(&mut lpi).speed(1.0).range(5.08..=2540.0).min_decimals(2).max_decimals(2).update_while_editing(false)).changed() {
                        cs.interval = interval_from_lpi(lpi);
                        changed = true;
                    }
                    ui.label("");
                    ui.end_row();
                    ui.label(tr("Angolo di scansione (gradi)"));
                    changed |= ui.add_enabled(scan, dv(&mut cs.angle).speed(1.0).range(-360.0..=360.0).max_decimals(0)).changed();
                    ui.label("");
                    ui.end_row();
                    ui.label(tr("Numero di passaggi"));
                    changed |= ui.add(egui::DragValue::new(&mut cs.passes).range(1..=1000)).changed();
                    ui.label("");
                    ui.end_row();
                    // Z offset / Z step need a Z axis, which RayEtch's devices don't have
                    ui.add_enabled(false, egui::Label::new(tr("Offset Z (mm)")));
                    ui.add_enabled(false, dv(&mut cs.z_offset).max_decimals(2).min_decimals(2));
                    ui.label(egui::RichText::new(tr("(nessuno)")).color(crate::theme::p().text_dim));
                    ui.end_row();
                    ui.add_enabled(false, egui::Label::new(tr("Fase Z per passaggio (mm)")));
                    ui.add_enabled(false, dv(&mut cs.z_per_pass).max_decimals(2).min_decimals(2));
                    ui.label(egui::RichText::new(tr("(nessuno)")).color(crate::theme::p().text_dim));
                    ui.end_row();
                });
            });
        });
        ui.separator();
        // scanOpt radios; off for Offset Fill and while Flood Fill is on
        let grouping_on = scan && !cs.flood_fill;
        ui.add_enabled_ui(grouping_on, |ui| {
            let tip = if cs.flood_fill { Some(tr("Per cambiare il raggruppamento disattiva Riempimento completo nella scheda Avanzate")) } else { None };
            for (g, l) in [
                (FillGrouping::MergeAll, tr("Riempi tutte le forme contemporaneamente")),
                (FillGrouping::ByGroup, tr("Riempi i gruppi insieme")),
                (FillGrouping::Individual, tr("Riempi le forme singolarmente")),
            ] {
                let r = ui.radio_value(&mut cs.fill_grouping, g, l);
                let r = match tip {
                    Some(t) => r.on_disabled_hover_text(t),
                    None => r,
                };
                changed |= r.changed();
            }
        });
    } else if scan {
        egui::Grid::new("editor_fill_adv").num_columns(2).spacing(vec2(12.0, 6.0)).show(ui, |ui| {
            ui.label(tr("Lunghezza rampa"));
            changed |= ui.add(dv(&mut cs.ramp_length).speed(0.05).range(0.0..=100.0).min_decimals(2).max_decimals(2)).on_hover_text(tr("La potenza sale dal minimo al massimo entro questa distanza dal bordo (mm)")).changed();
            ui.end_row();
            ui.label("");
            ui.add_enabled_ui(cs.ramp_length > 0.0, |ui| {
                changed |= switch(ui, &mut cs.ramp_outer, tr("Bordo esterno rampa")).on_hover_text(tr("Applica la rampa anche ai bordi esterni, non solo a quelli interni (per i timbri di solito si lascia spenta)")).changed();
            });
            ui.end_row();
        });
        ui.separator();
        changed |= switch(ui, &mut cs.flood_fill, tr("Riempimento completo")).on_hover_text(tr("Riempie zona per zona, senza attraversare gli spazi vuoti")).changed();
    } else {
        ui.label(egui::RichText::new(tr("Nessuna opzione avanzata per il riempimento offset.")).color(crate::theme::p().text_dim));
    }
    changed
}

/// Lines per inch for a scan interval (25.4 mm per inch).
pub fn lines_per_inch(interval_mm: f64) -> f64 {
    MM_PER_INCH / interval_mm.max(1e-6)
}

/// Scan interval for a lines-per-inch value (on_sbLinesPerInch_valueChanged 0x100b8a7dc).
pub fn interval_from_lpi(lpi: f64) -> f64 {
    MM_PER_INCH / lpi.max(1e-6)
}

pub const MM_PER_INCH: f64 = 25.4;

/// Overscan distance in mm: speed in mm/s × percent / 100 (UpdateOverscanDistance 0x100b877f4).
pub fn overscan_mm(cs: &CutSetting) -> f64 {
    cs.speed / 60.0 * cs.overscan_percent / 100.0
}

/// Small picture of the scan pattern: zig-zag arrows for Fill (one way when not bidirectional,
/// a faint second pass at 90° with cross-hatch), a spiral for Offset Fill.
fn scan_pattern(p: &egui::Painter, r: Rect, cs: &CutSetting) {
    let ink = crate::theme::p().icon;
    let start = Color32::from_rgb(40, 220, 60);
    let red = Color32::from_rgb(220, 50, 50);
    let c = r.center();
    if cs.mode == CutMode::OffsetFill {
        let pts: Vec<Pos2> = (0..=220)
            .map(|i| {
                let t = i as f32 / 220.0 * std::f32::consts::TAU * 2.6;
                let rad = 4.0 + t * 3.1;
                pos2(c.x + rad * t.cos(), c.y + rad * t.sin())
            })
            .collect();
        let last = *pts.last().unwrap();
        let prev = pts[pts.len() - 4];
        p.add(egui::Shape::line(pts, Stroke::new(2.5, ink)));
        arrow_head(p, prev, last, ink);
        p.circle_filled(c, 5.0, start);
        p.circle_stroke(c, 5.0, Stroke::new(1.0, Color32::BLACK));
        return;
    }
    let draw = |angle: f32, alpha: f32| {
        let (s, co) = angle.to_radians().sin_cos();
        let rot = |x: f32, y: f32| pos2(c.x + x * co - y * s, c.y + x * s + y * co);
        let col = ink.gamma_multiply(alpha);
        let mut forward = true;
        for k in 0..6 {
            let y = 30.0 - k as f32 * 12.0;
            let (x0, x1) = if forward { (-36.0, 36.0) } else { (36.0, -36.0) };
            p.line_segment([rot(x0, y), rot(x1, y)], Stroke::new(2.5, col));
            arrow_head(p, rot(x0, y), rot(x1, y), col);
            if k < 5 {
                let ny = y - 12.0;
                let (rx0, rx1) = if cs.bidir { (x1, x1) } else { (x1, x0) };
                p.line_segment([rot(rx0, y), rot(rx1, ny)], Stroke::new(1.2, red.gamma_multiply(alpha)));
            }
            if cs.bidir {
                forward = !forward;
            }
        }
        p.circle_filled(rot(-36.0, 30.0), 3.0, start.gamma_multiply(alpha));
    };
    // the picture turns with the scan angle, upside down in screen space
    draw(-cs.angle as f32, 1.0);
    if cs.crosshatch {
        draw(90.0 - cs.angle as f32, 0.4);
    }
}

fn arrow_head(p: &egui::Painter, from: Pos2, to: Pos2, col: Color32) {
    let d = (to - from).normalized();
    let n = vec2(-d.y, d.x);
    let a = to - d * 9.0 + n * 5.0;
    let b = to - d * 9.0 - n * 5.0;
    p.add(egui::Shape::convex_polygon(vec![to, a, b], col, Stroke::NONE));
}

fn paint_switch(p: &egui::Painter, rect: Rect, on: bool, enabled: bool) {
    let mut bg = if on { Color32::from_rgb(76, 217, 100) } else { Color32::from_rgb(255, 69, 58) };
    if !enabled {
        bg = bg.gamma_multiply(0.4);
    }
    p.rect_filled(rect, rect.height() * 0.5, bg);
    let knob_r = (rect.height() * 0.5 - 1.5).max(2.5);
    let cx = if on { rect.right() - knob_r - 1.5 } else { rect.left() + knob_r + 1.5 };
    let knob = pos2(cx, rect.center().y);
    p.circle_filled(knob, knob_r, if enabled { Color32::WHITE } else { Color32::from_rgb(230, 230, 230) });
    p.circle_stroke(knob, knob_r, Stroke::new(0.6, Color32::from_black_alpha(40)));
}

/// One size for every green/red switch in every window (the person's request: all the coloured
/// switches the same size), tall enough to read at a glance and still within a normal row.
/// 24 × 13 (was 30 × 16; the person asked for smaller switches to win back room in the bars).
pub const SWITCH_SIZE: egui::Vec2 = egui::Vec2::new(24.0, 13.0);

/// Green when on, red when off, without a label.
fn pill_toggle(ui: &mut egui::Ui, on: &mut bool) -> bool {
    switch_at(ui, on, "", SWITCH_SIZE).clicked()
}

/// The same switch with its label beside it.
pub fn switch(ui: &mut egui::Ui, on: &mut bool, text: impl Into<egui::WidgetText>) -> egui::Response {
    switch_at(ui, on, text, SWITCH_SIZE)
}

fn switch_at(ui: &mut egui::Ui, on: &mut bool, text: impl Into<egui::WidgetText>, pill: egui::Vec2) -> egui::Response {
    let galley = text.into().into_galley(ui, Some(egui::TextWrapMode::Extend), f32::INFINITY, egui::TextStyle::Body);
    let tw = galley.size().x;
    let gap = if tw < 1.0 { 0.0 } else { 4.0 };
    let h = pill.y.max(galley.size().y);
    let (rect, mut resp) = ui.allocate_exact_size(vec2(pill.x + gap + tw, h), Sense::click());
    let enabled = ui.is_enabled();
    if resp.clicked() && enabled {
        *on = !*on;
        resp.mark_changed();
    }
    let pill_rect = Rect::from_min_size(pos2(rect.left(), rect.center().y - pill.y * 0.5), pill);
    paint_switch(ui.painter(), pill_rect, *on, enabled);
    if tw >= 1.0 {
        let color = ui.visuals().text_color();
        ui.painter().galley(pos2(pill_rect.right() + gap, rect.center().y - galley.size().y * 0.5), galley, color);
    }
    resp
}

fn right_label(ui: &mut egui::Ui, text: &str) {
    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
        ui.label(text);
    });
}

/// The Image page of the cut-settings editor: scan switches, the ten image modes,
/// the dithering example, and the buttons along the bottom.
fn image_settings(ui: &mut egui::Ui, device: &crate::model::Device, cs: &mut CutSetting, layer: usize, art: LayerArt, action: &mut Option<&'static str>) -> bool {
    let dv = crate::i18n::dv;
    let mut changed = false;
    ui.set_min_width(740.0);

    ui.horizontal_top(|ui| {
        let col = layer_color(layer);
        let (badge, _) = ui.allocate_exact_size(vec2(36.0, 26.0), Sense::hover());
        ui.painter().rect_filled(badge, 3.0, col);
        ui.painter().rect_stroke(badge, 3.0, Stroke::new(2.0, Color32::from_rgb(40, 120, 220)), StrokeKind::Inside);
        let ink = {
            let l = col.r() as u16 + col.g() as u16 + col.b() as u16;
            if l < 380 { Color32::WHITE } else { Color32::BLACK }
        };
        ui.painter().text(
            badge.center(),
            egui::Align2::CENTER_CENTER,
            format!("{:02}", layer.min(99)),
            egui::FontId::proportional(12.0),
            ink,
        );
        let (bar, _) = ui.allocate_exact_size(vec2(150.0, 22.0), Sense::hover());
        ui.painter().rect_filled(bar, 2.0, col);
        ui.painter().rect_stroke(bar, 2.0, Stroke::new(1.0, Color32::from_black_alpha(80)), StrokeKind::Inside);

        ui.vertical(|ui| {
            ui.horizontal(|ui| {
                ui.label(tr("Nome"));
                changed |= ui.add(egui::TextEdit::singleline(&mut cs.name).desired_width(200.0)).changed();
                ui.add_space(8.0);
                changed |= pill_toggle(ui, &mut cs.output);
                ui.label(tr("Risultato"));
            });
            egui::Grid::new("image_head").num_columns(2).spacing(vec2(10.0, 4.0)).show(ui, |ui| {
                right_label(ui, speed_label());
                ui.horizontal(|ui| {
                    changed |= speed_field(ui, &mut cs.speed, 1, Some(88.0)).changed();
                    ui.add_space(8.0);
                    changed |= pill_toggle(ui, &mut cs.air);
                    ui.label(tr("Assistenza aria"));
                });
                ui.end_row();
                right_label(ui, tr("Potenza max (%)"));
                changed |= ui.add_sized(vec2(88.0, 20.0), dv(&mut cs.max_power).speed(0.5).range(0.0..=100.0).min_decimals(2).max_decimals(2)).changed();
                ui.end_row();
                // only Grayscale and Pass-through use it (UpdatePowerControls 0x100b86830); greyed
                // out otherwise, its value kept for when the mode comes back
                let min_on = device.min_power_used(cs);
                ui.add_enabled_ui(min_on, |ui| right_label(ui, tr("Potenza minima (%)")));
                changed |= ui
                    .add_enabled(min_on, egui::DragValue::new(&mut cs.min_power).speed(0.5).range(0.0..=100.0).min_decimals(2).max_decimals(2).custom_formatter(|v, _| {
                        let s = format!("{v:.2}");
                        if crate::i18n::decimal_char() == '.' { s } else { s.replace('.', ",") }
                    }))
                    .on_disabled_hover_text(tr("La potenza minima serve solo alle immagini in Scala di grigi o Pass-through: le altre modalità incidono alla potenza massima."))
                    .changed();
                ui.end_row();
                right_label(ui, tr("Modalità"));
                changed |= mode_combo(ui, "ed_mode_img", cs, art, Some(160.0));
                ui.end_row();
            });
        });
    });

    ui.add_space(6.0);
    let tab_btn = egui::Button::new(tr("Comune")).fill(crate::theme::p().window_fill).stroke(Stroke::new(1.0, crate::theme::p().line));
    let _ = ui.add(tab_btn);
    egui::Frame::new()
        .stroke(Stroke::new(1.0, crate::theme::p().line))
        .inner_margin(egui::Margin::same(10))
        .show(ui, |ui| {
            ui.horizontal_top(|ui| {
                ui.vertical(|ui| {
                    ui.set_width(300.0);
                    let (r, _) = ui.allocate_exact_size(vec2(140.0, 96.0), Sense::hover());
                    scan_pattern(ui.painter(), r, cs);
                    ui.add_space(6.0);
                    for (g, l) in [
                        (FillGrouping::MergeAll, tr("Riempi tutte le forme contemporaneamente")),
                        (FillGrouping::ByGroup, tr("Riempi i gruppi insieme")),
                        (FillGrouping::Individual, tr("Riempi le forme singolarmente")),
                    ] {
                        ui.allocate_ui_with_layout(vec2(300.0, 22.0), egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            changed |= ui.radio_value(&mut cs.fill_grouping, g, "").changed();
                            ui.label(l);
                        });
                    }
                });
                ui.vertical(|ui| {
                    egui::Grid::new("image_fields").num_columns(4).spacing(vec2(8.0, 6.0)).striped(false).show(ui, |ui| {
                        right_label(ui, tr("Scansione bidirezionale"));
                        changed |= pill_toggle(ui, &mut cs.bidir);
                        right_label(ui, tr("Negativo"));
                        changed |= pill_toggle(ui, &mut cs.negative);
                        ui.end_row();

                        right_label(ui, tr("Intervallo linea (mm)"));
                        changed |= ui.add_sized(vec2(84.0, 20.0), dv(&mut cs.interval).speed(0.001).range(0.01..=5.0).min_decimals(4).max_decimals(4)).changed();
                        let mut dpi = lines_per_inch(cs.interval);
                        // typed numbers apply when the field is left (Enter, Tab or a click elsewhere):
                        // applied while typing, the first digit of "300" fell below the minimum and
                        // came back as 5, wiping the rest (the person, 11 December 2026)
                        if ui.add_sized(vec2(72.0, 20.0), dv(&mut dpi).speed(1.0).range(5.0..=2540.0).max_decimals(0).update_while_editing(false)).changed() {
                            cs.interval = interval_from_lpi(dpi.round().max(1.0));
                            changed = true;
                        }
                        ui.label(tr("DPI"));
                        ui.end_row();

                        right_label(ui, tr("Angolo di scansione (gradi)"));
                        changed |= ui.add_sized(vec2(84.0, 20.0), dv(&mut cs.angle).speed(1.0).range(-360.0..=360.0).max_decimals(0)).changed();
                        ui.label("");
                        ui.label("");
                        ui.end_row();

                        right_label(ui, tr("Correzione larghezza punto"));
                        ui.horizontal(|ui| {
                            changed |= pill_toggle(ui, &mut cs.dot_width_on);
                            ui.add_enabled_ui(cs.dot_width_on, |ui| {
                                changed |= ui.add_sized(vec2(72.0, 20.0), dv(&mut cs.dot_width).speed(0.005).range(0.0..=2.0).min_decimals(3).max_decimals(3)).changed();
                            });
                        });
                        ui.label("");
                        ui.label("");
                        ui.end_row();

                        right_label(ui, tr("Modalità immagine"));
                        ui.add_enabled_ui(!cs.pass_through, |ui| {
                            egui::ComboBox::from_id_salt("ed_img").width(140.0).selected_text(image_mode_it(cs.image_mode)).show_ui(ui, |ui| {
                                for m in ImageMode::ALL {
                                    changed |= ui.selectable_value(&mut cs.image_mode, m, image_mode_it(m)).changed();
                                }
                            });
                        });
                        right_label(ui, tr("Passaggio diretto"));
                        changed |= pill_toggle(ui, &mut cs.pass_through);
                        ui.end_row();

                        right_label(ui, tr("Celle per pollice"));
                        changed |= ui.add_sized(vec2(84.0, 20.0), dv(&mut cs.cells_per_inch).speed(1.0).range(5.0..=300.0).min_decimals(1).max_decimals(1).update_while_editing(false))
                            .on_hover_text(tr("Dimensione dei punti in modalità Mezzitoni")).changed();
                        // Dot mode's own two numbers sit in the free right-hand cells, so the
                        // window keeps its size when the mode changes (the person's request)
                        let dot = cs.image_mode == ImageMode::Dot && !cs.pass_through;
                        ui.add_enabled(dot, egui::Label::new(tr("Tempo punto (ms)")));
                        changed |= ui.add_enabled(dot, dv(&mut cs.dot_time_ms).speed(0.05).range(0.0..=1000.0).min_decimals(2).max_decimals(2))
                            .on_hover_text(tr("Quanto resta acceso il laser su un punto nero; i grigi più chiari restano accesi meno")).changed();
                        if dot && cs.dot_time_ms <= 0.0 {
                            ui.label(egui::RichText::new("⚠").color(Color32::from_rgb(240, 180, 40))).on_hover_text(tr("Con tempo punto 0 ms il laser non si accende: imposta un tempo."));
                        }
                        ui.end_row();

                        right_label(ui, tr("Angolo di mezzitoni"));
                        changed |= ui.add_sized(vec2(84.0, 20.0), dv(&mut cs.halftone_angle).speed(0.5).range(0.0..=180.0).min_decimals(1).max_decimals(1))
                            .on_hover_text(tr("Rotazione dei punti in modalità Mezzitoni")).changed();
                        ui.add_enabled(dot, egui::Label::new(tr("Spaziatura punti (mm)")));
                        changed |= ui.add_enabled(dot, dv(&mut cs.dot_spacing).speed(0.005).range(0.01..=5.0).min_decimals(3).max_decimals(3))
                            .on_hover_text(tr("Distanza tra un punto e il successivo lungo la linea")).changed();
                        ui.end_row();

                        right_label(ui, tr("Numero di passaggi"));
                        changed |= ui.add_sized(vec2(84.0, 20.0), egui::DragValue::new(&mut cs.passes).range(1..=1000)).changed();
                        // the original warns when a 3D Slice layer has a single pass
                        if cs.image_mode == ImageMode::Slice3D && !cs.pass_through && cs.passes <= 1 {
                            ui.label(egui::RichText::new("⚠").color(Color32::from_rgb(240, 180, 40)))
                                .on_hover_text(tr("Spaccato 3D con un solo passaggio: ogni passaggio incide una fetta, aumentali per incidere in profondità"));
                        } else {
                            ui.label("");
                        }
                        ui.label("");
                        ui.end_row();

                        right_label(ui, tr("Lunghezza rampa"));
                        changed |= ui.add_sized(vec2(84.0, 20.0), dv(&mut cs.ramp_length).speed(0.05).range(0.0..=100.0).min_decimals(2).max_decimals(2))
                            .on_hover_text(tr("La potenza sale dal minimo al massimo entro questa distanza dal bordo (mm)")).changed();
                        ui.label("");
                        ui.label("");
                        ui.end_row();
                    });
                });
            });

            ui.add_space(8.0);
            ui.horizontal_top(|ui| {
                ui.vertical(|ui| {
                    ui.set_width(360.0);
                    ui.vertical_centered(|ui| {
                        ui.label(egui::RichText::new(tr("Esempio di dithering")).small());
                    });
                    let (wpx, hpx) = (340usize, 72usize);
                    let rgba = dither_example_rgba(cs, wpx, hpx);
                    let img = egui::ColorImage::from_rgba_unmultiplied([wpx, hpx], &rgba);
                    let tex = ui.ctx().load_texture("bf_dither_example", img, egui::TextureOptions::NEAREST);
                    let (r, _) = ui.allocate_exact_size(vec2(wpx as f32, hpx as f32), Sense::hover());
                    ui.painter().image(tex.id(), r, Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), Color32::WHITE);
                    ui.painter().rect_stroke(r, 0.0, Stroke::new(1.0, Color32::from_rgb(160, 160, 160)), StrokeKind::Inside);
                });
                ui.add_space(12.0);
                // a fixed box for the description, wrapped inside it, so a longer text for another
                // image mode never makes the window wider or taller (the person's request)
                ui.allocate_ui_with_layout(vec2(280.0, 96.0), egui::Layout::top_down(egui::Align::Min), |ui| {
                    ui.set_min_size(vec2(280.0, 96.0));
                    ui.set_max_width(280.0);
                    ui.add_space(18.0);
                    let text = if cs.pass_through {
                        tr("Pass-through: l'immagine va al laser con la potenza che segue i grigi, senza il motivo della modalità scelta.")
                    } else {
                        image_mode_blurb(cs.image_mode)
                    };
                    ui.add(egui::Label::new(egui::RichText::new(text).size(13.0)).wrap());
                });
            });
        });

    ui.add_space(8.0);
    ui.horizontal(|ui| {
        if ui.button(tr("Resetta a predefinito")).clicked() {
            *action = Some("reset");
        }
        if ui.button(tr("Rendi predefinito")).clicked() {
            *action = Some("default");
        }
        if ui.button(tr("Rendi predefinito per tutti")).clicked() {
            *action = Some("default_all");
        }
    });
    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
        let ok = egui::Button::new(egui::RichText::new("OK").strong())
            .min_size(vec2(78.0, 24.0))
            .fill(Color32::from_rgb(232, 242, 255))
            .stroke(Stroke::new(2.0, Color32::from_rgb(0, 122, 255)));
        if ui.add(ok).clicked() {
            *action = Some("ok");
        }
        if ui.add(egui::Button::new(crate::i18n::cancel()).min_size(vec2(78.0, 24.0))).clicked() {
            *action = Some("cancel");
        }
    });
    changed
}

/// Black dots on white for a binary mode, grey for grayscale and pass-through.
fn dither_example_rgba(cs: &CutSetting, w: usize, h: usize) -> Vec<u8> {
    let grid = crate::imageproc::example_grid(cs, w, h);
    // Dot and 3D Slice keep the grey too: dots stop longer, slices burn deeper where it is darker
    let continuous = cs.pass_through || matches!(cs.image_mode, ImageMode::Grayscale | ImageMode::Dot | ImageMode::Slice3D);
    let mut rgba = Vec::with_capacity(w * h * 4);
    for v in grid {
        let g = if v < 0.0 {
            255
        } else if continuous {
            (255.0 * (1.0 - v.clamp(0.0, 1.0))) as u8
        } else if v >= 0.5 {
            0
        } else {
            255
        };
        rgba.extend_from_slice(&[g, g, g, 255]);
    }
    rgba
}

/// The material test's "Modifica impostazione materiale / testo / bordo": the same cut-settings
/// editor as a layer (the person's pictures 14-16), working on the test's own setting. The
/// editor runs on a stand-in document holding the three settings on layers 00-02, so the
/// project, its undo history and its saved state are left as they were.
fn test_setting_editor(app: &mut RayEtch, ctx: &egui::Context) {
    let Some(t) = app.material_test.clone() else { return };
    let mut stand_in = Document::default();
    stand_in.device = app.doc.device.clone();
    stand_in.layers[0] = t.material.clone();
    stand_in.layers[1] = t.text.clone();
    stand_in.layers[2] = t.border.clone();
    std::mem::swap(&mut app.doc, &mut stand_in);
    let undo = std::mem::take(&mut app.undo);
    let redo = std::mem::take(&mut app.redo);
    let dirty = app.dirty;
    layer_editor(app, ctx);
    if let Some(mt) = app.material_test.as_mut() {
        mt.material = app.doc.layers[0].clone();
        mt.text = app.doc.layers[1].clone();
        mt.border = app.doc.layers[2].clone();
    }
    std::mem::swap(&mut app.doc, &mut stand_in);
    app.undo = undo;
    app.redo = redo;
    app.dirty = dirty;
    if app.editor_layer.is_none() {
        app.test_edit = None;
    }
}

/// "Editor impostazioni di taglio" for the layer in `app.editor_layer`.
pub(crate) fn layer_editor(app: &mut RayEtch, ctx: &egui::Context) {
    if let Some(row) = app.editor_layer {
        let l = crate::model::row_layer(row);
        app.doc.lock_cut_mode(l);
        let art = app.doc.row_art(row);
        // snapshot the layer when the editor opens, so Annulla can put it back
        if app.editor_orig.as_ref().map(|(i, _)| *i) != Some(row) {
            app.editor_orig = Some((row, app.doc.row_cut(row).clone()));
        }
        let mut open = true;
        let mut cs = app.doc.row_cut(row).clone();
        let mut changed = false;
        let mut tab = app.editor_tab;
        let manual_tab_count: usize = app.doc.shapes.iter().filter(|s| s.layer == l).map(|s| s.tabs.len()).sum();
        let confirm_id = egui::Id::unique("confirm_auto_tabs");
        let mut confirm_auto = ctx.data(|d| d.get_temp::<bool>(confirm_id)).unwrap_or(false);
        let mut action: Option<&'static str> = None;
        let dv = crate::i18n::dv;
        let image = cs.mode == CutMode::Image;
        let (key, title) = if image {
            ("image_editor", tr("Editor impostazioni di taglio").to_string())
        } else {
            ("cut_editor", trf("Editor impostazioni di taglio — {}", &[&layer_name(l)]))
        };
        theme::centered(ctx, key, egui::Window::new(title).open(&mut open).resizable(false).collapsible(false).min_width(440.0)
            // over the material test's window when it edits one of the test's settings
            .order(if app.test_edit.is_some() { egui::Order::Foreground } else { egui::Order::Middle })).show(ctx, |ui| {
            if image {
                changed |= image_settings(ui, &app.doc.device, &mut cs, l, art, &mut action);
            } else {
            egui::Grid::new("editor").num_columns(2).spacing(vec2(12.0, 6.0)).show(ui, |ui| {
                ui.label(tr("Nome"));
                changed |= ui.text_edit_singleline(&mut cs.name).changed();
                ui.end_row();
                ui.label(tr("Nome sottolivello"));
                changed |= ui.text_edit_singleline(&mut cs.sub_name).changed();
                ui.end_row();
                ui.label(tr("Modalità"));
                changed |= mode_combo(ui, "ed_mode", &mut cs, art, None);
                ui.end_row();
                ui.label(speed_label());
                changed |= speed_field(ui, &mut cs.speed, 0, None).changed();
                ui.end_row();
                ui.label(tr("Potenza massima (%)"));
                changed |= ui.add(dv(&mut cs.max_power).speed(0.5).range(0.0..=100.0)).changed();
                ui.end_row();
                // greyed out without a separate minimum power (UpdatePowerControls 0x100b86830);
                // the box then shows the maximum, as the original does
                let min_on = app.doc.device.supports_min_power();
                if !min_on {
                    cs.min_power = cs.max_power;
                }
                ui.add_enabled(min_on, egui::Label::new(tr("Potenza minima (%)")));
                changed |= ui.add_enabled(min_on, dv(&mut cs.min_power).speed(0.5).range(0.0..=100.0).min_decimals(2).max_decimals(2)).changed();
                ui.end_row();
                ui.label("");
                changed |= switch(ui, &mut cs.constant_power, tr("Modalità potenza costante")).on_hover_text(tr("Il laser resta a potenza costante (M3) anche nelle curve")).changed();
                ui.end_row();
                ui.label(tr("Opzioni"));
                ui.horizontal(|ui| {
                    changed |= switch(ui, &mut cs.output, tr("Emissione")).changed();
                    changed |= switch(ui, &mut cs.show, tr("Mostra")).changed();
                    changed |= switch(ui, &mut cs.air, tr("Aria")).changed();
                });
                ui.end_row();
            });
            ui.add_space(4.0);
            // "Modalità principiante": only the Comune page
            if app.prefs.beginner_mode {
                tab = 0;
            } else {
                ui.horizontal(|ui| {
                    ui.selectable_value(&mut tab, 0, tr("Comune"));
                    ui.selectable_value(&mut tab, 1, tr("Avanzate"));
                });
            }
            ui.separator();
            let line = cs.mode == CutMode::Line;
            if matches!(cs.mode, CutMode::Fill | CutMode::OffsetFill) {
                changed |= fill_editor(ui, &mut cs, tab);
            } else if tab == 0 {
                egui::Grid::new("editor_common").num_columns(2).spacing(vec2(12.0, 6.0)).show(ui, |ui| {
                    ui.label(tr("Numero passaggi"));
                    changed |= ui.add(egui::DragValue::new(&mut cs.passes).range(1..=100)).changed();
                    ui.end_row();
                    if line {
                        ui.label(tr("Offset kerf (mm)"));
                        ui.horizontal(|ui| {
                            changed |= switch(ui, &mut cs.kerf_enabled, "").changed();
                            changed |= ui.add_enabled(cs.kerf_enabled, dv(&mut cs.kerf).speed(0.01).range(-5.0..=5.0).max_decimals(3)).changed();
                            // UpdateKerfLabel 0x100b8a98c: the full value is applied; its sign picks the side
                            let dir = if !cs.kerf_enabled || cs.kerf == 0.0 {
                                tr("(spento)")
                            } else if cs.kerf > 0.0 {
                                tr("Verso l'esterno")
                            } else {
                                tr("Verso l'interno")
                            };
                            ui.label(egui::RichText::new(dir).color(crate::theme::p().text_dim));
                        });
                        ui.end_row();
                        ui.label(tr("Modalità perforazione"));
                        ui.horizontal(|ui| {
                            changed |= switch(ui, &mut cs.perforate, "").changed();
                            ui.label(tr("Taglio"));
                            changed |= ui.add_enabled(cs.perforate, dv(&mut cs.perf_len).speed(0.01).range(0.01..=100.0).max_decimals(2)).changed();
                            ui.label(tr("Salta"));
                            changed |= ui.add_enabled(cs.perforate, dv(&mut cs.perf_skip).speed(0.01).range(0.01..=100.0).max_decimals(2)).changed();
                        });
                        ui.end_row();
                        // Dot Mode for DSP controllers (the person): stop and fire every spacing
                        ui.label(tr("Modalità punto")).on_hover_text(tr("Il laser si ferma a ogni spaziatura lungo il tracciato e spara per il tempo del punto, invece di tagliare di continuo (controller DSP). Per una linea tratteggiata senza fermare la testa usa la Modalità perforazione."));
                        ui.horizontal(|ui| {
                            changed |= switch(ui, &mut cs.line_dot, "").changed();
                            ui.label(tr("Tempo punto (ms)"));
                            changed |= ui.add_enabled(cs.line_dot, dv(&mut cs.dot_time_ms).speed(0.05).range(0.0..=1000.0).max_decimals(2)).changed();
                            ui.label(tr("Spaziatura punti (mm)"));
                            changed |= ui.add_enabled(cs.line_dot, dv(&mut cs.dot_spacing).speed(0.005).range(0.01..=5.0).max_decimals(3)).changed();
                            if cs.line_dot && cs.dot_time_ms <= 0.0 {
                                ui.label(egui::RichText::new("⚠").color(Color32::from_rgb(240, 180, 40))).on_hover_text(tr("Con tempo punto 0 ms il laser non si accende: imposta un tempo."));
                            }
                        });
                        ui.end_row();
                    } else {
                        ui.label(tr("Intervallo (mm)"));
                        ui.horizontal(|ui| {
                            changed |= ui.add(dv(&mut cs.interval).speed(0.005).range(0.01..=5.0).max_decimals(3)).changed();
                            ui.label(egui::RichText::new(trf("= {} linee per pollice", &[&format!("{:.0}", 25.4 / cs.interval)])).color(crate::theme::p().text_dim));
                        });
                        ui.end_row();
                        ui.label(tr("Angolo di scansione (°)"));
                        changed |= ui.add(dv(&mut cs.angle).speed(1.0).range(-180.0..=180.0)).changed();
                        ui.end_row();
                        ui.label(tr("Scansione"));
                        ui.horizontal(|ui| {
                            changed |= switch(ui, &mut cs.bidir, tr("Bidirezionale")).changed();
                            if cs.mode == CutMode::Fill {
                                changed |= switch(ui, &mut cs.crosshatch, tr("Tratteggio incrociato")).changed();
                            }
                        });
                        ui.end_row();
                    }

                });
                if line && !app.prefs.beginner_mode {
                    ui.add_space(6.0);
                    ui.group(|ui| {
                        ui.horizontal(|ui| {
                            changed |= switch(ui, &mut cs.tabs_enabled, egui::RichText::new(tr("Linguette / Ponti")).strong()).changed();
                        });
                        ui.add_enabled_ui(cs.tabs_enabled, |ui| {
                            egui::Grid::new("editor_tabs").num_columns(2).spacing(vec2(12.0, 6.0)).show(ui, |ui| {
                                ui.label(tr("Generazione"));
                                ui.horizontal(|ui| {
                                    // TabGenChanged 0x100b8af30: leaving manual mode with tabs placed asks first
                                    if ui.radio(!cs.manual_tabs, tr("Automatica")).clicked() && cs.manual_tabs {
                                        if manual_tab_count > 0 {
                                            confirm_auto = true;
                                        } else {
                                            cs.manual_tabs = false;
                                            changed = true;
                                        }
                                    }
                                    changed |= ui.radio_value(&mut cs.manual_tabs, true, tr("Manuale")).changed();
                                });
                                ui.end_row();
                                ui.label(tr("Dimensione linguetta (mm)"));
                                changed |= ui.add(dv(&mut cs.tab_size).speed(0.01).range(0.01..=50.0).max_decimals(2)).changed();
                                ui.end_row();
                                ui.add_enabled_ui(!cs.manual_tabs, |ui| {
                                    changed |= ui.radio_value(&mut cs.tabs_use_spacing, true, tr("Spaziatura uniforme (mm)")).changed();
                                });
                                changed |= ui.add_enabled(!cs.manual_tabs && cs.tabs_use_spacing, dv(&mut cs.tab_spacing).speed(0.5).range(1.0..=1000.0).max_decimals(2)).changed();
                                ui.end_row();
                                ui.add_enabled_ui(!cs.manual_tabs, |ui| {
                                    // UpdateTabsUI 0x100b87bf0: "Tab Count" when spacing is off, "Min Tabs" when it is on
                                    changed |= ui.radio_value(&mut cs.tabs_use_spacing, false, tr("Linguette per forma")).changed();
                                });
                                ui.horizontal(|ui| {
                                    ui.label(if cs.tabs_use_spacing { tr("Min linguette") } else { tr("Numero linguette") });
                                    if ui.add_enabled(!cs.manual_tabs, egui::DragValue::new(&mut cs.tab_count).range(1..=100)).changed() {
                                        changed = true;
                                        // on_sbTabCount 0x100b8bcf8: max never below the count
                                        if cs.tab_count_max < cs.tab_count {
                                            cs.tab_count_max = cs.tab_count;
                                        }
                                    }
                                });
                                ui.end_row();
                                ui.add_enabled_ui(!cs.manual_tabs, |ui| {
                                    changed |= switch(ui, &mut cs.limit_max_tabs, tr("Limita linguette max")).changed();
                                });
                                if ui.add_enabled(!cs.manual_tabs && cs.tabs_use_spacing && cs.limit_max_tabs, egui::DragValue::new(&mut cs.tab_count_max).range(1..=100)).changed() {
                                    changed = true;
                                    if cs.tab_count_max < cs.tab_count {
                                        cs.tab_count_max = cs.tab_count;
                                    }
                                }
                                ui.end_row();
                                changed |= switch(ui, &mut cs.tab_power_enabled, tr("Potenza taglio linguette (%)")).changed();
                                changed |= ui.add_enabled(cs.tab_power_enabled, dv(&mut cs.tab_cut_power).speed(0.5).range(0.0..=100.0)).changed();
                                ui.end_row();
                            });
                            ui.horizontal(|ui| {
                                if ui.button(tr("Cancella linguette")).clicked() {
                                    action = Some("clear_tabs");
                                }
                                changed |= switch(ui, &mut cs.skip_inner_tabs, tr("Ignora forme interne")).changed();
                            });
                            if cs.manual_tabs {
                                ui.horizontal(|ui| {
                                    ui.label(trf("Linguette posizionate: {}", &[&manual_tab_count.to_string()]));
                                    if ui.button(tr("Posiziona sul disegno")).clicked() {
                                        action = Some("tab_tool");
                                    }
                                });
                                ui.label(egui::RichText::new(tr("Strumento Linguette: clic sul contorno per aggiungere, trascina per spostare, Ctrl/Cmd-clic o doppio clic per togliere.")).color(crate::theme::p().text_dim).small());
                            }
                        });
                    });
                }
            } else {
                egui::Grid::new("editor_adv").num_columns(2).spacing(vec2(12.0, 6.0)).show(ui, |ui| {
                    if line {
                        ui.label(tr("Sovrataglio (mm)"));
                        changed |= ui.add(dv(&mut cs.overcut).speed(0.05).range(0.0..=100.0).max_decimals(2)).changed();
                        ui.end_row();
                        changed |= switch(ui, &mut cs.lead_in, tr("Aggiungi lead-in")).changed();
                        ui.horizontal(|ui| {
                            ui.label(tr("Lunghezza"));
                            changed |= ui.add_enabled(cs.lead_in, dv(&mut cs.lead_in_len).speed(0.05).range(0.0..=100.0).max_decimals(2)).changed();
                            ui.label(tr("Angolo"));
                            changed |= ui.add_enabled(cs.lead_in, dv(&mut cs.lead_in_angle).speed(1.0).range(0.0..=180.0)).changed();
                        });
                        ui.end_row();
                        changed |= switch(ui, &mut cs.lead_out, tr("Aggiungi lead-out")).changed();
                        ui.horizontal(|ui| {
                            ui.label(tr("Lunghezza"));
                            changed |= ui.add_enabled(cs.lead_out, dv(&mut cs.lead_out_len).speed(0.05).range(0.0..=100.0).max_decimals(2)).changed();
                        });
                        ui.end_row();
                        ui.label(tr("Stile Lead In/Out"));
                        ui.add_enabled_ui(cs.lead_in || cs.lead_out, |ui| {
                            ui.horizontal(|ui| {
                                changed |= ui.radio_value(&mut cs.lead_style, LeadStyle::Line, tr("Linea")).changed();
                                changed |= ui.radio_value(&mut cs.lead_style, LeadStyle::Arc, tr("Arco")).changed();
                            });
                        });
                        ui.end_row();
                    } else {
                        ui.label(tr("Overscan"));
                        ui.horizontal(|ui| {
                            changed |= switch(ui, &mut cs.overscan, "").changed();
                            changed |= ui.add_enabled(cs.overscan, dv(&mut cs.overscan_percent).speed(0.1).range(0.0..=50.0).suffix(tr(" % della velocità"))).changed();
                        });
                        ui.end_row();
                    }
                });
            }
            ui.separator();
            ui.horizontal(|ui| {
                if ui.button(tr("Resetta a predefinito")).clicked() {
                    action = Some("reset");
                }
                if ui.button(tr("Rendi predefinito")).clicked() {
                    action = Some("default");
                }
                if ui.button(tr("Rendi predefinito per tutti")).clicked() {
                    action = Some("default_all");
                }
            });
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.button(tr("OK")).clicked() {
                    action = Some("ok");
                }
                if ui.button(crate::i18n::cancel()).clicked() {
                    action = Some("cancel");
                }
            });
            }
        });
        app.editor_tab = tab;
        if confirm_auto {
            let mut answer: Option<bool> = None;
            theme::centered(ctx, "confirm_auto_tabs_win", egui::Window::new(tr("Linguette automatiche")).collapsible(false).resizable(false)).show(ctx, |ui| {
                ui.label(tr("Passando alle linguette automatiche verranno eliminate le linguette manuali. Continuare?"));
                ui.horizontal(|ui| {
                    if ui.button(tr("Sì")).clicked() {
                        answer = Some(true);
                    }
                    if ui.button(tr("No")).clicked() {
                        answer = Some(false);
                    }
                });
            });
            if let Some(yes) = answer {
                confirm_auto = false;
                if yes {
                    action = Some("auto_tabs");
                }
            }
        }
        ctx.data_mut(|d| d.insert_temp(confirm_id, confirm_auto));
        match action {
            Some("clear_tabs") | Some("auto_tabs") => {
                app.checkpoint_now();
                for s in app.doc.shapes.iter_mut().filter(|s| s.layer == l) {
                    s.tabs.clear();
                }
                if action == Some("auto_tabs") {
                    cs.manual_tabs = false;
                } else if !cs.manual_tabs {
                    cs.tabs_enabled = false;
                }
                changed = true;
            }
            Some("tab_tool") => {
                app.tool = Tool::Tabs;
            }
            Some("reset") => {
                let name = cs.name.clone();
                cs = match app.test_edit {
                    // a material-test setting goes back to the test's own default
                    Some(k) => {
                        let d = crate::lasertest::MaterialTest::new(&app.doc.device);
                        [d.material, d.text, d.border][k.min(2)].clone()
                    }
                    None => app.cut_defaults.get(&l).cloned().unwrap_or_default(),
                };
                cs.name = name;
                changed = true;
            }
            // a material-test setting is not a project layer: it isn't made a default
            Some("default") | Some("default_all") if app.test_edit.is_some() || app.lib_edit.is_some() => {
                app.status = tr("Le impostazioni del test materiale si salvano con l'icona Salva della finestra del test").to_string();
            }
            Some("default") => {
                app.cut_defaults.insert(l, cs.clone());
                crate::i18n::save_cut_defaults(&app.cut_defaults);
                app.status = tr("Impostazioni salvate come predefinite per questo livello").to_string();
            }
            Some("default_all") => {
                for i in 0..app.doc.layers.len() {
                    let mut d = cs.clone();
                    d.name = app.doc.layers[i].name.clone();
                    app.cut_defaults.insert(i, d);
                }
                crate::i18n::save_cut_defaults(&app.cut_defaults);
                app.status = tr("Impostazioni salvate come predefinite per tutti i livelli").to_string();
            }
            _ => {}
        }
        if changed {
            if cs.min_power > cs.max_power {
                cs.min_power = cs.max_power;
            }
            cs.mode = app.doc.row_art(row).clamp(cs.mode);
            app.checkpoint(ctx.cumulative_frame_nr());
            *app.doc.row_cut_mut(row) = cs;
        }
        let cancel = action == Some("cancel") || !open;
        if cancel {
            if let Some((i, orig)) = app.editor_orig.take() {
                if serde_json::to_string(app.doc.row_cut(i)).ok() != serde_json::to_string(&orig).ok() {
                    app.checkpoint(ctx.cumulative_frame_nr());
                    *app.doc.row_cut_mut(i) = orig;
                }
            }
        }
        if cancel || action == Some("ok") {
            app.editor_layer = None;
            app.editor_orig = None;
        }
    }

}

pub fn windows(app: &mut RayEtch, ctx: &egui::Context) {
    crate::framing::windows(app, ctx);
    crate::devices::no_device_window(app, ctx);
    crate::movepanel::positions_window(app, ctx);
    offset_window(app, ctx);
    crate::editops::windows(app, ctx);
    crate::filemenu::notes_window(app, ctx);
    crate::hotkeys::window(app, ctx);
    crate::bundles::windows(app, ctx);
    crate::beginner::align_window(app, ctx);
    crate::toolsmenu::slot_window(app, ctx);
    crate::organize::windows(app, ctx);
    crate::nesting::windows(app, ctx);
    crate::export::window(app, ctx);
    crate::lasertools::windows(app, ctx);
    // the cameras (pictures in, head moves), the macros' windows and keys, the file list
    app.camera_tick(ctx);
    app.cam_pnc_tick();
    crate::camera_ui::windows(app, ctx);
    crate::macros::windows(app, ctx);
    crate::macros::shortcuts(app, ctx);
    crate::webtools::manage_window(app, ctx);
    crate::webtools::pump(app, ctx);
    crate::bugreport::window(app, ctx);
    undo_history_window(app, ctx);
    crate::barcode::window(app, ctx);
    if app.lib_edit.is_some() {
        crate::material_lib::entry_editor(app, ctx);
    } else if app.test_edit.is_some() && app.material_test.is_some() {
        test_setting_editor(app, ctx);
    } else {
        app.test_edit = None;
        layer_editor(app, ctx);
    }

    // Impostazioni della periferica: the original's four tabs (device_ui.rs)
    crate::device_ui::window(app, ctx);

    // Impostazioni: the original's six tabs (settings_ui.rs)
    crate::settings_ui::window(app, ctx);
    crate::settings_ui::text_edit_window(app, ctx);

    if app.show_about {
        let mut open = true;
        theme::centered(ctx, "about", egui::Window::new(tr("Informazioni su RayEtch")).open(&mut open).resizable(false).collapsible(false)).show(ctx, |ui| {
            // same order as the original's About page (HelpDialog::HelpDialog 0x100c1a2b8): who made it,
            // when it was built (UTC), the licence, then the third-party components with their licences.
            // The original's "License Validation Date" lines are left out: RayEtch needs no licence key.
            ui.heading(egui::RichText::new(format!("◆ RayEtch {}", crate::update::current())).color(ACCENT));
            ui.label(tr("Software libero per progettare e controllare laser."));
            ui.add_space(6.0);
            ui.label("Copyright © 2026 servimmagine");
            ui.horizontal(|ui| {
                ui.label(egui::RichText::new(tr("Compilato il:")).strong());
                ui.label(format!("{} UTC", env!("RAYETCH_BUILD_UTC")));
            });
            if let Some(g) = crate::GRAPHICS.get().filter(|g| !g.is_empty()) {
                ui.horizontal_wrapped(|ui| {
                    ui.label(egui::RichText::new(tr("Grafica:")).strong());
                    ui.label(g.as_str());
                });
            }
            ui.add_space(6.0);
            ui.label(tr("Licenza open source Apache 2.0: libero da usare, copiare e modificare. Nessuna prova a tempo, nessuna attivazione."));
            ui.label(egui::RichText::new(tr("Controller supportati: GRBL (G-code via porta seriale).")).color(crate::theme::p().text_dim));
            ui.add_space(8.0);
            ui.label(egui::RichText::new(tr("Componenti di terze parti")).strong());
            for (name, licence, url) in THIRD_PARTY {
                ui.horizontal(|ui| {
                    ui.label("•");
                    ui.hyperlink_to(egui::RichText::new(*name).strong(), *url);
                    ui.label(egui::RichText::new(*licence).color(crate::theme::p().text_dim));
                });
            }
        });
        if !open {
            app.show_about = false;
        }
    }

    updates_window(app, ctx);
    crate::devices::window(app, ctx);
    crate::combine::assistant_window(app, ctx);
    crate::preview::window(app, ctx);
}

/// Help > Updates (CheckForUpdatesDialog::download_complete 0x10079e06c: "Your version is up to date." /
/// "A newer version (%1) is available - would you like to download it?"). The daily quiet check
/// opens it only when something newer was found.
fn updates_window(app: &mut RayEtch, ctx: &egui::Context) {
    use crate::update::State;
    let state = app.updates.state();
    if app.updates.quiet && matches!(state, State::Newer(_) | State::Installed { .. } | State::InstallFailed { .. }) {
        app.updates.quiet = false;
        app.show_updates = true;
    }
    if !app.show_updates {
        return;
    }
    let (mut install, mut restart, mut later) = (None, None, false);
    let busy = matches!(state, State::Downloading { .. } | State::Installing(_));
    let mut open = true;
    theme::centered(ctx, "updates", egui::Window::new(tr("Aggiornamenti")).open(&mut open).resizable(false).collapsible(false).default_width(460.0)).show(ctx, |ui| {
        ui.horizontal(|ui| {
            ui.label(egui::RichText::new(tr("Versione installata:")).strong());
            ui.label(crate::update::current());
            if crate::update::current().contains("beta") {
                ui.label(egui::RichText::new(" BETA ").color(Color32::WHITE).background_color(ACCENT).small());
            }
        });
        ui.add_space(8.0);
        match &state {
            State::Idle | State::Checking => {
                ui.horizontal(|ui| {
                    ui.spinner();
                    ui.label(tr("Controllo su GitHub…"));
                });
            }
            State::UpToDate => {
                ui.label(tr("La tua versione è aggiornata."));
            }
            State::NoReleases => {
                ui.label(tr("Non ci sono ancora versioni pubblicate su GitHub."));
            }
            State::Failed(e) => {
                ui.label(tr("Impossibile controllare gli aggiornamenti. Verifica la connessione a internet."));
                ui.label(egui::RichText::new(e).small().color(crate::theme::p().text_dim));
            }
            State::Newer(r) => {
                ui.label(egui::RichText::new(crate::i18n::trf("È disponibile una nuova versione ({}).", &[&r.version])).strong().color(ACCENT));
                if r.beta {
                    ui.label(egui::RichText::new(tr("È una versione beta: prova sempre l'anteprima prima di usare il laser.")).color(crate::theme::p().text_dim));
                }
                ui.add_space(4.0);
                ui.label(egui::RichText::new(&r.name).strong());
                if !r.notes.trim().is_empty() {
                    egui::ScrollArea::vertical().max_height(180.0).show(ui, |ui| {
                        ui.label(r.notes.trim());
                    });
                }
                ui.add_space(6.0);
                let self_install = crate::update::can_self_install();
                ui.horizontal(|ui| {
                    if let Some((file, url)) = &r.asset {
                        if self_install {
                            if ui.add(egui::Button::new(egui::RichText::new(tr("Scarica e installa")).color(Color32::WHITE)).fill(ACCENT)).on_hover_text(file).clicked() {
                                install = Some(r.clone());
                            }
                        } else if ui.add(egui::Button::new(egui::RichText::new(tr("Scarica")).color(Color32::WHITE)).fill(ACCENT)).on_hover_text(file).clicked() {
                            ctx.open_url(egui::OpenUrl::new_tab(url));
                        }
                    }
                    if ui.button(tr("Apri la pagina della versione")).clicked() {
                        ctx.open_url(egui::OpenUrl::new_tab(&r.page));
                    }
                });
                if let (Some(_), Some((path, admin, elsewhere))) = (&r.asset, crate::update::install_info()) {
                    let dim = crate::theme::p().text_dim;
                    if crate::update::translocated() {
                        // macOS runs a downloaded copy from a hidden read-only folder: it can't be replaced
                        ui.label(egui::RichText::new(tr("RayEtch è aperto dalla cartella in cui è stato scaricato, e macOS non permette di sostituire quella copia nemmeno con la password. L'aggiornamento va nella cartella Applicazioni: da lì in poi apri RayEtch da Applicazioni.")).small().color(dim));
                    }
                    if elsewhere {
                        ui.label(egui::RichText::new(crate::i18n::trf("Verrà installata in {} e aperta da lì.", &[&path.display()])).small().color(dim));
                    }
                    if admin {
                        ui.label(egui::RichText::new(tr("La cartella è protetta: il sistema ti chiederà la password di amministratore.")).small().color(dim));
                    }
                }
                if r.asset.is_some() && !self_install {
                    ui.label(egui::RichText::new(tr("Questa copia non può aggiornarsi da sola (cartella protetta o versione di sviluppo): scarica il pacchetto e sostituiscilo a mano.")).small().color(crate::theme::p().text_dim));
                }
                if r.asset.is_none() {
                    ui.label(egui::RichText::new(tr("Questa versione non ha ancora un pacchetto per il tuo sistema.")).small().color(crate::theme::p().text_dim));
                }
            }
            State::Downloading { release, file, total } => {
                let done = std::fs::metadata(file).map(|m| m.len()).unwrap_or(0);
                ui.label(crate::i18n::trf("Download di RayEtch {}…", &[&release.version]));
                let mb = |b: u64| b as f64 / 1_048_576.0;
                let bar = if *total > 0 {
                    egui::ProgressBar::new((done as f32 / *total as f32).min(1.0)).text(format!("{:.1} / {:.1} MB", mb(done), mb(*total)))
                } else {
                    egui::ProgressBar::new(0.0).animate(true).text(format!("{:.1} MB", mb(done)))
                };
                ui.add(bar.desired_width(420.0));
                ctx.request_repaint_after(std::time::Duration::from_millis(200));
            }
            State::Installing(release) => {
                ui.horizontal(|ui| {
                    ui.spinner();
                    ui.label(crate::i18n::trf("Installazione di RayEtch {}…", &[&release.version]));
                });
            }
            State::Installed { version, relaunch } => {
                ui.label(egui::RichText::new(crate::i18n::trf("RayEtch {} è installato.", &[version])).strong().color(ACCENT));
                ui.label(tr("Riavvia per usare la nuova versione. Se ci sono modifiche non salvate, RayEtch te lo chiede prima."));
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    if ui.add(egui::Button::new(egui::RichText::new(tr("Riavvia ora")).color(Color32::WHITE)).fill(ACCENT)).clicked() {
                        restart = Some(relaunch.clone());
                    }
                    if ui.button(tr("Più tardi")).clicked() {
                        later = true;
                    }
                });
            }
            State::InstallFailed { release, error } => {
                ui.label(tr("L'aggiornamento non è riuscito: la versione installata non è stata toccata."));
                ui.label(egui::RichText::new(error).small().color(crate::theme::p().text_dim));
                ui.horizontal(|ui| {
                    if ui.button(tr("Riprova")).clicked() {
                        install = Some(release.clone());
                    }
                    if ui.button(tr("Apri la pagina della versione")).clicked() {
                        ctx.open_url(egui::OpenUrl::new_tab(&release.page));
                    }
                });
            }
        }
        ui.add_space(10.0);
        ui.separator();
        ui.horizontal(|ui| {
            let checking = busy || matches!(state, State::Checking | State::Installed { .. });
            if ui.add_enabled(!checking, egui::Button::new(tr("Controlla di nuovo"))).clicked() {
                app.updates.start(ctx, false);
            }
            if ui.button(tr("Tutte le versioni")).clicked() {
                ctx.open_url(egui::OpenUrl::new_tab(crate::update::RELEASES_PAGE));
            }
        });
        let mut auto = crate::i18n::load_json::<bool>("update_auto.json").unwrap_or(true);
        if switch(ui, &mut auto, tr("Controlla gli aggiornamenti una volta al giorno")).changed() {
            crate::i18n::save_json("update_auto.json", &auto);
        }
    });
    if let Some(r) = install {
        app.updates.install(ctx, r);
    }
    if let Some(path) = restart {
        // started as RayEtch exits (on_exit), after the save question if one is needed
        app.relaunch_on_exit = Some(path);
        app.request_close(crate::app::PendingClose::Quit, ctx);
    }
    // a download or install keeps going if the window is closed; it reopens when it ends
    if !open || later {
        app.show_updates = false;
        if busy {
            app.updates.quiet = true;
        }
    }
}
