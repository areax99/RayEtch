//! Macro: buttons that send G-code the person writes (the original's UserMacros /
//! MacroEditDialog 0x100899ebc: "Etichetta pulsante", "Contenuto macro", "Tasto di scelta rapida"
//! with Cancella, the window titled "Nuova macro" or "Modifica macro", a red line under the key
//! when it is already taken). A click on a button, or its key, sends its lines to the laser.

use crate::app::RayEtch;
use crate::i18n::{tr, trf};
use eframe::egui::{self, RichText};
use serde::{Deserialize, Serialize};

/// Buttons per row in the panel.
pub const PER_ROW: usize = 3;
const FILE: &str = "macros.json";

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Default)]
#[serde(default)]
pub struct Macro {
    pub label: String,
    pub content: String,
    /// e.g. "Ctrl+Shift+F5"; empty: none
    pub shortcut: String,
}

#[derive(Default)]
pub struct Macros {
    pub list: Option<Vec<Macro>>,
    pub edit: Option<Edit>,
}

pub struct Edit {
    /// None: a new macro
    pub index: Option<usize>,
    pub m: Macro,
    pub recording: bool,
}

impl Macros {
    pub fn list(&mut self) -> &mut Vec<Macro> {
        self.list.get_or_insert_with(|| crate::i18n::load_json(FILE).unwrap_or_default())
    }
    fn save(&mut self) {
        let l = self.list().clone();
        crate::i18n::save_json(FILE, &l);
    }
}

/// A key with its modifiers as the shortcut is written.
pub fn key_text(m: egui::Modifiers, k: egui::Key) -> String {
    let mut s = String::new();
    if m.ctrl || (m.command && !cfg!(target_os = "macos")) {
        s.push_str("Ctrl+");
    }
    if m.mac_cmd {
        s.push_str("Cmd+");
    }
    if m.alt {
        s.push_str("Alt+");
    }
    if m.shift {
        s.push_str("Shift+");
    }
    s.push_str(k.name());
    s
}

/// The lines a macro sends: blank lines and ';' comments left out.
pub fn lines(content: &str) -> Vec<String> {
    content.lines().map(|l| l.trim()).filter(|l| !l.is_empty() && !l.starts_with(';')).map(|l| l.to_string()).collect()
}

impl RayEtch {
    pub fn run_macro(&mut self, i: usize) {
        let Some(m) = self.macros.list().get(i).cloned() else { return };
        if !crate::devicetypes::is_serial_gcode(&self.doc.device) {
            self.status = tr("Le macro inviano G-code: questo tipo di laser non lo accetta").into();
            return;
        }
        let l = lines(&m.content);
        if l.is_empty() {
            self.status = trf("La macro «{}» è vuota", &[&m.label]);
            return;
        }
        self.push_console(trf("Macro: {}", &[&m.label]));
        self.send_lines(l);
    }
}

pub fn panel(app: &mut RayEtch, ui: &mut egui::Ui) {
    let n = app.macros.list().len();
    if n == 0 {
        ui.label(RichText::new(tr("Nessuna macro. Una macro è un pulsante che invia al laser i comandi G-code che scrivi (per esempio accendere l'aria o andare in una posizione).")).color(crate::theme::p().text_dim));
        ui.add_space(4.0);
    }
    let w = ((ui.available_width() - 8.0 * (PER_ROW as f32 - 1.0)) / PER_ROW as f32).max(40.0);
    let mut action: Option<(&str, usize)> = None;
    let list = app.macros.list().clone();
    for row in list.chunks(PER_ROW).enumerate() {
        ui.horizontal(|ui| {
            for (k, m) in row.1.iter().enumerate() {
                let i = row.0 * PER_ROW + k;
                let label = if m.label.is_empty() { trf("Macro {}", &[&(i + 1).to_string()]) } else { m.label.clone() };
                let mut b = ui.add_sized([w, 26.0], egui::Button::new(label));
                if !m.shortcut.is_empty() {
                    b = b.on_hover_text(&m.shortcut);
                }
                if b.clicked() {
                    action = Some(("run", i));
                }
                b.context_menu(|ui| {
                    if ui.button(tr("Modifica")).clicked() {
                        action = Some(("edit", i));
                        ui.close();
                    }
                    if ui.button(tr("Duplica")).clicked() {
                        action = Some(("dup", i));
                        ui.close();
                    }
                    if ui.add_enabled(i > 0, egui::Button::new(tr("Sposta a sinistra"))).clicked() {
                        action = Some(("left", i));
                        ui.close();
                    }
                    if ui.add_enabled(i + 1 < n, egui::Button::new(tr("Sposta a destra"))).clicked() {
                        action = Some(("right", i));
                        ui.close();
                    }
                    ui.separator();
                    if ui.button(tr("Elimina")).clicked() {
                        action = Some(("delete", i));
                        ui.close();
                    }
                });
            }
        });
    }
    ui.add_space(4.0);
    if ui.button(tr("+ Nuova macro")).clicked() {
        action = Some(("new", 0));
    }
    ui.label(RichText::new(tr("Clic destro su un pulsante per modificarlo.")).color(crate::theme::p().text_dim));
    match action {
        Some(("run", i)) => app.run_macro(i),
        Some(("edit", i)) => {
            let m = app.macros.list()[i].clone();
            app.macros.edit = Some(Edit { index: Some(i), m, recording: false });
        }
        Some(("dup", i)) => {
            let mut m = app.macros.list()[i].clone();
            m.shortcut.clear();
            app.macros.list().insert(i + 1, m);
            app.macros.save();
        }
        Some(("left", i)) => {
            app.macros.list().swap(i, i - 1);
            app.macros.save();
        }
        Some(("right", i)) => {
            app.macros.list().swap(i, i + 1);
            app.macros.save();
        }
        Some(("delete", i)) => {
            app.macros.list().remove(i);
            app.macros.save();
        }
        Some(("new", _)) => app.macros.edit = Some(Edit { index: None, m: Macro::default(), recording: false }),
        _ => {}
    }
}

/// The key already used by another macro, if `key` is.
fn taken(list: &[Macro], key: &str, except: Option<usize>) -> Option<String> {
    if key.is_empty() {
        return None;
    }
    list.iter().enumerate().find(|(i, m)| Some(*i) != except && m.shortcut == key).map(|(_, m)| m.label.clone())
}

pub fn windows(app: &mut RayEtch, ctx: &egui::Context) {
    let Some(mut e) = app.macros.edit.take() else { return };
    let mut open = true;
    let mut ok = false;
    let mut cancel = false;
    // the next key pressed becomes the shortcut
    if e.recording {
        let got = ctx.input(|i| {
            i.events.iter().find_map(|ev| match ev {
                egui::Event::Key { key, pressed: true, modifiers, repeat: false, .. } => Some((*key, *modifiers)),
                _ => None,
            })
        });
        if let Some((k, m)) = got {
            if k != egui::Key::Escape {
                e.m.shortcut = key_text(m, k);
            }
            e.recording = false;
        }
    }
    let list = app.macros.list().clone();
    let clash = taken(&list, &e.m.shortcut, e.index);
    let title = if e.index.is_some() { tr("Modifica macro") } else { tr("Nuova macro") };
    crate::theme::centered(ctx, "macro_edit", egui::Window::new(title).open(&mut open).resizable(false).collapsible(false)).show(ctx, |ui| {
        ui.set_min_width(380.0);
        ui.label(tr("Etichetta pulsante"));
        ui.text_edit_singleline(&mut e.m.label);
        ui.add_space(4.0);
        ui.label(tr("Contenuto macro"));
        ui.add(egui::TextEdit::multiline(&mut e.m.content).font(egui::TextStyle::Monospace).desired_rows(8).desired_width(f32::INFINITY).hint_text("M8\nG0 X0 Y0"));
        ui.add_space(4.0);
        ui.label(tr("Tasto di scelta rapida"));
        ui.horizontal(|ui| {
            let shown = if e.recording { tr("Premi un tasto…").to_string() } else if e.m.shortcut.is_empty() { tr("(nessuno)").to_string() } else { e.m.shortcut.clone() };
            if ui.add_sized([220.0, 22.0], egui::Button::new(shown).selected(e.recording)).on_hover_text(tr("Clic, poi premi il tasto (con Ctrl, Alt o Maiusc se vuoi)")).clicked() {
                e.recording = !e.recording;
            }
            if ui.button(tr("Cancella")).on_hover_text(tr("Toglie il tasto di scelta rapida da questa macro")).clicked() {
                e.m.shortcut.clear();
                e.recording = false;
            }
        });
        if let Some(other) = &clash {
            ui.label(RichText::new(trf("Questo tasto è già usato dalla macro «{}»", &[other])).color(egui::Color32::from_rgb(220, 60, 60)));
        }
        ui.add_space(8.0);
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if ui.button(tr("Annulla")).clicked() {
                cancel = true;
            }
            if ui.add_enabled(clash.is_none(), egui::Button::new(tr("OK"))).clicked() {
                ok = true;
            }
        });
    });
    if ok {
        match e.index {
            Some(i) => app.macros.list()[i] = e.m,
            None => app.macros.list().push(e.m),
        }
        app.macros.save();
    } else if open && !cancel {
        app.macros.edit = Some(e);
    }
}

/// The macros' keys (not while typing, nor while a key is being set).
pub fn shortcuts(app: &mut RayEtch, ctx: &egui::Context) {
    if app.macros.edit.is_some() || ctx.egui_wants_keyboard_input() || crate::hotkeys::editing() {
        return;
    }
    let keys: Vec<String> = app.macros.list().iter().map(|m| m.shortcut.clone()).collect();
    if keys.iter().all(|k| k.is_empty()) {
        return;
    }
    let pressed: Vec<String> = ctx.input(|i| {
        i.events
            .iter()
            .filter_map(|ev| match ev {
                egui::Event::Key { key, pressed: true, modifiers, repeat: false, .. } => Some(key_text(*modifiers, *key)),
                _ => None,
            })
            .collect()
    });
    for p in pressed {
        if let Some(i) = keys.iter().position(|k| *k == p) {
            app.run_macro(i);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn macro_lines_and_keys() {
        assert_eq!(lines("M8\n\n ; air on\nG0 X10 \n"), vec!["M8".to_string(), "G0 X10".into()]);
        let m = egui::Modifiers { shift: true, alt: true, ..Default::default() };
        assert_eq!(key_text(m, egui::Key::F5), "Alt+Shift+F5");
        let list = vec![Macro { label: "A".into(), shortcut: "F2".into(), ..Default::default() }];
        assert_eq!(taken(&list, "F2", None), Some("A".into()));
        assert_eq!(taken(&list, "F2", Some(0)), None);
    }
}
