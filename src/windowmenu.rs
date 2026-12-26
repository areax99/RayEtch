//! The Finestra menu (reference picture 41): layout, preview and zoom, the display style, the
//! toolbars and the panels. Ticks show what is on; a click turns it on or off.

use crate::app::{RayEtch, RightTab};
use crate::filemenu::FileRow;
use crate::i18n::tr;
use eframe::egui;

fn mark(on: bool, l: &str) -> String {
    if on { format!("✓ {l}") } else { format!("    {l}") }
}

/// The toolbars and panels: (menu id, label, where its tick lives).
fn toggles() -> Vec<(&'static str, &'static str, fn(&mut crate::prefs::Shown) -> &mut bool)> {
    vec![
        ("show_main", tr("Principale"), |s| &mut s.main),
        ("show_numeric", tr("Modifiche numeriche"), |s| &mut s.numeric),
        ("show_creation", tr("Strumenti di creazione"), |s| &mut s.creation),
        ("show_text", tr("Opzioni testo"), |s| &mut s.text_options),
        ("show_modifiers", tr("Modificatori"), |s| &mut s.modifiers),
        ("show_arrange", tr("Organizza"), |s| &mut s.arrange),
        ("show_distribute", tr("Disponi (lungo)"), |s| &mut s.distribute),
        ("show_palette", tr("Tavolozza colori"), |s| &mut s.palette),
        ("show_docking", tr("Aggancio pannelli"), |s| &mut s.docking),
        ("show_modes", tr("Modalità"), |s| &mut s.modes),
    ]
}

/// The panels: (menu id, label, tick, the tab it opens). None for the Tagli / Livelli list.
fn docks() -> Vec<(&'static str, &'static str, fn(&mut crate::prefs::Shown) -> &mut bool, Option<RightTab>)> {
    vec![
        ("dock_cuts", tr("Tagli / Livelli"), |s| &mut s.cuts, None),
        ("dock_laser", tr("Laser"), |s| &mut s.laser, Some(RightTab::Laser)),
        ("dock_library", tr("Libreria dei materiali"), |s| &mut s.library, Some(RightTab::Library)),
        ("dock_move", tr("Sposta"), |s| &mut s.move_tab, Some(RightTab::Move)),
        ("dock_console", tr("Console"), |s| &mut s.console, Some(RightTab::Console)),
        ("dock_shape", tr("Proprietà forma"), |s| &mut s.shape, Some(RightTab::Shape)),
        ("dock_vartext", tr("Testo variabile"), |s| &mut s.var_text, Some(RightTab::VarText)),
        ("dock_art", tr("Libreria artistica"), |s| &mut s.art, None),
        ("dock_camera_pnc", tr("Telecamera Stampa e taglia (Labs)"), |s| &mut s.camera_pnc, Some(RightTab::CameraPnc)),
        ("dock_cameras", tr("Telecamere/Sovrapposizioni"), |s| &mut s.cameras, Some(RightTab::Cameras)),
        ("dock_files", tr("Elenco file"), |s| &mut s.files, Some(RightTab::Files)),
        ("dock_macros", tr("Macro"), |s| &mut s.macros, Some(RightTab::Macros)),
    ]
}

/// The original's panels RayEtch doesn't have yet: listed greyed out, in the original's order.
const NOT_YET: [(&str, &str); 0] = [];

pub fn rows(app: &RayEtch) -> Vec<FileRow> {
    rows_from(&app.prefs, !app.selection.is_empty(), app.can("preview"))
}

/// The rows from the settings alone (the macOS menu bar is built without the app at hand; its
/// items are greyed out by RayEtch::can afterwards).
pub fn rows_from(p: &crate::prefs::Prefs, _has_sel: bool, can_preview: bool) -> Vec<FileRow> {
    let mac = cfg!(target_os = "macos");
    let k = |m: &'static str, o: &'static str| if mac { m } else { o };
    let mut shown = p.shown.clone();
    let it = |id: &str, label: String, keys: &'static str, on: bool| FileRow::Item(id.into(), label, crate::hotkeys::label(id, keys), on);
    let mut v = vec![
        it("reset_layout", tr("Reimposta layout predefinito").into(), "", true),
        FileRow::Sep,
        it("preview", tr("Anteprima").into(), k("⌥P", "Alt+P"), can_preview),
        it("fit", tr("Zoom pagina").into(), k("⌘0", "Ctrl+0"), true),
        it("zoom_in", tr("Zoom avanti").into(), k("⌘+", "Ctrl++"), true),
        it("zoom_out", tr("Zoom indietro").into(), k("⌘−", "Ctrl+-"), true),
        it("zoom_sel", tr("Zoom sulla selezione").into(), k("⇧⌘A", "Ctrl+Maiusc+A"), true),
        FileRow::Sep,
    ];
    let mut styles = Vec::new();
    for (id, l, fill, thick) in [
        ("style_wire_thick", tr("- Reticolo / Spesso"), false, true),
        ("style_wire_smooth", tr("- Reticolo / Liscio"), false, false),
        ("style_fill_thick", tr("- Riempimento / Spesso"), true, true),
        ("style_fill_smooth", tr("- Riempimento / Uniforme"), true, false),
    ] {
        styles.push(it(id, mark(p.filled_rendering == fill && p.thick_lines == thick, l), "", true));
    }
    // the four styles in a submenu, so the menu fits the screen (the person's suggestion)
    v.push(FileRow::Sub(tr("Stile visualizzazione").into(), styles));
    v.push(it("toggle_fill", tr("Attiva / disattiva Wireframe / Riempito").into(), k("⌥⇧W", "Alt+Maiusc+W"), true));
    v.push(it("toggle_docks", tr("Attiva/disattiva pannelli laterali").into(), "F12", true));
    v.push(FileRow::Sep);
    for (id, l, f) in toggles() {
        let on = *f(&mut shown);
        v.push(it(id, mark(on, l), "", true));
    }
    v.push(FileRow::Sep);
    // the panels, in the original's (alphabetical) order, the ones RayEtch hasn't got greyed out
    let mut panels: Vec<(String, FileRow)> = Vec::new();
    for (id, l) in NOT_YET {
        panels.push((tr(l).to_string(), it(id, mark(false, tr(l)), "", false)));
    }
    for (id, l, f, _) in docks() {
        let on = *f(&mut shown);
        panels.push((l.to_string(), it(id, mark(on, l), "", true)));
    }
    // Pages: the page tabs (Impostazioni editor › "Mostra le linguette di selezione delle pagine")
    panels.push((tr("Pagine").to_string(), it("dock_pages", mark(p.show_page_tabs, tr("Pagine")), "", true)));
    let order = ["Libreria artistica", "Telecamera Stampa e taglia (Labs)", "Telecamere/Sovrapposizioni", "Console", "Tagli / Livelli", "Laser", "Elenco file", "Macro", "Libreria dei materiali", "Sposta", "Pagine", "Proprietà forma", "Testo variabile"];
    panels.sort_by_key(|(l, _)| order.iter().position(|o| tr(o) == l).unwrap_or(99));
    v.extend(panels.into_iter().map(|p| p.1));
    v
}

/// The toolbars and panels as the right-click menu's Finestra submenu lists them (reference
/// picture 37, the original's order): (menu id, label, shown, available).
pub fn panel_list(app: &RayEtch) -> Vec<(&'static str, &'static str, bool, bool)> {
    let mut shown = app.prefs.shown.clone();
    let mut all: Vec<(&'static str, &'static str, bool, bool)> = NOT_YET.iter().map(|(id, l)| (*id, tr(l), false, false)).collect();
    for (id, l, f) in toggles() {
        all.push((id, l, *f(&mut shown), true));
    }
    for (id, l, f, _) in docks() {
        all.push((id, l, *f(&mut shown), true));
    }
    let order = [
        "dock_art", "show_arrange", "show_distribute", "show_modifiers", "dock_camera_pnc", "dock_cameras", "dock_console", "dock_macros", "dock_cuts", "show_palette", "show_docking",
        "dock_laser", "dock_files", "dock_library", "show_main", "show_modes", "show_numeric", "dock_move", "dock_shape", "show_text", "show_creation", "dock_vartext",
    ];
    all.sort_by_key(|r| order.iter().position(|o| *o == r.0).unwrap_or(99));
    all
}

/// Run a Finestra item; false when `id` isn't one of them.
pub fn run(app: &mut RayEtch, ctx: &egui::Context, id: &str) -> bool {
    let style = |app: &mut RayEtch, fill: bool, thick: bool| {
        app.prefs.filled_rendering = fill;
        app.prefs.thick_lines = thick;
    };
    match id {
        "style_wire_thick" => style(app, false, true),
        "style_wire_smooth" => style(app, false, false),
        "style_fill_thick" => style(app, true, true),
        "style_fill_smooth" => style(app, true, false),
        "toggle_fill" => app.prefs.filled_rendering = !app.prefs.filled_rendering,
        "toggle_docks" => app.prefs.shown.side_panels = !app.prefs.shown.side_panels,
        "zoom_sel" => zoom_to_selection(app),
        "dock_pages" => app.prefs.show_page_tabs = !app.prefs.show_page_tabs,
        _ => {
            if let Some((_, _, f)) = toggles().into_iter().find(|t| t.0 == id) {
                let b = f(&mut app.prefs.shown);
                *b = !*b;
            } else if let Some((_, _, f, tab)) = docks().into_iter().find(|t| t.0 == id) {
                let b = f(&mut app.prefs.shown);
                *b = !*b;
                let on = *b;
                app.prefs.shown.side_panels = true;
                if let Some(t) = tab {
                    if on {
                        app.right_tab = t;
                    } else if app.right_tab == t {
                        if let Some(next) = visible_tabs(app).first() {
                            app.right_tab = *next;
                        }
                    }
                }
            } else {
                return false;
            }
        }
    }
    // a test run (--screenshot) never writes the person's settings
    if app.screenshot.is_none() {
        app.prefs.save();
    }
    crate::prefs::set_current(&app.prefs);
    app.menu_dirty = true;
    ctx.request_repaint();
    true
}

/// The tabs of the right panel that are shown, in order.
pub fn visible_tabs(app: &RayEtch) -> Vec<RightTab> {
    let s = &app.prefs.shown;
    [
        (RightTab::Laser, s.laser),
        (RightTab::Library, s.library),
        (RightTab::Move, s.move_tab),
        (RightTab::Console, s.console),
        (RightTab::Shape, s.shape),
        (RightTab::VarText, s.var_text),
        (RightTab::Cameras, s.cameras),
        (RightTab::CameraPnc, s.camera_pnc),
        (RightTab::Files, s.files),
        (RightTab::Macros, s.macros),
    ]
    .into_iter()
    .filter(|t| t.1)
    .map(|t| t.0)
    .collect()
}

/// "Zoom sulla selezione" (⇧⌘A): the selection fills the drawing area with a small margin; with
/// nothing selected, the whole drawing (the person asked).
pub fn zoom_to_selection(app: &mut RayEtch) {
    let ids: Vec<u64> = if app.selection.is_empty() { app.doc.shapes.iter().map(|s| s.id).collect() } else { app.selection.clone() };
    let b = app.doc.bbox_of(&ids);
    if !b.is_valid() {
        return;
    }
    let area = app.view.last_area;
    let (w, h) = (b.w().max(1.0) as f32, b.h().max(1.0) as f32);
    let z = ((area.x / w).min(area.y / h) * SELECTION_ZOOM_FILL).clamp(crate::canvas::ZOOM_MIN, crate::canvas::ZOOM_MAX);
    let c = b.center();
    app.view.zoom = z;
    app.view.auto_fit = false;
    app.view.offset = egui::vec2(area.x / 2.0 - c[0] as f32 * z, area.y / 2.0 + c[1] as f32 * z);
}

/// How much of the drawing area a zoomed-to selection takes (RayEtch's own).
const SELECTION_ZOOM_FILL: f32 = 0.85;
