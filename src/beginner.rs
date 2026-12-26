//! "Modalità principiante" (Impostazioni › Impostazioni editor), as the LightBurn 2.3 guide
//! "Beginner Mode" lists it: the title says so (MainWindow::UpdateTitle, "Beginner Mode"); the
//! Sposta / Dimensione / Ruota switches are hidden (and act as on); the laser window hides Salva
//! G-code, Esegui G-code, the path optimisation and Taglia la grafica selezionata; the arrange
//! bar hides the distribute tools and puts the align buttons behind one "Allinea" button that
//! opens a window to try them; the combine button opens the Assistente booleano; the cut
//! settings editor shows only its Comune page and no Linguette / Ponti; the Linguette and start
//! point tools leave the tool bar. Fill layers are always cut bidirectional, all shapes at once,
//! at 0°, and tabs are off.

use crate::app::RayEtch;
use crate::i18n::tr;
use crate::model::{CutMode, CutSetting, Document, FillGrouping};
use eframe::egui::{self, vec2};
use std::sync::Mutex;

pub fn on() -> bool {
    crate::prefs::with(|p| p.beginner_mode)
}

/// The settings a layer is cut with in beginner mode: the advanced choices give way to the
/// guide's defaults.
pub fn simple_setting(cs: &CutSetting) -> CutSetting {
    let mut s = cs.clone();
    if matches!(s.mode, CutMode::Fill | CutMode::OffsetFill) {
        s.bidir = true;
        s.fill_grouping = FillGrouping::MergeAll;
        s.angle = 0.0;
    }
    s.tabs_enabled = false;
    s
}

/// "Allinea" (the Align Tools Helper): each choice is shown on the design at once; OK keeps it,
/// Annulla puts the shapes back.
struct AlignHelper {
    before: Document,
    how: Option<u8>,
}

static HELPER: Mutex<Option<AlignHelper>> = Mutex::new(None);

pub const ALIGNS: [(u8, &str); 7] = [
    (0, "Allinea a sinistra (all'ultimo selezionato)"),
    (4, "Allinea centri orizzontali"),
    (1, "Allinea a destra"),
    (2, "Allinea in alto"),
    (5, "Allinea centri verticali"),
    (3, "Allinea in basso"),
    (6, "Allinea centri"),
];

pub fn open_align(app: &mut RayEtch) {
    if app.selection_items().len() < 2 {
        app.status = tr("Seleziona almeno 2 oggetti: si allineano all'ultimo selezionato.").into();
        return;
    }
    *HELPER.lock().unwrap() = Some(AlignHelper { before: app.doc.clone(), how: None });
}

pub fn align_window(app: &mut RayEtch, ctx: &egui::Context) {
    let mut guard = HELPER.lock().unwrap();
    let Some(h) = guard.as_mut() else { return };
    let (mut open, mut ok, mut cancel) = (true, false, false);
    let mut pick: Option<u8> = None;
    crate::theme::centered(ctx, "align_helper", egui::Window::new(tr("Strumenti di allineamento")).open(&mut open).resizable(false).collapsible(false)).show(ctx, |ui| {
        ui.label(tr("Scegli come allineare: il risultato si vede subito sul disegno."));
        ui.add_space(6.0);
        for (how, label) in ALIGNS {
            if ui.radio(h.how == Some(how), tr(label)).clicked() {
                pick = Some(how);
            }
        }
        ui.add_space(8.0);
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if ui.add(egui::Button::new(crate::i18n::cancel()).min_size(vec2(90.0, 26.0))).clicked() {
                cancel = true;
            }
            if ui.add_enabled(h.how.is_some(), egui::Button::new("OK").min_size(vec2(90.0, 26.0))).clicked() {
                ok = true;
            }
        });
    });
    if let Some(how) = pick {
        // from the shapes as they were, so choices don't add up
        app.doc = h.before.clone();
        let n = app.undo.len();
        app.align(how);
        app.undo.truncate(n);
        h.how = Some(how);
    }
    if ok {
        app.undo.push(h.before.clone());
        app.redo.clear();
        app.dirty = true;
        *guard = None;
    } else if cancel || !open {
        app.doc = h.before.clone();
        *guard = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fills_are_simple_in_beginner_mode() {
        let mut cs = CutSetting::default();
        cs.mode = CutMode::Fill;
        cs.bidir = false;
        cs.angle = 45.0;
        cs.fill_grouping = FillGrouping::Individual;
        cs.tabs_enabled = true;
        let s = simple_setting(&cs);
        assert!(s.bidir && s.angle == 0.0 && s.fill_grouping == FillGrouping::MergeAll && !s.tabs_enabled);
    }
}
