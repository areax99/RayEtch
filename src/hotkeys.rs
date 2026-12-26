//! "Modifica tasti di scelta rapida" (File › Preferenze), the original's HotKeyEditor
//! (0x100853e90): commands by category on the left, a search box at the top, the command list,
//! the key of the picked command with Cancella, and Reimposta tutto / Esporta / Importa / OK /
//! Annulla. The person's keys are kept in hotkeys.json in the settings folder (the original's
//! "/hotkeys.json", HotkeyManager::DoStartup) as command → key; a command not listed keeps its
//! own key, an empty key means none.
//!
//! The rest of RayEtch asks for its keys through `remap` (the window's key handling), `label`
//! (the keys shown in the menus) and `accelerator` (the macOS menu bar).

use crate::app::RayEtch;
use crate::i18n::{tr, trf};
use eframe::egui::{self, Key, Modifiers, RichText};
use std::collections::BTreeMap;
use std::sync::{Mutex, RwLock};

pub const FILE: &str = "hotkeys.json";

/// A key with its modifiers. `cmd` is ⌘ on macOS and Ctrl elsewhere; `ctrl` is the Mac's ⌃.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Combo {
    pub cmd: bool,
    pub ctrl: bool,
    pub alt: bool,
    pub shift: bool,
    pub key: Key,
}

impl Combo {
    pub fn from_egui(m: Modifiers, key: Key) -> Combo {
        let mac = cfg!(target_os = "macos");
        Combo { cmd: m.command || m.mac_cmd || (!mac && m.ctrl), ctrl: mac && m.ctrl, alt: m.alt, shift: m.shift, key }
    }

    pub fn to_egui(self) -> (Modifiers, Key) {
        let mut m = Modifiers::NONE;
        if self.cmd {
            m = m | Modifiers::COMMAND;
        }
        if self.ctrl {
            m = m | Modifiers::CTRL;
        }
        if self.alt {
            m = m | Modifiers::ALT;
        }
        if self.shift {
            m = m | Modifiers::SHIFT;
        }
        (m, self.key)
    }

    /// "Cmd+Shift+S": the form kept in hotkeys.json (the same on every system).
    pub fn text(self) -> String {
        let mut s = String::new();
        for (on, name) in [(self.cmd, "Cmd+"), (self.ctrl, "Ctrl+"), (self.alt, "Alt+"), (self.shift, "Shift+")] {
            if on {
                s.push_str(name);
            }
        }
        s.push_str(self.key.name());
        s
    }

    pub fn parse(s: &str) -> Option<Combo> {
        let s = s.trim();
        if s.is_empty() {
            return None;
        }
        let (mods, key) = match s.rfind('+') {
            // a lone "+" or a key named "+" at the end
            Some(i) if i + 1 == s.len() => (&s[..s.len() - 1], "Plus"),
            Some(i) => (&s[..i], &s[i + 1..]),
            None => ("", s),
        };
        let key = Key::from_name(key)?;
        let mut c = Combo { cmd: false, ctrl: false, alt: false, shift: false, key };
        for m in mods.split('+').filter(|m| !m.is_empty()) {
            match m {
                "Cmd" => c.cmd = true,
                "Ctrl" => c.ctrl = true,
                "Alt" => c.alt = true,
                "Shift" => c.shift = true,
                _ => return None,
            }
        }
        Some(c)
    }

    /// As the menus show it: "⇧⌘S" on macOS, "Ctrl+Maiusc+S" elsewhere.
    pub fn shown(self) -> String {
        let key = match self.key {
            Key::ArrowUp => "↑",
            Key::ArrowDown => "↓",
            Key::ArrowLeft => "←",
            Key::ArrowRight => "→",
            Key::Minus => "−",
            k => k.symbol_or_name(),
        };
        if cfg!(target_os = "macos") {
            let mut s = String::new();
            for (on, sym) in [(self.ctrl, "⌃"), (self.alt, "⌥"), (self.shift, "⇧"), (self.cmd, "⌘")] {
                if on {
                    s.push_str(sym);
                }
            }
            s + key
        } else {
            let mut s = String::new();
            for (on, name) in [(self.cmd, "Ctrl+"), (self.alt, "Alt+"), (self.shift, tr("Maiusc+"))] {
                if on {
                    s.push_str(name);
                }
            }
            s + key
        }
    }
}

/// One command the person can give a key to.
pub struct Command {
    pub id: &'static str,
    pub cat: &'static str,
    pub label: &'static str,
    pub default: &'static str,
}

const fn c(id: &'static str, cat: &'static str, label: &'static str, default: &'static str) -> Command {
    Command { id, cat, label, default }
}

/// The categories, in the order of the menus.
pub const CATEGORIES: [&str; 6] = ["File", "Modifica", "Strumenti", "Organizza", "Strumenti laser", "Finestra"];

/// Every command with a key, with RayEtch's own key (the original's, reference pictures 25-41).
/// Ids are the menus' ids, so the menus show the person's keys.
pub const COMMANDS: &[Command] = &[
    c("new", "File", "Nuovo", "Cmd+N"),
    c("open", "File", "Apri", "Cmd+O"),
    c("import", "File", "Importa", "Cmd+I"),
    c("notes", "File", "Mostra note", "Cmd+Alt+N"),
    c("save", "File", "Salva", "Cmd+S"),
    c("save_as", "File", "Salva con nome", "Cmd+Shift+S"),
    c("export", "File", "Esporta", "Alt+X"),
    c("print_black", "File", "Stampa (solo nero)", "Cmd+P"),
    c("print_color", "File", "Stampa (mantieni i colori)", "Cmd+Shift+P"),
    c("undo", "Modifica", "Annulla", "Cmd+Z"),
    c("redo", "Modifica", "Ripristina", "Cmd+Shift+Z"),
    c("select_all", "Modifica", "Seleziona tutto", "Cmd+A"),
    c("invert_selection", "Modifica", "Inverti selezione", "Cmd+Shift+I"),
    c("cut", "Modifica", "Taglia", "Cmd+X"),
    c("copy", "Modifica", "Copia", "Cmd+C"),
    c("duplicate", "Modifica", "Duplica", "Cmd+D"),
    c("paste", "Modifica", "Incolla", "Cmd+V"),
    c("paste_in_place", "Modifica", "Incolla in posizione", "Alt+V"),
    c("convert_path", "Modifica", "Converti in percorso", "Cmd+Shift+C"),
    c("convert_bitmap", "Modifica", "Converti in bitmap", "Cmd+Shift+B"),
    c("auto_join", "Modifica", "Unisci automaticamente le forme selezionate", "Alt+J"),
    c("optimize", "Modifica", "Ottimizza le forme selezionate", "Alt+Shift+O"),
    c("delete_dups", "Modifica", "Elimina duplicati", "Alt+D"),
    c("tool_trim", "Strumenti", "Regola forme", "Cmd+K"),
    c("tool_line", "Strumenti", "Disegna linee", "Cmd+L"),
    c("tool_rect", "Strumenti", "Rettangolo", "Cmd+R"),
    c("tool_ellipse", "Strumenti", "Ellisse", "Cmd+E"),
    c("tool_text", "Strumenti", "Modifica testo", "Cmd+T"),
    c("tool_tabs", "Strumenti", "Aggiungi linguette", "Cmd+Tab"),
    c("tool_measure", "Strumenti", "Misura", "Alt+M"),
    c("offset", "Strumenti", "Forme offset", "Alt+O"),
    c("weld", "Strumenti", "Salda forme", "Cmd+W"),
    c("bool_union", "Strumenti", "Unione booleana", "Alt+Plus"),
    c("bool_subtract", "Strumenti", "Funzione Booleana Sottrazione", "Alt+Minus"),
    c("bool_intersect", "Strumenti", "Intersezione booleana", "Alt+Shift+8"),
    c("combine_assist", "Strumenti", "Assistente booleano", "Cmd+B"),
    c("cut_shapes", "Strumenti", "Forme di taglio", "Alt+Shift+C"),
    c("img_adjust", "Strumenti", "Regola Immagine", "Alt+I"),
    c("img_trace", "Strumenti", "Traccia immagine", "Alt+T"),
    c("group", "Organizza", "Raggruppa", "Cmd+G"),
    c("ungroup", "Organizza", "Separa", "Cmd+U"),
    c("mirror_h", "Organizza", "Capovolgi orizzontalmente", "Cmd+Shift+H"),
    c("mirror_v", "Organizza", "Capovolgi verticalmente", "Cmd+Shift+V"),
    c("mirror_line", "Organizza", "Specchia attraverso la linea", "Cmd+Shift+M"),
    c("two_point", "Organizza", "Rotazione / scala a due punti", "Cmd+2"),
    c("nest", "Organizza", "Incorporamento", "Cmd+Shift+N"),
    c("break_apart", "Organizza", "Separa", "Alt+B"),
    c("order_front", "Organizza", "Porta in primo piano", "Cmd+ArrowUp"),
    c("order_back", "Organizza", "Porta in secondo piano", "Cmd+ArrowDown"),
    c("rot_cw", "Organizza", "Ruota 90° in senso orario", "Period"),
    c("rot_ccw", "Organizza", "Ruota 90° in senso antiorario", "Comma"),
    c("pnc_wizard", "Strumenti laser", "Avvia la procedura guidata", "Alt+0"),
    c("pnc_first", "Strumenti laser", "Imposta prima posizione target", "Alt+1"),
    c("pnc_second", "Strumenti laser", "Imposta seconda posizione target", "Alt+2"),
    c("pnc_align", "Strumenti laser", "Allinea output ai target", "Alt+3"),
    c("pnc_align_noscale", "Strumenti laser", "Allinea l'output agli obiettivi (senza scalare)", "Alt+4"),
    c("rotary", "Strumenti laser", "Impostazione rotazione", "Cmd+Shift+R"),
    c("devices", "Strumenti laser", "Gestisci dispositivi", "Alt+Shift+D"),
    c("preview", "Finestra", "Anteprima", "Alt+P"),
    c("zoom_sel", "Finestra", "Zoom sulla selezione", "Cmd+Shift+A"),
    c("fit", "Finestra", "Zoom pagina", "Cmd+0"),
    c("zoom_in", "Finestra", "Zoom avanti", "Cmd+Equals"),
    c("zoom_out", "Finestra", "Zoom indietro", "Cmd+Minus"),
    c("toggle_fill", "Finestra", "Attiva / disattiva Wireframe / Riempito", "Alt+Shift+W"),
    c("toggle_docks", "Finestra", "Attiva/disattiva pannelli laterali", "F12"),
];

/// The person's keys, read once from hotkeys.json.
static CUSTOM: RwLock<Option<BTreeMap<String, String>>> = RwLock::new(None);
/// The menu texts already made (they live as long as the program).
static SHOWN: Mutex<BTreeMap<String, &'static str>> = Mutex::new(BTreeMap::new());

fn custom<R>(f: impl FnOnce(&BTreeMap<String, String>) -> R) -> R {
    {
        let g = CUSTOM.read().unwrap();
        if let Some(m) = g.as_ref() {
            return f(m);
        }
    }
    let loaded: BTreeMap<String, String> = crate::i18n::load_json(FILE).unwrap_or_default();
    let r = f(&loaded);
    *CUSTOM.write().unwrap() = Some(loaded);
    r
}

fn command(id: &str) -> Option<&'static Command> {
    COMMANDS.iter().find(|c| c.id == id)
}

/// The key of `id` in `map` (the person's) or its own.
fn key_in(map: &BTreeMap<String, String>, cmd: &Command) -> Option<Combo> {
    match map.get(cmd.id) {
        Some(s) => Combo::parse(s),
        None => Combo::parse(cmd.default),
    }
}

/// The key a command answers to now (None: none).
pub fn current(id: &str) -> Option<Combo> {
    let cmd = command(id)?;
    custom(|m| key_in(m, cmd))
}

/// Keep the person's keys (only those that differ from RayEtch's own).
pub fn set_custom(map: BTreeMap<String, String>) {
    let map: BTreeMap<String, String> = map.into_iter().filter(|(id, k)| command(id).is_some_and(|c| Combo::parse(k) != Combo::parse(c.default))).collect();
    crate::i18n::save_json(FILE, &map);
    *CUSTOM.write().unwrap() = Some(map);
    SHOWN.lock().unwrap().clear();
}

/// Read hotkeys.json again (after a bundle brought one in).
pub fn reload() {
    *CUSTOM.write().unwrap() = None;
    SHOWN.lock().unwrap().clear();
}

/// The window's key handling asks with RayEtch's own key: the key it is now, or None when the
/// person took it away. Keys that aren't commands' keys come back as they are.
pub fn remap(m: Modifiers, k: Key) -> Option<(Modifiers, Key)> {
    let asked = Combo::from_egui(m, k);
    match COMMANDS.iter().find(|c| Combo::parse(c.default) == Some(asked)) {
        Some(cmd) => current(cmd.id).map(Combo::to_egui),
        None => Some((m, k)),
    }
}

/// The keys a menu shows beside item `id`: the person's when it's a command, else `own`.
pub fn label(id: &str, own: &'static str) -> &'static str {
    if command(id).is_none() {
        return own;
    }
    let mut shown = SHOWN.lock().unwrap();
    if let Some(s) = shown.get(id) {
        return s;
    }
    let s: &'static str = match current(id) {
        Some(c) => Box::leak(c.shown().into_boxed_str()),
        None => "",
    };
    shown.insert(id.to_string(), s);
    s
}

/// The macOS menu bar's key for `id`: Some(key or none) when `id` is a command.
pub fn accelerator(id: &str) -> Option<Option<muda::accelerator::Accelerator>> {
    use muda::accelerator::{Accelerator, Code, Modifiers as M};
    command(id)?;
    let Some(c) = current(id) else { return Some(None) };
    let code = match c.key {
        Key::A => Code::KeyA, Key::B => Code::KeyB, Key::C => Code::KeyC, Key::D => Code::KeyD, Key::E => Code::KeyE,
        Key::F => Code::KeyF, Key::G => Code::KeyG, Key::H => Code::KeyH, Key::I => Code::KeyI, Key::J => Code::KeyJ,
        Key::K => Code::KeyK, Key::L => Code::KeyL, Key::M => Code::KeyM, Key::N => Code::KeyN, Key::O => Code::KeyO,
        Key::P => Code::KeyP, Key::Q => Code::KeyQ, Key::R => Code::KeyR, Key::S => Code::KeyS, Key::T => Code::KeyT,
        Key::U => Code::KeyU, Key::V => Code::KeyV, Key::W => Code::KeyW, Key::X => Code::KeyX, Key::Y => Code::KeyY,
        Key::Z => Code::KeyZ,
        Key::Num0 => Code::Digit0, Key::Num1 => Code::Digit1, Key::Num2 => Code::Digit2, Key::Num3 => Code::Digit3,
        Key::Num4 => Code::Digit4, Key::Num5 => Code::Digit5, Key::Num6 => Code::Digit6, Key::Num7 => Code::Digit7,
        Key::Num8 => Code::Digit8, Key::Num9 => Code::Digit9,
        Key::F1 => Code::F1, Key::F2 => Code::F2, Key::F3 => Code::F3, Key::F4 => Code::F4, Key::F5 => Code::F5,
        Key::F6 => Code::F6, Key::F7 => Code::F7, Key::F8 => Code::F8, Key::F9 => Code::F9, Key::F10 => Code::F10,
        Key::F11 => Code::F11, Key::F12 => Code::F12,
        Key::Equals | Key::Plus => Code::Equal, Key::Minus => Code::Minus, Key::Comma => Code::Comma, Key::Period => Code::Period,
        Key::Tab => Code::Tab, Key::ArrowUp => Code::ArrowUp, Key::ArrowDown => Code::ArrowDown,
        Key::ArrowLeft => Code::ArrowLeft, Key::ArrowRight => Code::ArrowRight,
        // a key the menu bar can't show: the window answers it instead
        _ => return Some(None),
    };
    let mut m = M::empty();
    if c.cmd {
        m |= M::META;
    }
    if c.ctrl {
        m |= M::CONTROL;
    }
    if c.alt {
        m |= M::ALT;
    }
    if c.shift {
        m |= M::SHIFT;
    }
    Some(Some(Accelerator::new(m, code)))
}

/// The editor's state while it is open.
struct Editor {
    map: BTreeMap<String, String>,
    cat: Option<&'static str>,
    search: String,
    picked: Option<&'static str>,
    recording: bool,
    confirm_reset: bool,
}

static EDITOR: Mutex<Option<Editor>> = Mutex::new(None);

/// True while the editor is open: the program's own keys wait.
pub fn editing() -> bool {
    EDITOR.lock().unwrap().is_some()
}

/// The command (other than `except`) already using `key` in `map`.
fn taken(map: &BTreeMap<String, String>, key: Combo, except: &str) -> Option<&'static Command> {
    COMMANDS.iter().find(|c| c.id != except && key_in(map, c) == Some(key))
}

pub fn window(app: &mut RayEtch, ctx: &egui::Context) {
    let mut guard = EDITOR.lock().unwrap();
    if !app.show_shortcuts {
        *guard = None;
        return;
    }
    let e = guard.get_or_insert_with(|| Editor {
        map: custom(|m| m.clone()),
        cat: None,
        search: String::new(),
        picked: None,
        recording: false,
        confirm_reset: false,
    });
    // a key pressed while waiting for one becomes the picked command's key (Esc: no change)
    if e.recording {
        let got = ctx.input_mut(|i| {
            let k = i.events.iter().find_map(|ev| match ev {
                egui::Event::Key { key, pressed: true, modifiers, repeat: false, .. } => Some((*key, *modifiers)),
                _ => None,
            });
            if k.is_some() {
                i.events.clear();
            }
            k
        });
        if let (Some((k, m)), Some(id)) = (got, e.picked) {
            if k != Key::Escape {
                e.map.insert(id.to_string(), Combo::from_egui(m, k).text());
            }
            e.recording = false;
        }
    }
    let mut open = true;
    let (mut ok, mut cancel) = (false, false);
    let red = egui::Color32::from_rgb(220, 60, 60);
    crate::theme::centered(ctx, "hotkeys", egui::Window::new(tr("Modifica tasti di scelta rapida")).open(&mut open).resizable(false).collapsible(false).fixed_size(egui::vec2(720.0, 520.0))).show(ctx, |ui| {
        ui.horizontal(|ui| {
            ui.label(tr("Cerca"));
            ui.add(egui::TextEdit::singleline(&mut e.search).desired_width(f32::INFINITY).hint_text(tr("Nome del comando o tasto")));
        });
        ui.add_space(4.0);
        let search = e.search.trim().to_lowercase();
        ui.horizontal_top(|ui| {
            // categories
            ui.allocate_ui_with_layout(egui::vec2(160.0, 360.0), egui::Layout::top_down(egui::Align::Min), |ui| {
                egui::Frame::group(ui.style()).show(ui, |ui| {
                    ui.set_min_size(egui::vec2(140.0, 340.0));
                    if ui.selectable_label(e.cat.is_none(), tr("Tutti")).clicked() {
                        e.cat = None;
                    }
                    for cat in CATEGORIES {
                        if ui.selectable_label(e.cat == Some(cat), tr(cat)).clicked() {
                            e.cat = Some(cat);
                        }
                    }
                });
            });
            // commands
            ui.vertical(|ui| {
                egui::Frame::group(ui.style()).show(ui, |ui| {
                    ui.set_min_size(egui::vec2(510.0, 340.0));
                    egui::ScrollArea::vertical().max_height(340.0).auto_shrink([false, false]).show(ui, |ui| {
                        egui::Grid::new("hotkey_rows").num_columns(2).striped(true).min_col_width(140.0).spacing(egui::vec2(16.0, 4.0)).show(ui, |ui| {
                            ui.label(RichText::new(tr("Comando")).strong());
                            ui.label(RichText::new(tr("Tasto di scelta rapida")).strong());
                            ui.end_row();
                            for cmd in COMMANDS {
                                let keys = key_in(&e.map, cmd).map(|k| k.shown()).unwrap_or_default();
                                // searching looks through every category, as the original's ShowSearchResults
                                let show = if search.is_empty() {
                                    e.cat.is_none_or(|c| c == cmd.cat)
                                } else {
                                    tr(cmd.label).to_lowercase().contains(&search) || keys.to_lowercase().contains(&search)
                                };
                                if !show {
                                    continue;
                                }
                                let name = if e.cat.is_none() || !search.is_empty() { format!("{} › {}", tr(cmd.cat), tr(cmd.label)) } else { tr(cmd.label).to_string() };
                                if ui.selectable_label(e.picked == Some(cmd.id), name).clicked() {
                                    e.picked = Some(cmd.id);
                                    e.recording = false;
                                }
                                ui.label(RichText::new(keys).monospace());
                                ui.end_row();
                            }
                        });
                    });
                });
            });
        });
        ui.add_space(6.0);
        ui.horizontal(|ui| {
            ui.label(tr("Tasto di scelta rapida"));
            ui.add_enabled_ui(e.picked.is_some(), |ui| {
                let cur = e.picked.and_then(|id| command(id)).and_then(|c| key_in(&e.map, c));
                let shown = if e.recording { tr("Premi un tasto…").to_string() } else { cur.map(|k| k.shown()).unwrap_or_else(|| tr("(nessuno)").to_string()) };
                if ui.add_sized([220.0, 22.0], egui::Button::new(shown).selected(e.recording)).on_hover_text(tr("Clic, poi premi il tasto (con Ctrl, Alt o Maiusc se vuoi)")).clicked() {
                    e.recording = !e.recording;
                }
                if ui.button(tr("Cancella")).on_hover_text(tr("Toglie il tasto da questo comando")).clicked() {
                    if let Some(id) = e.picked {
                        e.map.insert(id.to_string(), String::new());
                    }
                    e.recording = false;
                }
                if let Some(id) = e.picked {
                    if let Some(other) = key_in(&e.map, command(id).unwrap()).and_then(|k| taken(&e.map, k, id)) {
                        ui.label(RichText::new(trf("Questo tasto è già usato da «{}»", &[&tr(other.label)])).color(red));
                    }
                }
            });
        });
        ui.add_space(8.0);
        if e.confirm_reset {
            ui.label(RichText::new(tr("Tutti i tasti di scelta rapida tornano ai valori originali. Continuare?")).strong());
            ui.horizontal(|ui| {
                if ui.button(tr("Sì")).clicked() {
                    e.map.clear();
                    e.confirm_reset = false;
                }
                if ui.button(tr("No")).clicked() {
                    e.confirm_reset = false;
                }
            });
        }
        ui.horizontal(|ui| {
            if ui.button(tr("Reimposta tutto")).on_hover_text(tr("Riporta tutti i tasti ai valori originali")).clicked() {
                e.confirm_reset = true;
            }
            if ui.button(tr("Esporta")).clicked() {
                if let Some(p) = rfd::FileDialog::new().set_title(tr("Esporta tasti di scelta rapida")).add_filter(tr("Tasti di scelta rapida"), &["json"]).set_file_name("rayetch-tasti.json").save_file() {
                    let full: BTreeMap<&str, String> = COMMANDS.iter().map(|c| (c.id, key_in(&e.map, c).map(|k| k.text()).unwrap_or_default())).collect();
                    app.status = match serde_json::to_string_pretty(&full).map_err(|x| x.to_string()).and_then(|s| std::fs::write(&p, s).map_err(|x| x.to_string())) {
                        Ok(()) => trf("Tasti esportati in {}", &[&p.display()]),
                        Err(x) => trf("Esportazione non riuscita: {}", &[&x]),
                    };
                }
            }
            if ui.button(tr("Importa")).clicked() {
                if let Some(p) = rfd::FileDialog::new().set_title(tr("Importa tasti di scelta rapida")).add_filter(tr("Tasti di scelta rapida"), &["json"]).pick_file() {
                    match std::fs::read_to_string(&p).map_err(|x| x.to_string()).and_then(|s| serde_json::from_str::<BTreeMap<String, String>>(&s).map_err(|x| x.to_string())) {
                        Ok(m) => {
                            for (id, k) in m {
                                if command(&id).is_some() && (k.is_empty() || Combo::parse(&k).is_some()) {
                                    e.map.insert(id, k);
                                }
                            }
                        }
                        Err(x) => app.status = trf("File dei tasti non valido: {}", &[&x]),
                    }
                }
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.add(egui::Button::new(crate::i18n::cancel()).min_size(egui::vec2(90.0, 26.0))).clicked() {
                    cancel = true;
                }
                if ui.add(egui::Button::new("OK").min_size(egui::vec2(90.0, 26.0))).clicked() {
                    ok = true;
                }
            });
        });
    });
    if ok {
        set_custom(e.map.clone());
        app.menu_dirty = true;
        app.status = tr("Tasti di scelta rapida salvati.").into();
    }
    if ok || cancel || !open {
        app.show_shortcuts = false;
        *guard = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys_round_trip_and_are_unique() {
        let mut seen = std::collections::BTreeSet::new();
        for c in COMMANDS {
            let k = Combo::parse(c.default).unwrap_or_else(|| panic!("bad key {}", c.default));
            assert_eq!(Combo::parse(&k.text()), Some(k), "{}", c.id);
            let (m, key) = k.to_egui();
            assert_eq!(Combo::from_egui(m, key), k, "{}", c.id);
            assert!(seen.insert(k.text()), "two commands share {}", c.default);
        }
        assert_eq!(Combo::parse("Cmd+Shift+S").unwrap().text(), "Cmd+Shift+S");
        assert!(Combo::parse("Hyper+S").is_none());
        // with nothing changed a command's own key comes back as it is
        let (m, k) = Combo::parse("Cmd+O").unwrap().to_egui();
        assert_eq!(remap(m, k), Some((m, k)));
    }
}
